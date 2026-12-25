#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN_SRC="$ROOT_DIR/src-tauri/target/release/antigravity-switcher"
ICON_SRC="$ROOT_DIR/src-tauri/icons/logo.svg"

if [ ! -x "$BIN_SRC" ]; then
  echo "Release binary not found at $BIN_SRC"
  echo "Building first with: pnpm tauri build --no-bundle"
  (cd "$ROOT_DIR" && pnpm tauri build --no-bundle)
fi

mkdir -p "$HOME/.local/bin" \
         "$HOME/.local/share/applications" \
         "$HOME/.local/share/icons/hicolor/scalable/apps"

install -m 755 "$BIN_SRC" "$HOME/.local/bin/antigravity-switcher"
install -m 644 "$ICON_SRC" "$HOME/.local/share/icons/hicolor/scalable/apps/antigravity-switcher.svg"

cat > "$HOME/.local/share/applications/antigravity-switcher.desktop" << EOF
[Desktop Entry]
Version=1.0
Name=Antigravity Switcher
Comment=Local profile switcher for Google Antigravity
Exec=$HOME/.local/bin/antigravity-switcher
Icon=antigravity-switcher
Terminal=false
Type=Application
Categories=Development;Utility;
StartupWMClass=antigravity-switcher
EOF

echo "Installed:"
echo "  Binary:  $HOME/.local/bin/antigravity-switcher"
echo "  Desktop: $HOME/.local/share/applications/antigravity-switcher.desktop"
