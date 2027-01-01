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
      pkgs.git
      pkgs.hyperfine
      pkgs.just
      pkgs.lld
      pkgs.poppler-utils
      pkgs.ripgrep
      pkgs.ruff
      pkgs.rustfmt
      pkgs.shellcheck
      pkgs.shfmt
      pkgs.texliveFull
      pkgs.wasm-bindgen-cli
      python
    ]
    ++ pkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux [
      pkgs.perf
      pkgs.valgrind
    ];
}
