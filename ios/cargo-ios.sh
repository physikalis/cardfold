#!/bin/bash
# Von Xcode vor dem Linken aufgerufen: baut android/rust als statische Bibliothek für die gewählte Architektur
# (Gerät: aarch64-apple-ios, Simulator: aarch64-apple-ios-sim bzw. x86_64-apple-ios) und legt sie als
# $BUILT_PRODUCTS_DIR/libcardfold.a ab. Nach dem Muster von build_for_ios_with_cargo.bash aus der Slint-Anleitung.
set -euo pipefail
export PATH="$HOME/.cargo/bin:$PATH"
cd "$SRCROOT/../android/rust"
PROFIL=""; ORDNER=debug
if [ "${CONFIGURATION:-Debug}" = "Release" ]; then PROFIL="--release"; ORDNER=release; fi
LIBS=()
for ARCH in $ARCHS; do
  case "$ARCH:$PLATFORM_NAME" in
    arm64:iphoneos)         T=aarch64-apple-ios ;;
    arm64:iphonesimulator)  T=aarch64-apple-ios-sim ;;
    x86_64:iphonesimulator) T=x86_64-apple-ios ;;
    *) echo "Architektur $ARCH/$PLATFORM_NAME nicht unterstützt" >&2; exit 1 ;;
  esac
  # Öffentlicher Bau: nur frei lizenzierte Logos (data/logos ist nicht im Repository).
  env -u SDKROOT CARDFOLD_NUR_FREIE_LOGOS=1 cargo rustc $PROFIL --lib --target "$T" --crate-type staticlib
  LIBS+=("target/$T/$ORDNER/libcardfold.a")
done
mkdir -p "$BUILT_PRODUCTS_DIR"
lipo -create "${LIBS[@]}" -output "$BUILT_PRODUCTS_DIR/libcardfold.a"
