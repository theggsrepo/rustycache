#!/usr/bin/env bash
#
# rustycache — AppImage derleme/paketleme betiği.
#
# Yapılan işler:
#   1. Gerekli araçları denetler (eksikse net uyarı verip çıkar).
#   2. cargo ile release ikilisini derler.
#   3. AppDir'i (ikili + .desktop + simge) hazırlar.
#   4. linuxdeploy ile AppImage üretir.
#
# Üzerinden yazılabilir ortam değişkenleri:
#   BIN_NAME    ikilinin adı            (varsayılan: rustycache)
#   VERSION     sürüm etiketi           (varsayılan: git etiketi ya da Cargo.toml)
#   OUTPUT      çıktı dosyasının tam yolu
#   ICON        kullanılacak PNG simge  (varsayılan: packaging/icon.png)
#   LINUXDEPLOY linuxdeploy AppImage'inin yolu (yoksa betik indirir)
#
# Not: linuxdeploy, AppImage çıktısı için ilk seferde ek araçlar indirir;
# internet erişimi gerekebilir.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

APP_NAME="rustycache"
BIN_NAME="${BIN_NAME:-$APP_NAME}"
VERSION="${VERSION:-$(git -C "$PROJECT_ROOT" describe --tags --exact-match 2>/dev/null || grep -m1 '^version' "$PROJECT_ROOT/Cargo.toml" | cut -d'"' -f2)}"
ARCH="$(uname -m)"
DESKTOP_FILE="$SCRIPT_DIR/$APP_NAME.desktop"
ICON="${ICON:-$SCRIPT_DIR/icon.png}"

APPDIR="$(mktemp -d "${TMPDIR:-/tmp}/${APP_NAME}.AppDir.XXXXXX")"
# appimagetool requires the AppDir root to be at least 0755 (mktemp makes 0700).
chmod 755 "$APPDIR"
trap 'rm -rf "$APPDIR"' EXIT

say() { printf '%s\n' "$*"; }
err() { printf 'HATA: %s\n' "$*" >&2; }
die() { err "$*"; exit 1; }

# ----------------------------------------------------------------------
# 1) Gerekli araçların denetimi
# ----------------------------------------------------------------------
declare -a MISSING=()
check_cmd() {
    local cmd="$1" hint="$2"
    if ! command -v "$cmd" >/dev/null 2>&1; then
        MISSING+=("$cmd — $hint")
    fi
}

check_cmd cargo    "rust araç zinciri gerekli (örn. pacman -S rust)"
check_cmd patchelf "linuxdeploy için gerekli (örn. pacman -S patchelf)"
check_cmd install  "coreutils paketinden gelmeli"

if ! command -v wget >/dev/null 2>&1 && ! command -v curl >/dev/null 2>&1; then
    MISSING+=("wget veya curl — linuxdeploy'ı indirmek için (örn. pacman -S wget)")
fi

