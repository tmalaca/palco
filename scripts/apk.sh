#!/usr/bin/env bash
# Package the native library with the beta manifest. The test key is temporary unless supplied.
set -euo pipefail
cd "$(dirname "$0")/.."
sdk=${ANDROID_HOME:?Set ANDROID_HOME}
tools="$sdk/build-tools/${BUILD_TOOLS:-36.0.0}"
abi=${1:-arm64-v8a}
case "$abi" in
  arm64-v8a) rust=aarch64-linux-android ;;
  x86_64) rust=x86_64-linux-android ;;
  *) exit 2 ;;
esac
out="$PWD/dist/beta"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/lib/$abi" "$tmp/res/drawable-nodpi" "$out"
cp "${CARGO_TARGET_DIR:-target}/$rust/release/libpalco.so" "$tmp/lib/$abi/"
cp site/icon.png "$tmp/res/drawable-nodpi/"
"$tools/aapt2" compile --dir "$tmp/res" -o "$tmp/res.zip"
"$tools/aapt2" link -I "$sdk/platforms/android-36/android.jar" --manifest android/AndroidManifest.xml -o "$tmp/base.apk" "$tmp/res.zip"
(cd "$tmp" && zip -q -0 base.apk "lib/$abi/libpalco.so")
"$tools/zipalign" -P 16 -f 4 "$tmp/base.apk" "$tmp/aligned.apk"
if [[ -z "${PALCO_KEYSTORE:-}" ]]; then
  PALCO_KEYSTORE="$tmp/test.jks"
  export PALCO_KEY_PASS=$(openssl rand -hex 24)
  keytool -genkeypair -alias palco -keystore "$PALCO_KEYSTORE" -storepass:env PALCO_KEY_PASS -keypass:env PALCO_KEY_PASS -dname "CN=Palco test build" -keyalg RSA -keysize 2048 -validity 3650
fi
apk="$out/Palco-$abi.apk"
"$tools/apksigner" sign --ks "$PALCO_KEYSTORE" --ks-pass env:PALCO_KEY_PASS --key-pass env:PALCO_KEY_PASS --v4-signing-enabled false --out "$apk" "$tmp/aligned.apk"
"$tools/apksigner" verify --verbose "$apk"
"$tools/zipalign" -c -P 16 4 "$apk"
