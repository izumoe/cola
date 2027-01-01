#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-/opt/android-sdk/ndk/27.3.13750724}"
JNI_OUT="${ROOT_DIR}/platforms/android/app/src/main/jniLibs"

echo "==> Building libcola_ffi.so (arm64-v8a, x86_64, release) via cargo-ndk..."
cargo ndk -t arm64-v8a -t x86_64 -P 26 -o "${JNI_OUT}" build --release -p cola-ffi

echo "==> Verifying JNI exports..."
ls -lh "${JNI_OUT}/arm64-v8a/libcola_ffi.so" "${JNI_OUT}/x86_64/libcola_ffi.so"

echo "==> Building Android debug APK and running JVM contract tests..."
(cd "${ROOT_DIR}/platforms/android" && ./gradlew assembleDebug testDebugUnitTest)

echo "==> Done: ${ROOT_DIR}/platforms/android/app/build/outputs/apk/debug/app-debug.apk"
