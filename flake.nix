{
  description = "LaTeX formatter written in Rust";
  inputs = {
    nixpkgs.url = "github:nixos/nixpkgs/nixpkgs-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    latexindent = {
      url = "github:cmhughes/latexindent.pl";
      flake = false;
    };
  };
  outputs = {
    self,
    nixpkgs,
    flake-utils,
    latexindent,
  }:
    flake-utils.lib.eachDefaultSystem (
      system: let
        pkgs = import nixpkgs {inherit system;};
      in {
        packages = {
          default = pkgs.callPackage ./default.nix {inherit pkgs;};
        };
        devShells = {
          default = pkgs.callPackage ./shell.nix {
            inherit pkgs;
            latexindent = pkgs.callPackage ./latexindent.nix {
              src = latexindent;
            };
          };
        };
      }
    )
    // {
      overlays.default = import ./overlay.nix;
    };
}
