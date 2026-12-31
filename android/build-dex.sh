#!/bin/sh
# Compiles the Java helpers (keyboard, browser, files, MIDI, Back button) into palco-ime.dex (bundled into the Android library).
# Needs: the Android SDK, and a JDK (or a Java runtime and the Eclipse compiler jar, ECJ).
set -e
cd "$(dirname "$0")"
SDK=${ANDROID_HOME:-$HOME/Android/Sdk}
JAVA=${JAVA:-java}
ECJ=${ECJ:-$HOME/.local/palco-tools/ecj/ecj-3.33.0.jar}
PLATFORM="$SDK/platforms/${PLATFORM:-android-34}/android.jar"
D8="$SDK/build-tools/${BUILD_TOOLS:-34.0.0}/d8"
rm -rf build && mkdir -p build/classes
if [ -f "$ECJ" ]; then
    "$JAVA" -jar "$ECJ" -8 -nowarn -cp "$PLATFORM" -d build/classes java/org/palco/app/*.java
else
    javac -source 8 -target 8 -nowarn -Xlint:-options -bootclasspath "$PLATFORM" -d build/classes java/org/palco/app/*.java
fi
"$D8" --min-api 26 --lib "$PLATFORM" --output build $(find build/classes -name '*.class')
cp build/classes.dex palco-ime.dex
rm -rf build
echo "palco-ime.dex: $(wc -c < palco-ime.dex) bytes"
