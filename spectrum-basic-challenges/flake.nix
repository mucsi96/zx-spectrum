{
  description = "Sinclair BASIC kids' challenge worksheets — Markdown to printable PDF";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" "x86_64-darwin" "aarch64-darwin" ];
      forAllSystems = f:
        nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});

      toolsFor = pkgs: [
        pkgs.pandoc
        pkgs.texliveMedium # XeLaTeX + everything pandoc's default template needs
      ];
    in
    {
      devShells = forAllSystems (pkgs: {
        default = pkgs.mkShell {
          packages = toolsFor pkgs;
          shellHook = ''
            echo "spectrum-basic-challenges dev shell — $(pandoc --version | head -n1)"
            echo "run:  ./make-pdf.sh                   # worksheets -> spectrum-basic-challenges.pdf"
            echo "      ./make-pdf.sh --with-solutions  # append the answer sheet at the end"
          '';
        };
      });

      formatter = forAllSystems (pkgs: pkgs.nixpkgs-fmt);
    };
}
