#!/usr/bin/env bash
#
# rustycache — AppImage desktop integration ("installable" AppImage).
#
# Copies the AppImage to ~/.local/bin and registers it in the application
# menu (desktop entry + icon). Removes everything with --uninstall.
#
# Usage:
#   ./packaging/install-appimage.sh <rustycache.AppImage>
#   ./packaging/install-appimage.sh --uninstall

set -euo pipefail

APP="rustycache"
BIN_DIR="$HOME/.local/bin"
DESKTOP_DIR="$HOME/.local/share/applications"
ICON_DIR="$HOME/.local/share/icons/hicolor/256x256/apps"

say() { printf '\033[1;34m==>\033[0m %s\n' "$*"; }
die() { printf 'HATA: %s\n' "$*" >&2; exit 1; }

if [[ "${1:-}" == "--uninstall" ]]; then
    say "AppImage entegrasyonu kaldırılıyor..."
    rm -f "$BIN_DIR/$APP.AppImage" "$DESKTOP_DIR/$APP.desktop" "$ICON_DIR/$APP.png"
    update-desktop-database "$DESKTOP_DIR" 2>/dev/null || true
    say "Kaldırıldı."
    exit 0
fi

APPIMAGE="${1:-${APPIMAGE:-}}"
[[ -n "$APPIMAGE" && -f "$APPIMAGE" ]] || die "Kullanım: $0 <rustycache.AppImage>"
[[ -x "$APPIMAGE" ]] || die "Dosya çalıştırılabilir değil (önce: chmod +x)."

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
[[ -f "$SCRIPT_DIR/$APP.desktop" ]] || die "Masaüstü dosyası yok: $SCRIPT_DIR/$APP.desktop"
[[ -f "$SCRIPT_DIR/icon.png" ]] || die "Simge yok: $SCRIPT_DIR/icon.png"

say "AppImage kuruluyor: $BIN_DIR"
mkdir -p "$BIN_DIR" "$DESKTOP_DIR" "$ICON_DIR"

# Mutlak yola kopyala (menüden çalışması için).
APPIMAGE_ABS="$(readlink -f "$APPIMAGE")"
cp "$APPIMAGE_ABS" "$BIN_DIR/$APP.AppImage"
chmod +x "$BIN_DIR/$APP.AppImage"

install -Dm644 "$SCRIPT_DIR/icon.png" "$ICON_DIR/$APP.png"

# desktop dosyası: Exec'i kurulan kopyaya yönlendir.
sed "s|^Exec=.*|Exec=$BIN_DIR/$APP.AppImage|" \
    "$SCRIPT_DIR/$APP.desktop" > "$DESKTOP_DIR/$APP.desktop"

update-desktop-database "$DESKTOP_DIR" 2>/dev/null || true

say "Bitti! Uygulama menüsünde «RustyCache» olarak görünür."
say "Çalıştırma: $BIN_DIR/$APP.AppImage   ·   Kaldırma: $0 --uninstall"
