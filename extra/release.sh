#!/usr/bin/env bash
# Release helper, run via just. See the release process in notes.org.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"

die() { echo "error: $*" >&2; exit 1; }
step() { echo; echo "==> $*"; }

current_version() {
    sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1
}

# Stage 1: update versions and dependencies, and draft release notes
prep() {
    local new="${1:-}"
    local old
    old="$(current_version)"
    [[ "$new" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] \
        || die "usage: just release-prep X.Y.Z"
    [ "$new" != "$old" ] || die "version is already $old"

    step "Checking repository"
    [ "$(git branch --show-current)" = "main" ] || die "not on main"
    [ -z "$(git status --porcelain)" ] || die "working tree is not clean"
    git fetch --quiet origin main
    [ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] \
        || die "main is not up to date with origin/main"
    git rev-parse --quiet --verify "refs/tags/v$old" >/dev/null \
        || die "tag v$old not found"

    step "Updating Nix flake"
    nix flake update

    step "Upgrading Rust dependencies"
    cargo upgrade
    cargo update

    step "Syncing wasm-bindgen version in CI"
    local bindgen
    bindgen="$(sed -n '/^name = "wasm-bindgen"$/{n;s/^version = "\(.*\)"$/\1/p}' \
        Cargo.lock)"
    sed -i "s/version: '[0-9.]*'/version: '$bindgen'/" .github/workflows/ci.yml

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
    echo "  - Review the changes with git diff"
    echo "  - Optionally run just perfcomp and update README.md"
}

case "${1:-}" in
    prep) shift; prep "$@" ;;
    *) die "usage: release.sh prep X.Y.Z" ;;
esac
