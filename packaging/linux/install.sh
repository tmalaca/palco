#!/bin/sh
# Install Palco for this user (no administrator password needed).
# Run from the unpacked folder:  ./install.sh      Remove with:  ./install.sh --remove
set -e
here=$(cd "$(dirname "$0")" && pwd)
bin="$HOME/.local/bin"
lib="$HOME/.local/lib/palco"
apps="$HOME/.local/share/applications"
icons="$HOME/.local/share/icons/hicolor/256x256/apps"
if [ "$1" = "--remove" ]; then
    rm -f "$bin/palco" "$apps/palco.desktop" "$icons/palco.png"
    rm -rf "$lib"
    echo "Palco removed (your songs stay in ~/.local/share/Palco)."
    exit 0
fi
mkdir -p "$bin" "$lib" "$apps" "$icons"
# the program and its graphics-card library live together; a link puts it on the PATH
rm -f "$bin/palco"
cp "$here/palco" "$here/libwebgpu_dawn.so" "$lib/"
chmod 755 "$lib/palco"
ln -s "$lib/palco" "$bin/palco"
cp "$here/palco.png" "$icons/palco.png"
sed "s|^Exec=palco|Exec=$lib/palco|" "$here/palco.desktop" > "$apps/palco.desktop"
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$apps" >/dev/null 2>&1 || true
echo "Palco installed: find it in the applications menu, or run $bin/palco"
