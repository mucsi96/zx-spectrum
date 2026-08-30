{
  description = "Dev shell for speccy-go: ZX Spectrum BASIC in Go, German, for kids";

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
          packages = with pkgs; [
            go
            gotools
            gopls
            gnumake
            git
            alsa-utils   # aplay, needed for BEEP (optional off the Pi)
          ];

          # Keep Go build cache inside the project so it survives shell exits
          # and so `RUN` inside speccy works offline, like on the Pi.
          shellHook = ''
            export GOMODCACHE="$PWD/.gomodcache"
            export GOFLAGS="-mod=mod"
            export PS1="(speccy-go) $PS1"
            cat <<'EOF'

              speccy-go development shell — $(go version)

              Next commands:

                go build ./...        # compile everything
                go test ./...         # full test suite (headless, end-to-end)
                go vet ./...          # static checks
                go run ./cmd/speccy doctor   # check fb/keyboard/go/sound
                go run ./cmd/speccy          # start the Spectrum

              Notes:
                - Tests are headless (SPECCY_DISPLAY=headless) and need no hardware.
                - In a desktop terminal / WSL2 / SSH speccy runs in terminal mode
                  automatically (SPECCY_DISPLAY=term). Fullscreen framebuffer mode
                  is for the Pi console. F10 or Ctrl+Q quits.

            EOF
          '';
        };
      });

      formatter = forAllSystems (pkgs: pkgs.nixpkgs-fmt);
    };
}
