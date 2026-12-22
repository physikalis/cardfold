#!/usr/bin/env bash
# Baut libcardfold.so für arm64 unter Linux (F-Droid-Bauserver) und legt sie in app/src/main/jniLibs ab.
# Erwartet: rustup mit Ziel aarch64-linux-android, ANDROID_NDK_HOME (oder ANDROID_NDK) auf NDK 28.2.13676358.
set -euo pipefail
cd "$(dirname "$0")"
NDK="${ANDROID_NDK_HOME:-${ANDROID_NDK:-}}"
[ -n "$NDK" ] || { echo "ANDROID_NDK_HOME fehlt" >&2; exit 1; }
TC="$NDK/toolchains/llvm/prebuilt/linux-x86_64"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$TC/bin/aarch64-linux-android28-clang"
export CC_aarch64_linux_android="$TC/bin/aarch64-linux-android28-clang"
export CXX_aarch64_linux_android="$TC/bin/aarch64-linux-android28-clang++"
export AR_aarch64_linux_android="$TC/bin/llvm-ar"
cd rust
cargo build --locked --release --target aarch64-linux-android
mkdir -p ../app/src/main/jniLibs/arm64-v8a
cp target/aarch64-linux-android/release/libcardfold.so ../app/src/main/jniLibs/arm64-v8a/
cp "$TC/sysroot/usr/lib/aarch64-linux-android/libc++_shared.so" ../app/src/main/jniLibs/arm64-v8a/
"$TC/bin/llvm-strip" ../app/src/main/jniLibs/arm64-v8a/libc++_shared.so
