#!/usr/bin/env bash
# Builds the jailbroken iOS package: dist/rustycache-<version>-ios-arm64.ipa
#
# Run on macOS with Xcode command line tools (the iOS SDK is needed for
# linking) and the Rust target installed:
#   rustup target add aarch64-apple-ios
#
# The binary is fake-signed with ldid (platform-application + no-sandbox
# entitlements) when available, otherwise ad-hoc codesign is used; both are
# installable on jailbroken devices / TrollStore.
set -euo pipefail
cd "$(dirname "$0")/../.."

VER="$(grep -m1 '^version' Cargo.toml | sed -E 's/.*"([^"]+)".*/\1/')"
TARGET="aarch64-apple-ios"
BIN="target/${TARGET}/release/rustycache"

cargo build --release --target "$TARGET" --bin rustycache

[ -f "$BIN" ] || { echo "HATA: binary not found: $BIN" >&2; exit 1; }

rm -rf dist/Payload
APP="dist/Payload/RustyCache.app"
mkdir -p "$APP"
cp "$BIN" "$APP/rustycache"
cp packaging/ios/AppIcon*.png packaging/ios/iTunesArtwork "$APP/"
sed "s/__VERSION__/$VER/g" packaging/ios/Info.plist > "$APP/Info.plist"

if command -v ldid >/dev/null 2>&1; then
    ldid -S"packaging/ios/entitlements.plist" "$APP/rustycache"
    echo "Fake-signed with ldid."
else
    codesign --force --sign - "$APP/rustycache" >/dev/null 2>&1 || true
    echo "Signed ad-hoc with codesign (ldid not installed)."
fi

OUT="dist/rustycache-${VER}-ios-arm64.ipa"
rm -f "$OUT"
(cd dist && zip -qry "rustycache-${VER}-ios-arm64.ipa" Payload)
rm -rf dist/Payload
echo "IPA: $OUT"
