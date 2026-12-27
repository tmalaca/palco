#!/bin/sh
# Every Linux package, in dist/: .tar.gz (any distribution), .deb (Debian, Ubuntu, Mint,
# Pop!_OS…), .rpm (Fedora, openSUSE, RHEL…), .AppImage (runs anywhere, no install) and
# .pkg.tar.zst (Arch, Manjaro, EndeavourOS). Run from the app folder.
# Needs: dpkg-deb and fakeroot (Debian/Ubuntu), cargo-generate-rpm (cargo install
# cargo-generate-rpm), appimagetool and its runtime (APPIMAGETOOL / APPIMAGE_RUNTIME),
# python3 and zstd.
set -e
./packaging/linux/make-package.sh
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
stage="dist/palco-$version-linux-x86_64"
desc="Songbook: chord charts, sets and an AI studio that turns a recording into a chart"

# the files as a system package installs them
root=target/pkgroot
rm -rf "$root"
install -Dm755 "$stage/palco" "$root/usr/lib/palco/palco"
install -Dm644 "$stage/libwebgpu_dawn.so" "$root/usr/lib/palco/libwebgpu_dawn.so"
mkdir -p "$root/usr/bin"
printf '#!/bin/sh\nexec /usr/lib/palco/palco "$@"\n' > "$root/usr/bin/palco"
chmod 755 "$root/usr/bin/palco"
install -Dm644 packaging/linux/palco.desktop "$root/usr/share/applications/palco.desktop"
install -Dm644 "$stage/palco.png" "$root/usr/share/icons/hicolor/256x256/apps/palco.png"
install -Dm644 LICENSE "$root/usr/share/licenses/palco/LICENSE"
install -Dm644 packaging/THIRD-PARTY.txt "$root/usr/share/licenses/palco/THIRD-PARTY.txt"
chmod -R u=rwX,go=rX "$root"
chmod 755 "$root/usr/bin/palco" "$root/usr/lib/palco/palco"
size_kb=$(du -sk "$root/usr" | cut -f1)

# .deb
deb=target/pkgdeb
rm -rf "$deb"
cp -a "$root" "$deb"
mkdir -p "$deb/DEBIAN" "$deb/usr/share/doc/palco"
cat LICENSE packaging/THIRD-PARTY.txt > "$deb/usr/share/doc/palco/copyright"
chmod 755 "$deb/usr/share/doc" "$deb/usr/share/doc/palco"
chmod 644 "$deb/usr/share/doc/palco/copyright"
cat > "$deb/DEBIAN/control" <<CTL
Package: palco
Version: $version
Architecture: amd64
Maintainer: Palco <188579074+cp1975-byte@users.noreply.github.com>
Installed-Size: $size_kb
Depends: libc6 (>= 2.39), libstdc++6, libgcc-s1, libasound2t64 | libasound2, libvulkan1, libegl1, libgl1, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libwayland-egl1, curl
Recommends: xdg-utils
Section: sound
Priority: optional
Homepage: https://github.com/cp1975-byte/palco
Description: $desc
 Palco shows chord charts and lyrics on stage, keeps songs in sets, transposes,
 plays backing tracks and syncs with the Android app over WiFi.
CTL
fakeroot dpkg-deb --build --root-owner-group "$deb" "dist/palco_${version}_amd64.deb"

# .rpm (metadata in Cargo.toml, [package.metadata.generate-rpm])
cargo generate-rpm --target-dir target/portable -o "dist/palco-$version-1.x86_64.rpm"

# .AppImage
appdir=target/Palco.AppDir
rm -rf "$appdir"
cp -a "$root" "$appdir"
rm "$appdir/usr/bin/palco"
printf '#!/bin/sh\nhere=$(dirname "$(readlink -f "$0")")\nexec "$here/usr/lib/palco/palco" "$@"\n' > "$appdir/AppRun"
chmod 755 "$appdir/AppRun"
cp packaging/linux/palco.desktop "$stage/palco.png" "$appdir/"
tool=${APPIMAGETOOL:-$HOME/.local/palco-tools/appimage/appimagetool-x86_64.AppImage}
runtime=${APPIMAGE_RUNTIME:-$HOME/.local/palco-tools/appimage/runtime-x86_64}
ARCH=x86_64 "$tool" --appimage-extract-and-run --no-appstream --runtime-file "$runtime" "$appdir" "dist/Palco-$version-x86_64.AppImage"

# Arch .pkg.tar.zst
python3 -I packaging/linux/arch-package.py "$root" "$version" "$desc" "dist/palco-$version-1-x86_64.pkg.tar.zst"

ls -la dist
