#!/usr/bin/env bash
# Builds the macOS app bundle and a .dmg installer (BETA).
# Run on macOS with Xcode command line tools installed.
#
# Output:
#   dist/RustyCache.app
#   dist/rustycache-<version>-macos-<arch>.zip   (app bundle archive)
#   dist/rustycache-<version>-macos-<arch>.dmg   (drag-to-Applications installer)
set -euo pipefail
cd "$(dirname "$0")/../.."

cargo build --release
VER="$(grep -m1 '^version' Cargo.toml | sed -E 's/.*"([^"]+)".*/\1/')"
ARCH="$(uname -m)"
APP="dist/RustyCache.app"

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/rustycache "$APP/Contents/MacOS/rustycache"

# PNG -> ICNS (best effort; requires macOS sips + iconutil).
if command -v sips >/dev/null 2>&1 && command -v iconutil >/dev/null 2>&1; then
  ICONSET_DIR="$(mktemp -d)/RustyCache.iconset"
  mkdir -p "$ICONSET_DIR"
  for s in 16 32 128 256 512; do
    sips -z "$s" "$s" packaging/icon.png --out "$ICONSET_DIR/icon_${s}x${s}.png" >/dev/null
    d=$((s * 2))
    sips -z "$d" "$d" packaging/icon.png --out "$ICONSET_DIR/icon_${s}x${s}@2x.png" >/dev/null
  done
  iconutil -c icns "$ICONSET_DIR" -o "$APP/Contents/Resources/icon.icns" 2>/dev/null || true
fi

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>RustyCache</string>
    <key>CFBundleDisplayName</key><string>RustyCache</string>
    <key>CFBundleIdentifier</key><string>com.theggsrepo.rustycache</string>
    <key>CFBundleVersion</key><string>${VER}</string>
    <key>CFBundleShortVersionString</key><string>${VER}</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleExecutable</key><string>rustycache</string>
    <key>CFBundleIconFile</key><string>icon.icns</string>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSPrincipalClass</key><string>NSApplication</string>
</dict>
</plist>
PLIST

# Ad-hoc signature so the bundle can start locally (unsigned beta build).
codesign --force --deep --sign - "$APP" >/dev/null 2>&1 || true

OUT="dist/rustycache-${VER}-macos-${ARCH}.zip"
rm -f "$OUT"
(cd dist && zip -qry "$(basename "$OUT")" RustyCache.app)
echo "ZIP: $OUT (BETA)"

# Drag-to-Applications .dmg (best effort: needs hdiutil, available on macOS).
DMG="dist/rustycache-${VER}-macos-${ARCH}.dmg"
if command -v hdiutil >/dev/null 2>&1; then
  DMG_STAGE="$(mktemp -d)/dmg"
  mkdir -p "$DMG_STAGE"
  cp -R "$APP" "$DMG_STAGE/RustyCache.app"
  ln -s /Applications "$DMG_STAGE/Applications"
  rm -f "$DMG"
  hdiutil create -volname "RustyCache" -srcfolder "$DMG_STAGE" -ov -format UDZO "$DMG" >/dev/null
  echo "DMG: $DMG (BETA)"
else
  echo "hdiutil not found — skipped .dmg" >&2
fi
