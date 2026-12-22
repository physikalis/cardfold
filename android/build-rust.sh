#!/usr/bin/env bash
# Baut libcardfold.so für arm64 unter Windows (Git Bash) und legt sie in app/src/main/jniLibs ab.
# Unter Linux (F-Droid): build-rust-linux.sh.
set -e
cd "$(dirname "$0")"
# Pfade dieses Rechners stehen in lokal.env (nicht im Repository); sonst gelten die Umgebungsvariablen.
[ -f lokal.env ] && . ./lokal.env
[ -n "$CARDFOLD_CARGO_BIN" ] && export PATH="$CARDFOLD_CARGO_BIN:$PATH"
export RUSTUP_HOME CARGO_HOME JAVA_HOME
: "${ANDROID_HOME:?ANDROID_HOME fehlt (in lokal.env oder als Umgebungsvariable setzen)}"
NDK_VER=28.2.13676358
export ANDROID_HOME ANDROID_SDK_ROOT="$ANDROID_HOME"
export ANDROID_NDK_HOME="$ANDROID_HOME\\ndk\\$NDK_VER" ANDROID_NDK_ROOT="$ANDROID_HOME\\ndk\\$NDK_VER" NDK_HOME="$ANDROID_HOME\\ndk\\$NDK_VER"
TC="$ANDROID_NDK_HOME\\toolchains\\llvm\\prebuilt\\windows-x86_64\\bin"
NDK_UNIX="$(cygpath -u "$ANDROID_NDK_HOME")/toolchains/llvm/prebuilt/windows-x86_64"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$TC\\aarch64-linux-android28-clang.cmd"
export CC_aarch64_linux_android="$TC\\aarch64-linux-android28-clang.cmd" CXX_aarch64_linux_android="$TC\\aarch64-linux-android28-clang++.cmd"
export AR_aarch64_linux_android="$TC\\llvm-ar.exe"
PROFILE=${1:-release}
cd rust
if [ "$PROFILE" = release ]; then cargo build -j 2 --release --target aarch64-linux-android; else cargo build -j 2 --target aarch64-linux-android; fi
mkdir -p ../app/src/main/jniLibs/arm64-v8a
cp "target/aarch64-linux-android/$PROFILE/libcardfold.so" ../app/src/main/jniLibs/arm64-v8a/
cp "$NDK_UNIX/sysroot/usr/lib/aarch64-linux-android/libc++_shared.so" ../app/src/main/jniLibs/arm64-v8a/
"$NDK_UNIX/bin/llvm-strip.exe" ../app/src/main/jniLibs/arm64-v8a/libc++_shared.so
ls -la ../app/src/main/jniLibs/arm64-v8a/