if (( ${#MISSING[@]} > 0 )); then
    err "Gerekli araçlar eksik, devam edilemiyor:"
    printf '  - %s\n' "${MISSING[@]}" >&2
    err "Eksik araçları kurduktan sonra betiği yeniden çalıştırın."
    exit 1
fi

[[ -f "$DESKTOP_FILE" ]] || die "Masaüstü dosyası yok: $DESKTOP_FILE"

# ----------------------------------------------------------------------
# 2) Simge: varsa kullan, yoksa ImageMagick ile üret
# ----------------------------------------------------------------------
if [[ ! -f "$ICON" ]]; then
    if command -v magick >/dev/null 2>&1; then
        MG="magick"
    elif command -v convert >/dev/null 2>&1; then
        MG="convert"
    else
        die "Simge yok ve üretilemedi: $ICON bulunamadı, ImageMagick de kurulu değil.
   Ya 256x256 bir PNG dosyasını $ICON yoluna koyun
   ya da ImageMagick kurun (örn. pacman -S imagemagick)."
    fi
    say "==> $ICON bulunamadı; basit bir simge üretiliyor ($MG)..."
    "$MG" -size 256x256 xc:none \
        -fill '#24303f' -draw 'roundrectangle 18,18 238,238 36,36' \
        -fill '#7fc6ff' -draw 'roundrectangle 66,72 190,92 10,10' \
        -fill '#dfe8f0' -draw 'roundrectangle 80,104 176,212 12,12' \
        -fill '#24303f' -draw 'rectangle 100,124 114,196 rectangle 121,124 135,196 rectangle 142,124 156,196' \
        "$ICON" || die "Simge üretilemedi (ImageMagick hatası)."
fi

# ----------------------------------------------------------------------
# 3) linuxdeploy: env ile verilmişse onu kullan, yoksa indir
# ----------------------------------------------------------------------
if [[ -n "${LINUXDEPLOY:-}" && -x "${LINUXDEPLOY:-}" ]]; then
    :
else
    LINUXDEPLOY="$SCRIPT_DIR/.linuxdeploy-${ARCH}.AppImage"
    if [[ ! -x "$LINUXDEPLOY" ]]; then
        say "==> linuxdeploy indiriliyor (${ARCH})..."
        URL="https://github.com/linuxdeploy/linuxdeploy/releases/download/continuous/linuxdeploy-${ARCH}.AppImage"
        if command -v curl >/dev/null 2>&1; then
            curl -fSL --retry 3 -o "$LINUXDEPLOY" "$URL" || die "linuxdeploy indirilemedi: $URL"
        else
            wget -q --tries=3 -O "$LINUXDEPLOY" "$URL" || die "linuxdeploy indirilemedi: $URL"
        fi
        chmod +x "$LINUXDEPLOY"
    fi
fi

# ----------------------------------------------------------------------
# 4) Derleme
# ----------------------------------------------------------------------
say "==> Release derlemesi yapılıyor (cargo build --release)..."
(cd "$PROJECT_ROOT" && cargo build --release)

BIN_PATH="$PROJECT_ROOT/target/release/$BIN_NAME"
if [[ ! -x "$BIN_PATH" ]]; then
    err "Beklenen ikili bulunamadı: $BIN_PATH"
    say "target/release altındaki çalıştırılabilir dosyalar:"
    find "$PROJECT_ROOT/target/release" -maxdepth 1 -type f -executable \
        -printf '    %f\n' 2>/dev/null || true
    die "Doğru ikili adını şöyle belirtin: BIN_NAME=<ad> $0"
fi

# İsteğe bağlı: sembol tablolarını at (araç varsa).
if command -v strip >/dev/null 2>&1; then
    strip --strip-unneeded "$BIN_PATH" 2>/dev/null || true
fi

# ----------------------------------------------------------------------
# 5) AppDir + linuxdeploy
# ----------------------------------------------------------------------
say "==> AppDir hazırlanıyor..."
install -Dm755 "$BIN_PATH" "$APPDIR/usr/bin/$BIN_NAME"
install -Dm644 "$DESKTOP_FILE" "$APPDIR/usr/share/applications/$APP_NAME.desktop"
install -Dm644 "$ICON" "$APPDIR/usr/share/icons/hicolor/256x256/apps/$APP_NAME.png"

# FUSE gerekmeksizin çalışsın diye linuxdeploy'ı çıkartma kipinde koştur.
export ARCH
export VERSION
export LINUXDEPLOY_OUTPUT_VERSION="$VERSION"
export APPIMAGE_EXTRACT_AND_RUN=1

say "==> linuxdeploy ile AppImage oluşturuluyor..."
(
    cd "$PROJECT_ROOT"
    "$LINUXDEPLOY" \
        --appdir "$APPDIR" \
        --desktop-file "$APPDIR/usr/share/applications/$APP_NAME.desktop" \
        --icon-file "$APPDIR/usr/share/icons/hicolor/256x256/apps/$APP_NAME.png" \
        --output appimage
) || die "linuxdeploy başarısız oldu (internet erişimi gerekebilir)."

# linuxdeploy çıktı adını kendi belirler: en yeni *.AppImage'ı al.
APPIMAGE_OUT="$(cd "$PROJECT_ROOT" && ls -t -- *.AppImage 2>/dev/null | head -n 1 || true)"
[[ -n "$APPIMAGE_OUT" ]] || die "linuxdeploy bir AppImage üretmedi (internet erişimi gerekebilir)."

OUTPUT="${OUTPUT:-$PROJECT_ROOT/${APP_NAME}-${VERSION}-${ARCH}.AppImage}"
mv "$PROJECT_ROOT/$APPIMAGE_OUT" "$OUTPUT"

say "==> Tamam: $OUTPUT"
