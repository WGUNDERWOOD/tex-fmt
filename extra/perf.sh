#!/usr/bin/env bash
echo "Getting performance metrics"
DIR="$(mktemp -d -p /dev/shm)"
trap 'rm -rf "$DIR"' EXIT
cp -r ../tests/* "$DIR"
RUSTFLAGS="-C target-cpu=native" cargo build --release

echo
echo -n "Test files: $(find "$DIR"/*/source/* "$DIR"/*/target/* | wc -l) files,"
echo -n " $(wc -l --total=only "$DIR"/*/source/* "$DIR"/*/target/*) lines, "
du -hs "$DIR" | cut -f 1
echo

# tex-fmt
TEXFMTFILE="hyperfine-tex-fmt.csv"
hyperfine --shell=default --warmup 20 \
    --min-runs 100 \
    --export-csv $TEXFMTFILE \
    --command-name "tex-fmt" \
    --prepare "cp -r ../tests/* $DIR" \
    "../target/release/tex-fmt $DIR/*/source/* $DIR/*/target/*"

# hyperfine does not print the median
median(){ awk -F, 'NR==1{for(i=1;i<=NF;i++)if($i~/median/){c=i;break}}NR==2{print $c}' "$1"; }
TEXFMT=$(median $TEXFMTFILE)
echo "tex-fmt median: ${TEXFMT}s"
