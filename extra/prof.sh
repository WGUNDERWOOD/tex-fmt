#!/usr/bin/env bash
echo "Making flamegraph profile"
DIR="$(mktemp -d)"
cp -r ../tests/* "$DIR"
CARGO_PROFILE_RELEASE_DEBUG=true cargo build --release
BIN="../target/release/tex-fmt"

for FILE in "$DIR"/*/source/*; do
    TEST="$(basename "$(dirname "$(dirname "$FILE")")")"
    mv "$FILE" "$DIR/${TEST}_$(basename "$FILE")"
done
rm "$DIR"/*/target/*
find "$DIR" -name "*.toml" -delete
find "$DIR" -name "*.txt" -delete
find "$DIR"/* -empty -type d -delete
find "$DIR" -empty -type d -delete

echo -n "Test files: $(find "$DIR" -type f | wc -l) files, "
echo -n "$(wc -l --total=only "$DIR"/*) lines, "
du -hs "$DIR" | cut -f 1
echo

RUNS=50
flamegraph --root --cmd "record -F 5000 --call-graph dwarf" -- \
    bash -c "for _ in \$(seq $RUNS); do $BIN $DIR/*; done"

# Text summary of the hottest functions, for reading and comparing,
# written as the current user rather than root
# shellcheck disable=SC2024
sudo perf report -i perf.data --no-children --stdio --percent-limit 0.5 \
    > profile.txt
