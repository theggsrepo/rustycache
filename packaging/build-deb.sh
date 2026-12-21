#!/usr/bin/env bash
#
# rustycache — .deb paketi derleyici.
#
# dpkg-deb varsa onu kullanır; yoksa (örn. Arch üzerinde) ar + tar ile
# birebir aynı yapıyı elle üretir. Çıktı: dist/rustycache_<sürüm>_<arch>.deb
#
# Ortam değişkenleri:
#   VERSION  paket sürümü (varsayılan: Cargo.toml'dan okunur)

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
DIST_DIR="$PROJECT_ROOT/dist"

APP_NAME="rustycache"
VERSION="${VERSION:-$(grep -m1 '^version' "$PROJECT_ROOT/Cargo.toml" | cut -d'"' -f2)}"
case "$(uname -m)" in
    x86_64) DEB_ARCH="amd64" ;;
    aarch64) DEB_ARCH="arm64" ;;
    *) DEB_ARCH="$(uname -m)" ;;
esac

say() { printf '%s\n' "$*"; }
err() { printf 'HATA: %s\n' "$*" >&2; }
die() { err "$*"; exit 1; }

command -v cargo >/dev/null 2>&1 || die "cargo gerekli (örn. pacman -S rust)"
command -v ar >/dev/null 2>&1 || die "ar (binutils) gerekli"
[[ -f "$SCRIPT_DIR/$APP_NAME.desktop" ]] || die "Masaüstü dosyası yok: $SCRIPT_DIR/$APP_NAME.desktop"
[[ -f "$SCRIPT_DIR/icon.png" ]] || die "Simge yok: $SCRIPT_DIR/icon.png"

say "==> Release derlemesi yapılıyor..."
(cd "$PROJECT_ROOT" && cargo build --release)

BIN_PATH="$PROJECT_ROOT/target/release/$APP_NAME"
[[ -x "$BIN_PATH" ]] || die "İkili bulunamadı: $BIN_PATH"

STAGE="$(mktemp -d "${TMPDIR:-/tmp}/${APP_NAME}.deb.XXXXXX")"
trap 'rm -rf "$STAGE"' EXIT

# ----------------------------------------------------------------------
# data: dosya ağacı
# ----------------------------------------------------------------------
install -Dm755 "$BIN_PATH" "$STAGE/data/usr/bin/$APP_NAME"
install -Dm644 "$SCRIPT_DIR/$APP_NAME.desktop" \
    "$STAGE/data/usr/share/applications/$APP_NAME.desktop"
install -Dm644 "$SCRIPT_DIR/icon.png" \
    "$STAGE/data/usr/share/icons/hicolor/256x256/apps/$APP_NAME.png"

INSTALLED_SIZE="$(du -sk "$STAGE/data" | cut -f1)"

# ----------------------------------------------------------------------
# control: paket üstverisi
# ----------------------------------------------------------------------
mkdir -p "$STAGE/DEBIAN"
cat > "$STAGE/DEBIAN/control" <<EOF
Package: $APP_NAME
Version: $VERSION
Section: utils
Priority: optional
Architecture: $DEB_ARCH
Installed-Size: $INSTALLED_SIZE
Maintainer: theggsrepo <theggsrepo@users.noreply.github.com>
Description: Blazing-fast, safe cache cleaning - dry-run first, trash by default.
 GUI cache cleaner for ~/.cache, cargo, npm and the pacman package
 cache, with parallel scanning, a confirmation dialog and freedesktop
 trash support.
Homepage: https://github.com/theggsrepo/rustycache
EOF

mkdir -p "$DIST_DIR"
OUTPUT="$DIST_DIR/${APP_NAME}_${VERSION}_${DEB_ARCH}.deb"

# ----------------------------------------------------------------------
# Paketleme: dpkg-deb ya da ar yedeği (ikisi de aynı kök düzenini kullanır)
# ----------------------------------------------------------------------
# dpkg-deb, DEBIAN/ ile dosya ağacının aynı kök altında olmasını ister.
ROOT="$STAGE/root"
mkdir -p "$ROOT"
cp -a "$STAGE/data/." "$ROOT/"
cp -a "$STAGE/DEBIAN" "$ROOT/"

if command -v dpkg-deb >/dev/null 2>&1; then
    say "==> dpkg-deb ile paketleniyor..."
    dpkg-deb --root-owner-group --build "$ROOT" "$OUTPUT"
else
    say "==> dpkg-deb yok; ar + tar ile paketleniyor..."
    printf '2.0\n' > "$STAGE/debian-binary"
    tar -C "$ROOT/DEBIAN" --owner=0 --group=0 -czf "$STAGE/control.tar.gz" .
    tar -C "$ROOT" --owner=0 --group=0 --exclude='./DEBIAN' -czf "$STAGE/data.tar.gz" .
    rm -f "$OUTPUT"
    ar rc "$OUTPUT" "$STAGE/debian-binary" "$STAGE/control.tar.gz" "$STAGE/data.tar.gz"
fi

say "==> Tamam: $OUTPUT"
