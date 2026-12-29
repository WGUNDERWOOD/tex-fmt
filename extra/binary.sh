#!/usr/bin/env bash

# tempdir for unmodified test files
DIR_ORIG="$(mktemp -d)"
cp -r ../tests/* "$DIR_ORIG"

# tempdir for formatted test files
DIR_TEST="$(mktemp -d)"
trap 'rm -rf "$DIR_ORIG" "$DIR_TEST"' EXIT
cp -r ../tests/* "$DIR_TEST"

# check source and target files both agree with the original target files
PASS=true
check() {
    for TESTDIR in "$DIR_TEST"/*; do
        TARGET="$DIR_ORIG/$(basename "$TESTDIR")/target"
        for DIR in target source; do
            if ! DIFF=$(diff -ru "$TARGET" "$TESTDIR/$DIR"); then
                PASS=false
                echo "$DIFF" | diff-so-fancy
            fi
        done
    done
}

# build binary
cargo build -q --release
BIN=$(realpath "../target/release/tex-fmt")

# run tex-fmt in DIR_TEST
for TESTDIR in "$DIR_TEST"/*; do
    FLAGS="-q"
    if [ -f "$TESTDIR/tex-fmt.toml" ]; then
        FLAGS="$FLAGS --config $TESTDIR/tex-fmt.toml"
    else
        FLAGS="$FLAGS --noconfig"
    fi
    if [ -f "$TESTDIR/cli.txt" ]; then
        FLAGS+=" $(paste -sd' ' "$TESTDIR/cli.txt")"
    fi
    (cd "$TESTDIR" && eval "$BIN $FLAGS" "$TESTDIR/source"/*)
    (cd "$TESTDIR" && eval "$BIN $FLAGS" "$TESTDIR/target"/*)
done

check

# if both config and cli exist, run tex-fmt again in DIR_TEST
for TESTDIR in "$DIR_TEST"/*; do
    DIRNAME=$(basename "$TESTDIR")
    if [ -f "$TESTDIR/tex-fmt.toml" ] && [ -f "$TESTDIR/cli.txt" ]; then
        FLAGS="-q --noconfig"
        FLAGS+=" $(paste -sd' ' "$TESTDIR/cli.txt")"
        cp -r "$DIR_ORIG/$DIRNAME"/* "$TESTDIR"
        (cd "$TESTDIR" && eval "$BIN $FLAGS" "$TESTDIR/source"/*)
        (cd "$TESTDIR" && eval "$BIN $FLAGS" "$TESTDIR/target"/*)
    fi
done

check

$PASS
