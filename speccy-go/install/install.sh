#!/usr/bin/env bash
#
# install.sh — set up Speccy-Go BASIC on a Raspberry Pi (OS Lite).
#
#   ./install.sh              build + install, copy examples, prime the compiler
#   ./install.sh --autostart  additionally start speccy on tty1 login (kiosk mode)
#
# Needs: internet on first run (to fetch Go if missing), sudo for
# /usr/local and group membership.

set -euo pipefail

GO_VER="1.24.7"
REPO_DIR="$(cd "$(dirname "$0")/.." && pwd)"
BIN_DIR="/usr/local/bin"

say() { printf '\n== %s\n' "$*"; }

# ---- 1. Go toolchain (also needed at runtime: RUN compiles the program)
if ! command -v go >/dev/null 2>&1; then
  say "Installing Go $GO_VER"
  case "$(uname -m)" in
    aarch64) GOARCH=arm64 ;;
    armv7l|armv6l) GOARCH=armv6l ;;
    x86_64) GOARCH=amd64 ;;
    *) echo "Unknown architecture $(uname -m)"; exit 1 ;;
  esac
  TARBALL="go${GO_VER}.linux-${GOARCH}.tar.gz"
  wget -q --show-progress -O "/tmp/$TARBALL" "https://go.dev/dl/$TARBALL"
  sudo rm -rf /usr/local/go
  sudo tar -C /usr/local -xzf "/tmp/$TARBALL"
  rm "/tmp/$TARBALL"
  # Make go available for this script and future logins.
  export PATH="$PATH:/usr/local/go/bin"
  if ! grep -q '/usr/local/go/bin' "$HOME/.profile" 2>/dev/null; then
    echo 'export PATH="$PATH:/usr/local/go/bin"' >> "$HOME/.profile"
  fi
fi
go version

# ---- 2. Build and install speccy
say "Building speccy"
cd "$REPO_DIR"
go build -o /tmp/speccy ./cmd/speccy
sudo install -m 0755 /tmp/speccy "$BIN_DIR/speccy"
rm /tmp/speccy

# ---- 3. Device permissions (framebuffer + keyboard)
say "Adding $USER to groups video and input"
sudo usermod -a -G video,input "$USER" || true

# ---- 4. Sound
if ! command -v aplay >/dev/null 2>&1; then
  say "Installing alsa-utils (for BEEP)"
  sudo apt-get install -y alsa-utils || echo "  (skipped — BEEP will be silent)"
fi

# ---- 5. Example programs
say "Copying example programs to ~/Speccy/Programme"
mkdir -p "$HOME/Speccy/Programme"
for f in "$REPO_DIR"/examples/*.bas; do
  name="$(basename "$f")"
  if [ ! -e "$HOME/Speccy/Programme/$name" ]; then
    cp "$f" "$HOME/Speccy/Programme/$name"
    echo "  $name"
  fi
done

# ---- 6. Warm the Go build cache so the first RUN is fast
say "Priming the compiler"
speccy prime || "$BIN_DIR/speccy" prime

# ---- 7. Optional: boot straight into Speccy-Go on tty1
if [ "${1:-}" = "--autostart" ]; then
  say "Enabling autostart on tty1"
  # Same pattern as the Fuse setup in this repo: no exec, no loop —
  # if speccy exits (F10) you land in a normal shell, never locked out.
  if ! grep -q 'speccy' "$HOME/.bash_profile" 2>/dev/null; then
    cat >> "$HOME/.bash_profile" <<'EOF'
if [ "$(tty)" = "/dev/tty1" ]; then
  speccy
fi
EOF
  fi
  echo "  Enable console autologin: sudo raspi-config nonint do_boot_behaviour B2"
fi

say "Done!"
echo "  Check the setup:   speccy doctor"
echo "  Start:             speccy      (on the console, not under X)"
echo "  Note: group changes take effect after logging out and back in."
