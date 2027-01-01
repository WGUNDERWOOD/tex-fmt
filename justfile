default: \
  generate test doc clippy format \
  shellcheck binary wasm todo perf

all: \
  generate test doc clippy format \
  shellcheck binary wasm todo \
  prof callgrind logo ctan arxiv perfcomp latex

alias b := build
alias d := doc
alias t := test
alias l := latex
alias c := clippy
alias f := format

build:
  @cargo build -r

test:
  @cargo test -q --no-fail-fast --lib

doc:
  @cargo doc -q

generate:
  @cargo build -qr
  @target/release/tex-fmt --completion bash > completion/tex-fmt.bash
  @target/release/tex-fmt --completion zsh > completion/_tex-fmt
  @target/release/tex-fmt --completion fish > completion/tex-fmt.fish
  @target/release/tex-fmt --completion elvish > completion/tex-fmt.elv
  @target/release/tex-fmt --completion powershell > completion/_tex-fmt.ps1
  @target/release/tex-fmt --man > man/tex-fmt.1

release-prep version:
  @bash extra/release.sh prep {{version}}

release-publish:
  @bash extra/release.sh release

release-ctan:
  @bash extra/release.sh ctan

release-arxiv *args:
  @python extra/arxiv.py --release {{args}}

clippy:
  @cargo clippy -qr --all-targets && cargo shear

format:
  @cargo fmt
  @alejandra -q .
  @ruff format -q --no-cache --line-length 80 extra/*.py
  @shfmt -w -i 4 -ci -bn -sr extra/*.sh

latex *args:
  @python extra/latex.py {{args}}

arxiv *args:
  @python extra/arxiv.py {{args}}

wasm:
  @mkdir -p web/pkg
  @cargo build -qr -F wasm --lib --target wasm32-unknown-unknown
  @wasm-bindgen --target web --out-dir web/pkg \
      target/wasm32-unknown-unknown/release/tex_fmt.wasm
  @cd web/pkg && wasm-opt -O1 -o tex_fmt_bg.wasm tex_fmt_bg.wasm

perf:
  @cd extra && bash perf.sh

perfcomp:
  @cd extra && bash perfcomp.sh

prof:
  @cd extra && bash prof.sh

callgrind:
  @cd extra && bash callgrind.sh

binary:
  @cd extra && bash binary.sh

upgrade:
  @cargo upgrade && cargo update

shellcheck:
  @shellcheck extra/*.sh

ctan:
  @rm -f ctan/latex-formatter.pdf ctan/latex-formatter.tar.gz
  @cd ctan && latexmk -pdf latex-formatter.tex
  @rm -rf ctan/latex-formatter
  @rm -f ctan/*.aux ctan/*.fdb_latexmk ctan/*.fls ctan/*.log
  @rm -f ctan/*.synctex.gz ctan/*.dvi
  @mkdir -p ctan/latex-formatter
  @cp ctan/latex-formatter.pdf ctan/latex-formatter.tex ctan/latex-formatter
  @cp ctan/README.md LICENSE NEWS.md Cargo.toml ctan/latex-formatter
  @cp -r src/ ctan/latex-formatter

nix:
  @nix flake update

todo:
  @rg -g '!justfile' todo || true

logo:
  @cd extra && python logo.py
  @cd extra && magick -background none logo.svg -resize 5000x5000 logo.png
  @cd extra && python card.py
  @cd extra && inkscape -w 2560 -h 1280 card.svg -o card.png
  @cd extra && rm -f logo.png card.svg

clean:
  @cargo clean
  @rm -fv result
  @rm -fv extra/perf.data extra/perf.data.old
  @rm -fv extra/flamegraph.svg extra/card.png
  @rm -fv extra/profile.txt extra/callgrind.out extra/callgrind.txt
  @rm -fv extra/hyperfine-*.csv
  @rm -rfv web/pkg/
  @rm -rfv ctan/latex-formatter/
  @rm -fv ctan/latex-formatter.pdf
  @rm -fv ctan/latex-formatter.tar.gz
  @rm -rf tmp/build tmp/release tmp/arxiv.csv tmp/arxiv.lock tmp/latex.csv

clean-all: clean
  @rm -rf tmp/
