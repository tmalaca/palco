#!/bin/sh
# Build the Linux package: dist/palco-<version>-linux-x86_64.tar.gz
# (the program, its icon, a menu entry and install.sh). Run from the app folder.
set -e
# For other computers: whisper.cpp for any 64-bit PC from about 2013 on
# (AVX2), not just this one's processor; its own build folder.
export CARGO_TARGET_DIR=target/portable
GGML_NATIVE=OFF GGML_AVX=ON GGML_AVX2=ON GGML_FMA=ON GGML_F16C=ON cargo build --release --features gpu
bin="$CARGO_TARGET_DIR/release/palco"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
name="palco-$version-linux-x86_64"
out="dist/$name"
rm -rf "$out"
mkdir -p "$out"
cp "$bin" "$out/palco"
strip "$out/palco" 2>/dev/null || true
# the graphics-card library for the voice separation (WebGPU), found next to the program
cp -L "$CARGO_TARGET_DIR/release/libwebgpu_dawn.so" "$out/"
"$bin" --icon "$out/palco.png" 256
cp packaging/linux/palco.desktop packaging/linux/install.sh "$out/"
chmod 755 "$out/install.sh"
cp LICENSE packaging/THIRD-PARTY.txt "$out/"
cat > "$out/README.txt" <<TXT
Palco $version for Linux (64-bit PC)

Install:  ./install.sh          (adds Palco to the applications menu)
Or run it straight away:  ./palco
Remove:   ./install.sh --remove

Needs the ALSA sound library (libasound2), the Vulkan loader (libvulkan1) and curl,
present on almost every desktop. The AI Studio uses the graphics card when there is one (any make); keep
libwebgpu_dawn.so in the same folder as palco.
The AI Studio downloads its models (about 640 MB) the first time it is used.
TXT
tar -C dist -czf "dist/$name.tar.gz" "$name"
echo "dist/$name.tar.gz"
