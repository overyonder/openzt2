#!/usr/bin/env bash
# Packages the OpenZT2 Android APK without Gradle.
#
#   package-apk.sh <abi> <libopenzt2.so> <versionCode> <extract|noextract> <out.apk>
#
# `extract`    -> 52 MB APK: deflated native lib, extractNativeLibs="true".
#                 Android extracts the ~144 MB library at install time.
# `noextract`  -> ~145 MB APK: stored, 16 KB page-aligned native lib and
#                 extractNativeLibs="false". Nothing is extracted; the library
#                 is mapped straight out of the APK (what Play Store ships).
set -euo pipefail

DIR="$(cd "$(dirname "$0")" && pwd)"

export PATH="$HOME/.local/jdk/bin:$PATH"
BT="${ANDROID_BUILD_TOOLS:-/home/fanom/.local/android-sdk/build-tools/35.0.0}"
AJ="${ANDROID_JAR:-/home/fanom/.local/android-sdk/platforms/android-35/android.jar}"
PKG="${PKG_DIR:-/tmp/opencode/openzt2-apk}"
JKS="${OPENZT2_KEYSTORE:-$HOME/.local/share/openzt2/openzt2-release.jks}"
JKS_PASS="${OPENZT2_KEYSTORE_PASS:-openzt2}"
JAVA_SRC_DIR="${JAVA_SRC_DIR:-$DIR/android}"

abi="$1"; lib="$2"; version_code="$3"; mode="$4"; out="$5"

cd "$PKG"
work="build-$mode-$abi"
rm -rf "$work"
mkdir -p "$work/lib/$abi"

[ -f "$lib" ] || { echo "missing library: $lib" >&2; exit 1; }

# Compile the activity subclasses into classes.dex (rebuild when they change).
if [ ! -f "$PKG/dexout/classes.dex" ] \
   || [ -n "$(find "$JAVA_SRC_DIR" -name '*.java' -newer "$PKG/dexout/classes.dex" -print -quit)" ]; then
  rm -rf "$PKG/javacls" "$PKG/dexout"
  mkdir -p "$PKG/javacls" "$PKG/dexout"
  mapfile -t JAVA_SOURCES < <(find "$JAVA_SRC_DIR" -name '*.java' | sort)
  javac --release 8 -nowarn -classpath "$AJ" -d "$PKG/javacls" "${JAVA_SOURCES[@]}"
  # Include every class, so nested classes are not dropped from classes.dex.
  mapfile -t JAVA_CLASSES < <(find "$PKG/javacls" -name '*.class' | sort)
  "$BT/d8" --release --min-api 26 --lib "$AJ" --output "$PKG/dexout" "${JAVA_CLASSES[@]}"
fi
[ -f "$PKG/dexout/classes.dex" ] || { echo "missing classes.dex" >&2; exit 1; }

case "$mode" in
  extract)   extract_flag="true"  ;;
  noextract) extract_flag="false" ;;
  *) echo "mode must be extract or noextract" >&2; exit 1 ;;
esac

# Per-variant manifest: only extractNativeLibs differs.
sed "s/android:extractNativeLibs=\"[a-z]*\"/android:extractNativeLibs=\"$extract_flag\"/" \
  "$DIR/AndroidManifest.xml" > "$work/AndroidManifest.xml"

rm -f "$work/resources.zip"
"$BT/aapt2" compile --dir "$DIR/res" -o "$work/resources.zip"

"$BT/aapt2" link \
  -o "$work/base.apk" \
  -I "$AJ" \
  --manifest "$work/AndroidManifest.xml" \
  --replace-version \
  --min-sdk-version 26 --target-sdk-version 35 \
  --version-code "$version_code" --version-name 1.2.1 \
  "$work/resources.zip"

cp "$work/base.apk" "$work/unsigned.apk"
cp "$lib" "$work/lib/$abi/libopenzt2.so"
cp "$PKG/dexout/classes.dex" "$work/classes.dex"

# Code and library payload, appended in a stable order.
(cd "$work" && zip -q -X unsigned.apk classes.dex)
if [ "$mode" = noextract ]; then
  (cd "$work" && zip -q -0 -X unsigned.apk "lib/$abi/libopenzt2.so")
else
  (cd "$work" && zip -q -9 -X unsigned.apk "lib/$abi/libopenzt2.so")
fi

rm -f "$work/aligned.apk" "$out"
if [ "$mode" = noextract ]; then
  "$BT/zipalign" -P 16 -f 4 "$work/unsigned.apk" "$work/aligned.apk"
else
  "$BT/zipalign" -f 4 "$work/unsigned.apk" "$work/aligned.apk"
fi

"$BT/apksigner" sign \
  --ks "$JKS" --ks-pass "pass:$JKS_PASS" --key-pass "pass:$JKS_PASS" \
  --min-sdk-version 26 \
  --out "$out" "$work/aligned.apk"

"$BT/apksigner" verify "$out" >/dev/null
echo "built $out ($(stat -c%s "$out") bytes)"
