#!/usr/bin/env bash
echo "Counting instructions with callgrind"
DIR="$(mktemp -d)"
trap 'rm -rf "$DIR"' EXIT
cp -r ../tests/* "$DIR"
CARGO_PROFILE_RELEASE_DEBUG=true cargo build --release
BIN="../target/release/tex-fmt"

# Instruction counts are deterministic, so small changes are visible
valgrind --tool=callgrind --callgrind-out-file=callgrind.out \
    "$BIN" "$DIR"/*/source/* "$DIR"/*/target/* > /dev/null 2>&1
callgrind_annotate --inclusive=no --auto=no --threshold=99 callgrind.out \
    > callgrind.txt
grep "PROGRAM TOTALS" callgrind.txt

# Sum counts by function, as inlined code is split across source files
echo
awk '/^ *[0-9,]+ \(/ && !/PROGRAM TOTALS/ {
    count = $1; gsub(",", "", count)
    name = $0; sub(/^[^)]*\) +/, "", name)
    sub(/ \[.*\]$/, "", name); sub(/^[^ ]*(\.rs|\?\?\?):/, "", name)
    total[name] += count
} END {
    for (name in total) printf "%14d  %s\n", total[name], name
}' callgrind.txt | sort -rn | head -n 20
