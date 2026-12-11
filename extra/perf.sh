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
hyperfine --warmup 10 \
    --min-runs 20 \
    --export-csv $TEXFMTFILE \
    --command-name "tex-fmt" \
    --prepare "cp -r ../tests/* $DIR" \
    "../target/release/tex-fmt $DIR/*/source/* $DIR/*/target/*"

# print results
TEXFMT=$(cat $TEXFMTFILE | tail -n 1 | cut -d "," -f 2)
echo "tex-fmt: ${TEXFMT}s"
