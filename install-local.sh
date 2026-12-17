#!/usr/bin/env bash
# Builds Glint and installs it for this user only (no sudo): ~/.local/bin, the app menu and the icon.
# Run it again after any change to test the new build. Remove with: ./install-local.sh --remove
set -euo pipefail
ROOT="$(cd "$(dirname "$0")" && pwd)"
APP_ID=io.github.webhookstudios.Glint
BIN="$HOME/.local/bin/glint"
APPS="$HOME/.local/share/applications"
ICONS="$HOME/.local/share/icons/hicolor"

if [ "${1:-}" = "--remove" ]; then
    rm -f "$BIN" "$APPS/$APP_ID.desktop" "$ICONS/scalable/apps/$APP_ID.svg" "$ICONS/256x256/apps/$APP_ID.png"
    echo "Glint removed. Your photos list is kept in ~/.local/share/glint."
    exit 0
fi

cargo build --release -p glint --manifest-path "$ROOT/Cargo.toml"
mkdir -p "$HOME/.local/bin" "$APPS" "$ICONS/scalable/apps" "$ICONS/256x256/apps"
install -m 755 "$ROOT/target/release/glint" "$BIN"
install -m 644 "$ROOT/packaging/linux/$APP_ID.svg" "$ICONS/scalable/apps/"
install -m 644 "$ROOT/app/assets/glint-256.png" "$ICONS/256x256/apps/$APP_ID.png"
# The menu entry points at the full path so it works even when ~/.local/bin is not on PATH.
sed "s|^Exec=glint|Exec=$BIN|" "$ROOT/packaging/linux/$APP_ID.desktop" > "$APPS/$APP_ID.desktop"
chmod 644 "$APPS/$APP_ID.desktop"
command -v update-desktop-database >/dev/null && update-desktop-database "$APPS" 2>/dev/null || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t "$ICONS" 2>/dev/null || true
echo "Glint $("$BIN" --version 2>/dev/null || true) installed. Find it in the app menu, or run: glint"
