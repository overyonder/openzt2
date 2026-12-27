#!/usr/bin/env bash
# Builds libopenzt2.so for one Android ABI.
#
#   build-abi.sh <arm64-v8a|x86_64> [out dir]
set -euo pipefail

DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$DIR/.."

export ANDROID_HOME="${ANDROID_HOME:-$HOME/.local/android-sdk}"
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$ANDROID_HOME/ndk/27.2.12479018}"
export PATH="$HOME/.cargo/bin:$ANDROID_HOME/platform-tools:$PATH"
# Phones with 16 KB memory pages (Android 15+) need the library's load
# segments and the end of its read-only area aligned to 16 KB. Without
# these flags the arm64 library only ends that area on a 4 KB boundary
# and can fail to load on such phones. NDK r28+ does this by default.
export RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,-z,common-page-size=16384"

abi="$1"
case "$abi" in
  arm64-v8a) target=aarch64-linux-android ;;
  x86_64)    target=x86_64-linux-android ;;
  *) echo "unknown abi: $abi" >&2; exit 1 ;;
esac
out="${2:-/tmp/opencode/openzt2-apk/lib-$abi}"

echo "Building $abi ($target)"
cargo ndk -P 26 -t "$target" -o "$out" build --release -p openzt2_game --lib
test -f "$out/$abi/libopenzt2.so"
echo "library: $out/$abi/libopenzt2.so"
