#!/bin/bash
# Install the release build for this user only, without sudo. Run again after each build.
set -euo pipefail
cd "$(dirname "$0")/.."
data="${XDG_DATA_HOME:-$HOME/.local/share}"
install -Dm755 target/release/rusty-oats "$HOME/.local/bin/rusty-oats"
install -Dm644 src-tauri/icons/icon.png "$data/icons/hicolor/512x512/apps/rusty-oats.png"
mkdir -p "$data/applications"
# The file name and StartupWMClass both match the window, which is how the dock finds the icon.
cat > "$data/applications/rusty-oats.desktop" <<X
[Desktop Entry]
Type=Application
Name=Oats
Comment=Meeting notes with your Granola account
Exec="$HOME/.local/bin/rusty-oats"
Icon=$data/icons/hicolor/512x512/apps/rusty-oats.png
StartupWMClass=rusty-oats
Categories=Office;
Terminal=false
X
update-desktop-database "$data/applications" 2>/dev/null || true
echo "Installed. Open Oats from your app menu."
