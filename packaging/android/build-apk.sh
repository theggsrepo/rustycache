#!/usr/bin/env bash
# Builds the Android APK (release, signed).
#
# Requirements:
#   - Rust with the Android target: `rustup target add aarch64-linux-android`
#   - Android SDK with platforms;android-34, build-tools;34.0.0 and an NDK
#   - JDK 17 (`keytool` is used to create a keystore if none exists)
#   - `cargo install cargo-apk --locked`
#
# Environment:
#   ANDROID_HOME                  Android SDK root (required)
#   ANDROID_NDK_HOME              NDK directory (defaults to the newest under $ANDROID_HOME/ndk)
#   ANDROID_TARGET                Rust target triple (default: aarch64-linux-android)
#   ANDROID_KEYSTORE              signing keystore (default: ~/.android/debug.keystore)
#   ANDROID_KEYSTORE_PASSWORD     keystore password (default: android)
set -euo pipefail
cd "$(dirname "$0")/../.."

: "${ANDROID_HOME:?set ANDROID_HOME to your Android SDK}"
if [ -z "${ANDROID_NDK_HOME:-}" ]; then
  ANDROID_NDK_HOME="$(ls -d "$ANDROID_HOME"/ndk/* 2>/dev/null | sort -V | tail -n 1 || true)"
fi
[ -n "${ANDROID_NDK_HOME:-}" ] || { echo "Android NDK not found under $ANDROID_HOME/ndk" >&2; exit 1; }
export ANDROID_NDK_HOME

# Sign with a keystore. Sideloaded beta builds use the standard Android debug
# keystore unless a release keystore is supplied.
KEYSTORE="${ANDROID_KEYSTORE:-$HOME/.android/debug.keystore}"
KEYSTORE_PASS="${ANDROID_KEYSTORE_PASSWORD:-android}"
if [ ! -f "$KEYSTORE" ]; then
  mkdir -p "$(dirname "$KEYSTORE")"
  keytool -genkeypair -keystore "$KEYSTORE" -storepass "$KEYSTORE_PASS" \
    -alias androiddebugkey -keypass "$KEYSTORE_PASS" -keyalg RSA -keysize 2048 \
    -validity 10000 -dname "CN=Android Debug,O=Android,C=US" >/dev/null
fi
export CARGO_APK_RELEASE_KEYSTORE="$KEYSTORE"
export CARGO_APK_RELEASE_KEYSTORE_PASSWORD="$KEYSTORE_PASS"

# 16 KB ELF segment alignment, required on Android 15+ devices with 16 KB
# pages. cargo-apk ignores `.cargo/config.toml` rustflags, so pass it here.
export RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=-Wl,-z,max-page-size=16384"

TARGET="${ANDROID_TARGET:-aarch64-linux-android}"
cargo apk build --release --lib --target "$TARGET"

VER="$(grep -m1 '^version' Cargo.toml | sed -E 's/.*"([^"]+)".*/\1/')"
ABI="arm64"
[ "$TARGET" = "x86_64-linux-android" ] && ABI="x86_64"
mkdir -p dist
APK="$(find target -path "*${TARGET}*" -name 'rustycache.apk' -print -quit 2>/dev/null || true)"
[ -n "$APK" ] || APK="$(find target -name 'rustycache.apk' -print -quit)"
cp "$APK" "dist/rustycache-${VER}-android-${ABI}.apk"
echo "APK: dist/rustycache-${VER}-android-${ABI}.apk"
