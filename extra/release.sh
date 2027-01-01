#!/usr/bin/env bash
# Release helper, run via just. See the release process in notes.org.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"

die() {
    echo "error: $*" >&2; exit 1
}
step() {
    echo
    echo "==> $*"
}

# Run a command which cannot be undone, or print it if DRY_RUN is set
publish() {
    if [ -n "${DRY_RUN:-}" ]; then
        echo "dry run: $*"
    else
        "$@"
    fi
}

confirm() {
    local prompt="$1"
    [ -z "${DRY_RUN:-}" ] || prompt="[dry run, nothing will be changed] $prompt"
    read -r -p "$prompt [y/N] " answer
    [ "$answer" = "y" ] || die "cancelled"
}

check_main_is_pushed() {
    [ "$(git branch --show-current)" = "main" ] || die "not on main"
    [ -z "$(git status --porcelain)" ] || die "working tree is not clean"
    git fetch --quiet origin main
    [ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] \
        || die "main is not up to date with origin/main"
}

# Print the release notes for a version from NEWS.md
release_notes() {
    awk -v heading="# v$1" '
        $0 == heading { found = 1; next }
        found && /^# v/ { exit }
        found { print }
    ' NEWS.md | sed '/./,$!d'
}

current_version() {
    sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1
}

# Prepare: update versions and dependencies, and draft release notes
prep() {
    local new="${1:-}"
    local old
    old="$(current_version)"
    [[ "$new" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] \
        || die "usage: just release-prep X.Y.Z"
    [ "$new" != "$old" ] || die "version is already $old"

    step "Checking repository"
    check_main_is_pushed
    git rev-parse --quiet --verify "refs/tags/v$old" > /dev/null \
        || die "tag v$old not found"

    # From here on files are modified, so explain how to start again.
    trap '[ $? -eq 0 ] || echo "Undo the changes with git checkout . before rerunning." >&2' EXIT

    step "Updating Nix flake"
    just nix

    step "Upgrading Rust dependencies"
    just upgrade

    step "Syncing wasm-bindgen version in CI"
    local bindgen
    bindgen="$(sed -n '/^name = "wasm-bindgen"$/{n;s/^version = "\(.*\)"$/\1/p}' \
        Cargo.lock)"
    sed -i "/wasm-bindgen-action/,/version:/s/version: '[0-9.]*'/version: '$bindgen'/" \
        .github/workflows/ci.yml

    step "Updating version from $old to $new"
    sed -i "0,/^version = \"$old\"/s//version = \"$new\"/" Cargo.toml
    sed -i "s/rev: v$old/rev: v$new/" README.md
    sed -i "s/\\\\version{$old}/\\\\version{$new}/" ctan/latex-formatter.pkg
    sed -i "s/ v$old}/ v$new}/" ctan/latex-formatter.tex
    sed -i "s/Copyright (c) [0-9]\{4\}/Copyright (c) $(date +%Y)/" LICENSE
    cargo update --workspace --quiet

    step "Regenerating completions and man page"
    just generate

    step "Drafting release notes"
    {
        echo "# v$new"
        echo
        git log --format='- %s' --no-merges "v$old..HEAD"
        echo
        cat NEWS.md
    } > NEWS.md.tmp
    mv NEWS.md.tmp NEWS.md

    step "Checking every version was updated"
    local stale
    stale="$(git grep -n -F "$old" -- Cargo.toml README.md ctan/latex-formatter.pkg \
        ctan/latex-formatter.tex man/ || true)"
    [ -z "$stale" ] || die "old version still present:"$'\n'"$stale"

    step "Running tests"
    just

    echo
    echo "Done. Now:"
    echo "  - Edit the v$new release notes in NEWS.md"
    echo "  - Update the announcement in ctan/latex-formatter.pkg"
    echo "  - Check the updated flake with nix develop"
    echo "  - Review the changes with git diff"
    echo "  - Run just perfcomp and update README.md"
    echo "  - Run just arxiv and check any errors"
}

# Release: publish to crates.io, tag and create the GitHub release
release() {
    local version tag notes
    version="$(current_version)"
    tag="v$version"

    step "Checking repository"
    check_main_is_pushed
    ! git rev-parse --quiet --verify "refs/tags/$tag" > /dev/null \
        || die "tag $tag already exists locally"
    ! git ls-remote --exit-code --tags origin "refs/tags/$tag" > /dev/null \
        || die "tag $tag already exists on origin"
    local ci
    ci="$(gh run list --workflow ci.yml --commit "$(git rev-parse HEAD)" \
        --json status,conclusion --jq '.[0] // empty | "\(.status) \(.conclusion)"')"
    case "$ci" in
        "completed success") ;;
        "") die "no CI run found for this commit" ;;
        completed*) die "CI failed for this commit: ${ci#completed }" ;;
        *) die "CI is still running for this commit" ;;
    esac

    step "Reading release notes for $tag"
    notes="$(release_notes "$version")"
    [ -n "$notes" ] || die "no release notes for $tag in NEWS.md"
    echo "$notes"

    step "Checking crates.io package"
    cargo publish --dry-run

    echo
    confirm "Publish, tag and release $tag?"

    step "Publishing to crates.io"
    publish cargo publish

    step "Tagging $tag"
    publish git tag "$tag"
    publish git push origin "$tag"

    step "Creating GitHub release"
    publish gh release create "$tag" --verify-tag --notes "$notes"

    echo
    if [ -n "${DRY_RUN:-}" ]; then
        echo "Dry run complete. Nothing was published, tagged or released."
        return
    fi
    echo "Done. Binaries are being built by the Publish workflow."
    echo "Next:"
    echo "  - Run just release-ctan"
    echo "  - Run just release-arxiv and commit extra/arxiv.csv and extra/arxiv.md"
}

# CTAN: build, validate and submit the CTAN package
ctan() {
    local version tag previous
    version="$(current_version)"
    tag="v$version"
    previous="$(git describe --tags --abbrev=0 "$tag^")"

    step "Checking CTAN files"
    grep -q -F "\\version{$version}" ctan/latex-formatter.pkg \
        || die "ctan/latex-formatter.pkg is not at version $version"
    git diff "$previous" "$tag" -- ctan/latex-formatter.pkg \
        | grep -q '^+\\announcement' \
        || die "announcement in ctan/latex-formatter.pkg not updated since $previous"

    step "Waiting for release binaries"
    local run="" attempt
    for attempt in {1..12}; do
        run="$(gh run list --workflow publish.yml --branch "$tag" \
            --json databaseId --jq '.[0].databaseId')"
        [ -z "$run" ] || break
        [ "$attempt" = 12 ] || sleep 5
    done
    [ -n "$run" ] || die "no Publish workflow run found for $tag"
    gh run watch "$run" --exit-status

    step "Building CTAN package"
    just ctan
    gh release download "$tag" -D ctan/latex-formatter/bin
    (cd ctan && tar -czf latex-formatter.tar.gz latex-formatter)

    step "Validating CTAN package"
    (cd ctan && ctan-o-mat latex-formatter.pkg)

    echo
    confirm "Check the validation output above. Submit latex-formatter $version to CTAN?"
    (cd ctan && publish ctan-o-mat --submit latex-formatter.pkg)

    if [ -n "${DRY_RUN:-}" ]; then
        echo
        echo "Dry run complete. Nothing was submitted to CTAN."
    fi
}

case "${1:-}" in
    prep)
        shift
        prep "$@"
        ;;
    release) release ;;
    ctan) ctan ;;
    *) die "usage: release.sh prep X.Y.Z | release | ctan" ;;
esac
