{
  description = "Speccy-Go BASIC — ZX-Spectrum-style BASIC in Go, German, for kids";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" "x86_64-darwin" "aarch64-darwin" ];
      forAllSystems = f:
        nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in
    {
      devShells = forAllSystems (pkgs: {
        default = pkgs.mkShell {
          packages = [
            pkgs.go
            pkgs.gopls
            pkgs.alsa-utils # aplay, for BEEP (optional)
          ];
          shellHook = ''
            echo ""
            echo "  Speccy-Go dev shell — $(go version)"
            echo ""
            echo "  go test ./...          # full suite incl. compiled BASIC end-to-end"
            echo "  go vet ./..."
            echo "  go run ./cmd/speccy doctor   # what works on this machine"
            echo "  go run ./cmd/speccy          # start it — right here in this terminal!"
            echo ""
            echo "  In a desktop terminal / WSL2 / SSH it runs in terminal mode"
            echo "  automatically (SPECCY_DISPLAY=term). Fullscreen framebuffer"
            echo "  mode is for the Pi console. F10 or Ctrl+Q quits."
            echo ""
          '';
        };
      });

      formatter = forAllSystems (pkgs: pkgs.nixpkgs-fmt);
    };
}
