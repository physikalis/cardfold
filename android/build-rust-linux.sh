#!/usr/bin/env bash
# Baut libcardfold.so für arm64 unter Linux (F-Droid-Bauserver) und legt sie in app/src/main/jniLibs ab.
# ABI=x86_64 baut stattdessen für den Emulator (nur zum Prüfen, nicht für die Weitergabe).
# Erwartet: rustup mit Ziel aarch64-linux-android, ANDROID_NDK_HOME (oder ANDROID_NDK) auf NDK 28.2.13676358.
set -euo pipefail
cd "$(dirname "$0")"
NDK="${ANDROID_NDK_HOME:-${ANDROID_NDK:-}}"
[ -n "$NDK" ] || { echo "ANDROID_NDK_HOME fehlt" >&2; exit 1; }
TC="$NDK/toolchains/llvm/prebuilt/linux-x86_64"
ABI="${ABI:-arm64-v8a}"
case "$ABI" in
  arm64-v8a) ZIEL=aarch64-linux-android ;;
  x86_64) ZIEL=x86_64-linux-android ;;
  *) echo "ABI $ABI kennt dieses Skript nicht" >&2; exit 1 ;;
esac
unter="${ZIEL//-/_}"
export "CARGO_TARGET_${unter^^}_LINKER=$TC/bin/${ZIEL}28-clang"
export "CC_$unter=$TC/bin/${ZIEL}28-clang"
export "CXX_$unter=$TC/bin/${ZIEL}28-clang++"
export "AR_$unter=$TC/bin/llvm-ar"
cd rust
cargo build --locked --release --target "$ZIEL"
mkdir -p "../app/src/main/jniLibs/$ABI"
cp "target/$ZIEL/release/libcardfold.so" "../app/src/main/jniLibs/$ABI/"
cp "$TC/sysroot/usr/lib/$ZIEL/libc++_shared.so" "../app/src/main/jniLibs/$ABI/"
"$TC/bin/llvm-strip" "../app/src/main/jniLibs/$ABI/libc++_shared.so"
