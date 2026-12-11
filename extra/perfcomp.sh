#!/usr/bin/env bash
echo "Comparing performance with latexindent"
echo "latexindent version: $(latexindent --version)"
DIR="$(mktemp -d -p /dev/shm)"
trap 'rm -rf "$DIR"' EXIT
cp -r ../tests/* "$DIR"
RUSTFLAGS="-C target-cpu=native" cargo build --release

calc(){ awk "BEGIN { print ""$*"" }"; }
median(){ awk -F, 'NR==1{for(i=1;i<=NF;i++)if($i~/median/){c=i;break}}NR==2{print $c}' "$1"; }

echo
echo -n "Test files: $(find "$DIR"/*/source/* "$DIR"/*/target/* | wc -l) files,"
echo -n " $(wc -l --total=only "$DIR"/*/source/* "$DIR"/*/target/*) lines, "
du -hs "$DIR" | cut -f 1
echo

# tex-fmt
TEXFMTFILE="hyperfine-tex-fmt.csv"
hyperfine --shell=default --warmup 20 \
    --min-runs 200 \
    --export-csv $TEXFMTFILE \
    --command-name "tex-fmt" \
    --prepare "cp -r ../tests/* $DIR" \
    "../target/release/tex-fmt $DIR/*/source/* $DIR/*/target/*"

# latexindent
LATEXINDENTFILE="hyperfine-latexindent.csv"
hyperfine --shell=default --warmup 0 \
    --export-csv $LATEXINDENTFILE \
    --runs 1 \
    --command-name "latexindent" \
    --prepare "cp -r ../tests/* $DIR" \
    "latexindent $DIR/*/source/* $DIR/*/target/*"

# latexindent -m
LATEXINDENTMFILE="hyperfine-latexindent-m.csv"
hyperfine --shell=default --warmup 0 \
    --export-csv $LATEXINDENTMFILE \
    --runs 1 \
    --command-name "latexindent -m" \
    --prepare "cp -r ../tests/* $DIR" \
    "latexindent -m $DIR/*/source/* $DIR/*/target/*"

# print results
TEXFMT=$(median $TEXFMTFILE)
echo "tex-fmt: ${TEXFMT}s"

LATEXINDENT=$(median $LATEXINDENTFILE)
LATEXINDENTTIMES=$(calc "$LATEXINDENT"/"$TEXFMT")
echo "latexindent: ${LATEXINDENT}s, x$LATEXINDENTTIMES"

LATEXINDENTM=$(median $LATEXINDENTMFILE)
LATEXINDENTMTIMES=$(calc "$LATEXINDENTM"/"$TEXFMT")
echo "latexindent -m: ${LATEXINDENTM}s, x$LATEXINDENTMTIMES"
