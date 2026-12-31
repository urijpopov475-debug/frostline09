#!/usr/bin/env bash
# Package the current web/ files. No NDK, Gradle, server, or download at runtime.
set -euo pipefail
cd "$(dirname "$0")/.."
sdk=${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}
tools="$sdk/build-tools/${ANDROID_BUILD_TOOLS:-35.0.0}"
platform="$sdk/platforms/android-35/android.jar"
if [[ ! -f "$platform" || ! -x "$tools/aapt2" ]]; then
    echo "Set ANDROID_HOME to an SDK containing platforms;android-35 and build-tools;35.0.0." >&2
    exit 1
fi
for file in web/index.html web/frostline09.wasm web/icon-192.png; do
    test -s "$file" || { echo "Missing asset: $file" >&2; exit 1; }
done
mkdir -p target dist
work=$(mktemp -d "$PWD/target/offline.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
mkdir -p "$work/res/drawable-nodpi" "$work/classes" "$work/dex"
cp web/icon-192.png "$work/res/drawable-nodpi/train.png"
"$tools/aapt2" compile --dir "$work/res" -o "$work/resources.zip"
"$tools/aapt2" link -I "$platform" --manifest android/AndroidManifest.xml \
    -A web -o "$work/raw.apk" "$work/resources.zip"

java -m jdk.compiler/com.sun.tools.javac.Main -encoding UTF-8 -source 8 -target 8 \
    -Xlint:-options -bootclasspath "$tools/core-lambda-stubs.jar:$platform" -d "$work/classes" android/TrainActivity.java
"$tools/d8" --min-api 26 --lib "$platform" --output "$work/dex" \
    "$work"/classes/io/frostline09/offline/*.class
zip -q -j "$work/raw.apk" "$work/dex/classes.dex"
"$tools/zipalign" -f 4 "$work/raw.apk" "$work/aligned.apk"

# Local test signing identity. Keep outside the distributable and reuse on rebuild.
keydir="$PWD/target/android-debug"
mkdir -p "$keydir"
if [[ ! -f "$keydir/debug.p12" ]]; then
    (
        umask 077
        openssl rand -hex 24 > "$keydir/pass"
        keytool -genkeypair -alias frostline -storetype PKCS12 -keystore "$keydir/debug.p12" \
            -storepass:file "$keydir/pass" -keyalg RSA -keysize 2048 -validity 10000 \
            -dname "CN=Frostline Local Debug"
    )
fi
"$tools/apksigner" sign --ks "$keydir/debug.p12" --ks-pass "file:$keydir/pass" \
    --v4-signing-enabled false --out "$work/game.apk" "$work/aligned.apk"
"$tools/apksigner" verify --verbose "$work/game.apk"
"$tools/zipalign" -c 4 "$work/game.apk"
unzip -p "$work/game.apk" assets/frostline09.wasm | cmp - web/frostline09.wasm
mv "$work/game.apk" dist/frostline09-debug.apk
echo "Built dist/frostline09-debug.apk"
