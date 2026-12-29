#!/bin/sh
# Compiles the Java helpers (keyboard, browser, files, MIDI, Back button) into palco-ime.dex (bundled into the Android library).
# Needs: a Java runtime, the Eclipse compiler jar (ECJ) and the Android SDK.
set -e
cd "$(dirname "$0")"
SDK=${ANDROID_HOME:-$HOME/Android/Sdk}
JAVA=${JAVA:-java}
ECJ=${ECJ:-$HOME/.local/palco-tools/ecj/ecj-3.33.0.jar}
rm -rf build && mkdir -p build/classes
"$JAVA" -jar "$ECJ" -8 -nowarn -cp "$SDK/platforms/android-34/android.jar" -d build/classes java/org/palco/app/Ime.java java/org/palco/app/Web.java java/org/palco/app/Files.java java/org/palco/app/Midi.java java/org/palco/app/Life.java
"$SDK/build-tools/34.0.0/d8" --min-api 26 --lib "$SDK/platforms/android-34/android.jar" --output build $(find build/classes -name '*.class')
cp build/classes.dex palco-ime.dex
rm -rf build
echo "palco-ime.dex: $(wc -c < palco-ime.dex) bytes"
