#!/usr/bin/env bash
echo "Getting performance metrics"
DIR="$(mktemp -d)"
cp -r ../tests/* "$DIR"
RUSTFLAGS="-C target-cpu=native" cargo build --release

echo
echo -n "Test files: $(find "$DIR"/*/source/* "$DIR"/*/target/* | wc -l) files,"
echo -n " $(wc -l --total=only "$DIR"/*/source/* "$DIR"/*/target/*) lines, "
du -hs "$DIR" | cut -f 1
echo

# tex-fmt
TEXFMTFILE="hyperfine-tex-fmt.csv"
hyperfine --warmup 20 \
    --min-runs 100 \
    --export-csv $TEXFMTFILE \
    --command-name "tex-fmt" \
    --prepare "cp -r ../tests/* $DIR" \
    "../target/release/tex-fmt $DIR/*/source/* $DIR/*/target/*"

# hyperfine does not print the median
TEXFMT=$(tail -n 1 $TEXFMTFILE | cut -d "," -f 4)
echo "tex-fmt median: ${TEXFMT}s"
