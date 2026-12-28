#!/usr/bin/env bash
# Package the release binary for a local Apple Silicon beta.
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
app="$tmp/Palco.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$tmp/Palco.iconset" dist/beta
cp "${CARGO_TARGET_DIR:-target}/release/palco" "$app/Contents/MacOS/Palco"
for n in 16 32 128 256 512; do
  sips -z "$n" "$n" site/icon.png --out "$tmp/Palco.iconset/icon_${n}x$n.png" >/dev/null
  sips -z "$((2*n))" "$((2*n))" site/icon.png --out "$tmp/Palco.iconset/icon_${n}x$n@2x.png" >/dev/null
done
python3 - "$tmp/Palco.iconset" "$app/Contents/Resources/Palco.icns" <<'PYICON'
from pathlib import Path
import struct,sys
def chunk(name,data):
    return struct.pack(">4sI",name,8+len(data))+data
items = zip([b"icp4",b"icp5",b"ic07",b"ic08",b"ic09",b"ic11",b"ic12",b"ic13",b"ic14",b"ic10"],[16,32,128,256,512]*2)
icons = [chunk(code,(Path(sys.argv[1])/f"icon_{n}x{n}{'@2x' if i>=5 else ''}.png").read_bytes()) for i,(code,n) in enumerate(items)]
Path(sys.argv[2]).write_bytes(chunk(b"icns",b"".join(icons)))
PYICON
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Palco</string>
<key>CFBundleExecutable</key><string>Palco</string>
<key>CFBundleIdentifier</key><string>com.tmalaca.palco</string>
<key>CFBundleIconFile</key><string>Palco.icns</string>
<key>CFBundleShortVersionString</key><string>0.7.3</string>
<key>CFBundleVersion</key><string>70301</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSLocalNetworkUsageDescription</key><string>Palco finds the band and your other devices on this Wi-Fi network.</string>
<key>NSMicrophoneUsageDescription</key><string>Palco uses your microphone for tuning and rehearsal recordings.</string>
</dict></plist>
PLIST
cp LICENSE "$app/Contents/Resources/LICENSE.txt"
cp packaging/THIRD-PARTY.txt "$app/Contents/Resources/"
cp assets/fonts/*LICENSE* "$app/Contents/Resources/"
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
ditto -c -k --keepParent "$app" dist/beta/Palco-macOS-arm64.zip
