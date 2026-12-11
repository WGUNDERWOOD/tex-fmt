{
  pkgs ? import <nixpkgs> {},
  latexindent ? null,
}:
pkgs.mkShell {
  inputsFrom = [(pkgs.callPackage ./default.nix {})];
  buildInputs = let
    python = pkgs.python3.withPackages (ps:
      with ps; [
        grip
        matplotlib
        pillow
      ]);
  in
    # latexindent must precede texliveFull to take priority on PATH
    pkgs.lib.optional (latexindent != null) latexindent
    ++ [
      pkgs.alejandra
      pkgs.bacon
      pkgs.binaryen
      pkgs.cacert
      pkgs.cargo-edit
      pkgs.cargo-flamegraph
      pkgs.cargo-shear
      pkgs.clippy
      pkgs.diff-so-fancy
      pkgs.gh
      pkgs.hyperfine
      pkgs.lld
      pkgs.poppler-utils
      pkgs.ripgrep
      pkgs.rustfmt
      pkgs.shellcheck
      pkgs.texliveFull
      pkgs.wasm-bindgen-cli
      python
    ];
}
