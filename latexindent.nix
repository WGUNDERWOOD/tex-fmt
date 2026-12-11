{
  pkgs,
  src,
}:
pkgs.stdenv.mkDerivation {
  pname = "latexindent";
  version = src.shortRev or "unstable";
  inherit src;
  nativeBuildInputs = [pkgs.makeWrapper];
  dontBuild = true;
  installPhase = let
    perl = pkgs.perl.withPackages (p: [p.YAMLTiny p.FileHomeDir]);
  in ''
    mkdir -p $out/share/latexindent $out/bin
    cp -r latexindent.pl defaultSettings.yaml LatexIndent $out/share/latexindent
    makeWrapper ${perl}/bin/perl $out/bin/latexindent \
      --add-flags $out/share/latexindent/latexindent.pl
  '';
}
