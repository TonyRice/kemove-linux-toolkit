#!/usr/bin/env bash
# Kemove native app installer for Ubuntu/Debian, Fedora, and Arch.
# Installs the Rust/GTK4 app, a desktop entry, and the KEMOVE udev rule.
# Safe to run again to update. Run as your normal user; sudo is requested only
# for system packages and the udev rule.
set -euo pipefail

cd "$(dirname "$0")"

say() { printf '\n\033[1;32m==> %s\033[0m\n' "$*"; }
note() { printf '    %s\n' "$*"; }

if [ "$(id -u)" = 0 ]; then
    echo "Run ./install.sh as your normal user (not with sudo)."
    exit 1
fi

if [ "${1:-}" = "--help" ]; then
    cat <<'EOF'
Usage: ./install.sh
Builds and installs the native Kemove app for the current user:
  ~/.local/bin/kemove
  ~/.local/share/applications/kemove.desktop
  /etc/udev/rules.d/70-kemove-input.rules (via sudo)
After install, use Settings -> Start at login in the app to enable autostart.
EOF
    exit 0
fi

if command -v dnf >/dev/null 2>&1; then
    PKG_MGR=dnf
elif command -v apt-get >/dev/null 2>&1; then
    PKG_MGR=apt
elif command -v pacman >/dev/null 2>&1; then
    PKG_MGR=pacman
else
    echo "Unsupported package manager. Install the GTK4/libadwaita/hidapi build dependencies manually (see README.md)."
    exit 1
fi

# Stop an older copy before replacing the binary / service.
if command -v systemctl >/dev/null 2>&1; then
    systemctl --user stop kemove.service >/dev/null 2>&1 || true
fi
pkill -x kemove >/dev/null 2>&1 || true

say "1/5 Build dependencies (sudo)"
case "$PKG_MGR" in
    apt)
        sudo apt-get update
        sudo apt-get install -y build-essential pkg-config \
            libgtk-4-dev libadwaita-1-dev libglib2.0-dev \
            libwayland-dev libxkbcommon-dev libudev-dev libhidapi-dev libpulse-dev curl
        ;;
    dnf)
        sudo dnf install -y gcc pkgconf-pkg-config gtk4-devel libadwaita-devel \
            glib2-devel wayland-devel libxkbcommon-devel systemd-devel hidapi-devel pulseaudio-libs-devel curl
        ;;
    pacman)
        sudo pacman -S --needed --noconfirm base-devel pkgconf gtk4 libadwaita \
            glib2 wayland libxkbcommon hidapi libpulse curl
        ;;
esac

say "2/5 Rust toolchain"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
if ! command -v cargo >/dev/null 2>&1; then
    note "cargo not found; installing Rust with rustup into ~/.cargo"
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
    . "$HOME/.cargo/env"
else
    note "Using $(cargo --version)"
fi

say "3/5 Building Kemove"
bin=target/release/kemove
if [ -x "$bin" ] && [ -z "$(find src Cargo.toml Cargo.lock -newer "$bin" 2>/dev/null)" ]; then
    note "Already built and up to date ($bin)"
else
    note "Building release binary (the first build can take several minutes)..."
    cargo build --release
fi

say "4/5 Installing the app"
install -Dm755 target/release/kemove "$HOME/.local/bin/kemove"
mkdir -p "$HOME/.local/share/applications"
sed "s|^Exec=.*|Exec=$HOME/.local/bin/kemove|" \
    dist/kemove.desktop > "$HOME/.local/share/applications/kemove.desktop"
chmod 644 "$HOME/.local/share/applications/kemove.desktop"
update-desktop-database "$HOME/.local/share/applications" >/dev/null 2>&1 || true
note "$HOME/.local/bin/kemove and the Kemove app-menu entry"

say "5/5 Keyboard access (sudo)"
sudo install -Dm644 packaging/70-kemove-input.rules \
    /etc/udev/rules.d/70-kemove-input.rules
sudo udevadm control --reload-rules
sudo udevadm trigger --subsystem-match=input --action=change
sudo udevadm trigger --subsystem-match=hidraw --action=change
sudo udevadm settle
note "installed /etc/udev/rules.d/70-kemove-input.rules"
note "replug the keyboard once if it was already connected"

echo
printf '\033[1;32mDone.\033[0m Launch "Kemove" from your app menu, or run: %s/.local/bin/kemove\n' "$HOME"
note "Enable Settings -> Start at login in the app to create/start kemove.service."
note "Update later with: git pull && ./install.sh"
