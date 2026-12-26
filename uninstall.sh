#!/usr/bin/env bash
# Remove the native Kemove app and its system integration.
# Keeps ~/.config/kemove unless --purge is passed.
set -euo pipefail

say() { printf '\n\033[1;32m==> %s\033[0m\n' "$*"; }
note() { printf '    %s\n' "$*"; }
purge=0

if [ "${1:-}" = "--help" ]; then
    cat <<'EOF'
Usage: ./uninstall.sh [--purge]
Removes the user binary, desktop entry, login-startup files, and the KEMOVE
udev rule. --purge also removes ~/.config/kemove.
EOF
    exit 0
fi

if [ "${1:-}" = "--purge" ]; then
    purge=1
fi

if [ "$(id -u)" = 0 ]; then
    echo "Run ./uninstall.sh as your normal user (not with sudo)."
    exit 1
fi

say "Stopping Kemove"
if command -v systemctl >/dev/null 2>&1; then
    systemctl --user disable --now kemove.service >/dev/null 2>&1 || true
    systemctl --user daemon-reload >/dev/null 2>&1 || true
fi
pkill -x kemove >/dev/null 2>&1 || true

say "Removing user files"
rm -f \
    "$HOME/.local/bin/kemove" \
    "$HOME/.local/share/applications/kemove.desktop" \
    "$HOME/.config/systemd/user/kemove.service" \
    "$HOME/.config/autostart/kemove.desktop"
update-desktop-database "$HOME/.local/share/applications" >/dev/null 2>&1 || true

say "Removing the keyboard access rule (sudo)"
sudo rm -f /etc/udev/rules.d/70-kemove-input.rules
sudo udevadm control --reload-rules
sudo udevadm trigger --subsystem-match=input --action=change || true
sudo udevadm trigger --subsystem-match=hidraw --action=change || true

if [ "$purge" = 1 ]; then
    say "Removing settings"
    rm -rf "$HOME/.config/kemove"
    note "removed $HOME/.config/kemove"
else
    note "kept $HOME/.config/kemove (use --purge to remove settings)"
fi

echo
printf '\033[1;32mDone.\033[0m Kemove was removed.\n'
