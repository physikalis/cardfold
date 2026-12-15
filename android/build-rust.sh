#!/usr/bin/env bash
# Baut libcardfold.so für arm64 und legt sie in app/src/main/jniLibs ab.
set -e
cd "$(dirname "$0")"
export PATH="/c/Apps/x64/Rust/cargo/bin:$PATH" RUSTUP_HOME='C:\Apps\x64\Rust\rustup' CARGO_HOME='C:\Apps\x64\Rust\cargo'
export ANDROID_HOME='D:\icke\softwareprojekte\_tools\android-sdk' ANDROID_SDK_ROOT='D:\icke\softwareprojekte\_tools\android-sdk'
export ANDROID_NDK_HOME='D:\icke\softwareprojekte\_tools\android-sdk\ndk\28.2.13676358' ANDROID_NDK_ROOT="$ANDROID_NDK_HOME" NDK_HOME="$ANDROID_NDK_HOME"
export JAVA_HOME='C:\Program Files\Android\Android Studio\jbr'
TC='D:\icke\softwareprojekte\_tools\android-sdk\ndk\28.2.13676358\toolchains\llvm\prebuilt\windows-x86_64\bin'
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$TC\\aarch64-linux-android28-clang.cmd"
export CC_aarch64_linux_android="$TC\\aarch64-linux-android28-clang.cmd" CXX_aarch64_linux_android="$TC\\aarch64-linux-android28-clang++.cmd"
export AR_aarch64_linux_android="$TC\\llvm-ar.exe"
PROFILE=${1:-release}
cd rust
if [ "$PROFILE" = release ]; then cargo build -j 2 --release --target aarch64-linux-android; else cargo build -j 2 --target aarch64-linux-android; fi
mkdir -p ../app/src/main/jniLibs/arm64-v8a
cp "target/aarch64-linux-android/$PROFILE/libcardfold.so" ../app/src/main/jniLibs/arm64-v8a/
cp "/d/icke/softwareprojekte/_tools/android-sdk/ndk/28.2.13676358/toolchains/llvm/prebuilt/windows-x86_64/sysroot/usr/lib/aarch64-linux-android/libc++_shared.so" ../app/src/main/jniLibs/arm64-v8a/
"/d/icke/softwareprojekte/_tools/android-sdk/ndk/28.2.13676358/toolchains/llvm/prebuilt/windows-x86_64/bin/llvm-strip.exe" ../app/src/main/jniLibs/arm64-v8a/libc++_shared.so
ls -la ../app/src/main/jniLibs/arm64-v8a/
