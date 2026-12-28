#!/bin/sh
# Builds the picture engine for phones (arm64) and the emulator (x86_64) into the app's jniLibs.
# Usage: rust/build.sh [debug|release]
set -eu
cd "$(dirname "$0")"
SDK="${ANDROID_HOME:-$HOME/Android/Sdk}"
NDK="${ANDROID_NDK_HOME:-$(ls -d "$SDK"/ndk/* | sort -V | tail -1)}"
BIN="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin"
API=26
export AR_aarch64_linux_android="$BIN/llvm-ar" AR_x86_64_linux_android="$BIN/llvm-ar"
export CC_aarch64_linux_android="$BIN/aarch64-linux-android$API-clang" CC_x86_64_linux_android="$BIN/x86_64-linux-android$API-clang"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$CC_aarch64_linux_android" CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$CC_x86_64_linux_android"
# Newer phones use 16 KB memory pages.
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
export CARGO_TARGET_X86_64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
cargo build --release --lib --target aarch64-linux-android --target x86_64-linux-android
OUT=../app/src/main/jniLibs
mkdir -p "$OUT/arm64-v8a" "$OUT/x86_64"
cp target/aarch64-linux-android/release/libglint_mobile.so "$OUT/arm64-v8a/"
cp target/x86_64-linux-android/release/libglint_mobile.so "$OUT/x86_64/"
ls -l "$OUT"/*/*.so
