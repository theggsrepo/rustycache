#!/usr/bin/env bash
#
# RustyCache — universal TUI installer.
#
# Detects your OS and package manager, then installs RustyCache the native
# way when possible (AUR on Arch-like systems, .deb on Debian-like systems)
# and falls back to a release tarball or building from source.
#
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/theggsrepo/rustycache/main/install.sh | bash
#   ./install.sh [--uninstall]

set -euo pipefail

REPO="theggsrepo/rustycache"
REPO_URL="https://github.com/${REPO}"
APP="rustycache"
UNINSTALL=0
[[ "${1:-}" == "--uninstall" ]] && UNINSTALL=1

say() { printf '\033[1;34m==>\033[0m %s\n' "$*"; }
err() { printf '\033[1;31mHATA:\033[0m %s\n' "$*" >&2; }
die() { err "$*"; exit 1; }

banner() {
    printf '\033[1;35m'
    cat <<'EOF'
    ____                   __  __
   / __ \____  ___  ____  / /_/ /_  ___  _____
  / /_/ / __ \/ _ \/ __ \/ __/ __ \/ _ \/ ___/
 / _, _/ /_/ /  __/ / / / /_/ /_/ /  __/ /
/_/ |_|\____/\___/_/ /_/\__/_.___/\___/_/
EOF
    printf '\033[0m\n'
}

latest_tag() {
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL "https://api.github.com/repos/${REPO}/releases/latest" \
            | grep -m1 '"tag_name"' | cut -d'"' -f4
    else
        wget -qO- "https://api.github.com/repos/${REPO}/releases/latest" \
            | grep -m1 '"tag_name"' | cut -d'"' -f4
    fi
}

download() { # url out
    if command -v curl >/dev/null 2>&1; then
        curl -fSL --retry 3 -o "$2" "$1"
    else
        wget -q --tries=3 -O "$2" "$1"
    fi
}

have() { command -v "$1" >/dev/null 2>&1; }

# ----------------------------------------------------------------------
# Platform detection
# ----------------------------------------------------------------------
detect_pm() {
    if have pacman; then echo "pacman"
    elif have apt; then echo "apt"
    elif have dnf; then echo "dnf"
    elif have zypper; then echo "zypper"
    elif have pkg && [[ "$(uname)" == "FreeBSD" ]]; then echo "freebsd"
    else echo "none"
    fi
}

ask() { # question -> 0=yes
    if have whiptail; then
        whiptail --title "RustyCache installer" --yesno "$1" 10 60
    else
        printf '%s [Y/n] ' "$1"
        read -r answer
        [[ -z "${answer}" || "${answer,,}" == "y" || "${answer,,}" == "yes" ]]
    fi
}

# ----------------------------------------------------------------------
# Uninstall
# ----------------------------------------------------------------------
uninstall() {
    say "RustyCache kaldırılıyor..."
    if have pacman && pacman -Qi "$APP" >/dev/null 2>&1; then
        sudo pacman -Rns "$APP"
    elif have dpkg && dpkg -s "$APP" >/dev/null 2>&1; then
        sudo apt remove "$APP"
    else
        sudo rm -f "/usr/local/bin/$APP"
        sudo rm -f "/usr/share/applications/$APP.desktop"
        sudo rm -f "/usr/share/icons/hicolor/256x256/apps/$APP.png"
    fi
    say "Kaldırıldı."
}

# ----------------------------------------------------------------------
# Install methods
# ----------------------------------------------------------------------
install_aur() {
    say "AUR üzerinden kuruluyor..."
    if have paru; then
        paru -S --needed "$APP"
    elif have yay; then
        yay -S --needed "$APP"
    elif have makepkg; then
        say "AUR yardımcısı yok; PKGBUILD ile derleniyor..."
        TMP="$(mktemp -d)"
        trap 'rm -rf "$TMP"' RETURN
        download "https://aur.archlinux.org/cgit/aur.git/plain/PKGBUILD?h=$APP" "$TMP/PKGBUILD" \
            || die "AUR'dan PKGBUILD alınamadı ($APP paketi yayında mı?)."
        (cd "$TMP" && makepkg -si --noconfirm)
    else
        die "Arch üzerinde ne paru/yay ne makepkg bulundu."
    fi
}

install_deb() {
    say "En son .deb paketi indiriliyor..."
    TAG="$(latest_tag)" || die "GitHub sürümleri okunamadı (internet?)."
    TMP="$(mktemp -d)"
    trap 'rm -rf "$TMP"' RETURN
    download "${REPO_URL}/releases/latest/download/rustycache_${TAG#v}_amd64.deb" "$TMP/rustycache.deb" \
        || die ".deb indirilemedi."
    sudo apt install -y "$TMP/rustycache.deb"
}

install_tarball() {
    say "Serbest ikili (tar.gz) kuruluyor..."
    TAG="$(latest_tag)" || die "GitHub sürümleri okunamadı (internet?)."
    TMP="$(mktemp -d)"
    trap 'rm -rf "$TMP"' RETURN
    download "${REPO_URL}/releases/latest/download/rustycache-${TAG}-linux-x86_64.tar.gz" "$TMP/rc.tar.gz" \
        || die "tar.gz indirilemedi."
    tar -xzf "$TMP/rc.tar.gz" -C "$TMP"
    # Arşiv düzeni değişebilir (stage/ önekli ya da kökte): ikiliyi bul.
    BIN="$(find "$TMP" -type f -name "$APP" | head -n 1)"
    [[ -n "$BIN" ]] || die "Arşivde $APP ikilisi bulunamadı."
    sudo install -Dm755 "$BIN" "/usr/local/bin/$APP"
    say "Kuruldu: /usr/local/bin/$APP"
}

install_freebsd() {
    say "FreeBSD ikilisi kuruluyor..."
    TAG="$(latest_tag)" || die "GitHub sürümleri okunamadı (internet?)."
    TMP="$(mktemp -d)"
    trap 'rm -rf "$TMP"' RETURN
    download "${REPO_URL}/releases/latest/download/rustycache-freebsd-amd64.tar.gz" "$TMP/rc.tgz" \
        || die "FreeBSD paketi indirilemedi."
    tar -xzf "$TMP/rc.tgz" -C "$TMP"
    sudo install -m 755 "$TMP/rustycache" /usr/local/bin/
    say "Kuruldu: /usr/local/bin/$APP"
}

install_source() {
    say "Kaynaktan derleniyor (cargo)..."
    have cargo || die "cargo gerekli (örn. pacman -S rust)."
    TMP="$(mktemp -d)"
    trap 'rm -rf "$TMP"' RETURN
    git clone --depth 1 "$REPO_URL" "$TMP/rustycache"
    (cd "$TMP/rustycache" && cargo build --release)
    sudo install -Dm755 "$TMP/rustycache/target/release/rustycache" "/usr/local/bin/$APP"
    say "Kuruldu: /usr/local/bin/$APP"
}

# ----------------------------------------------------------------------
# Main
# ----------------------------------------------------------------------
banner

if (( UNINSTALL )); then
    uninstall
    exit 0
fi

PM="$(detect_pm)"
say "Algılanan sistem: $(uname -s) ($(uname -m)), paket yöneticisi: ${PM}"

case "$PM" in
    pacman)
        # AUR paketi henüz yayında olmayabilir; olmayan durumda otomatik
        # olarak serbest ikiliye (tar.gz) düşülür.
        if ask "AUR'dan kurulum denensin mi? (paket yayında değilse tar.gz'e düşülür)"; then
            if ! install_aur; then
                say "AUR kurulumu başarısız; serbest ikiliye geçiliyor..."
                install_tarball
            fi
        else
            install_tarball
        fi
        ;;
    apt)     install_deb ;;
    dnf|zypper) install_tarball ;;
    freebsd) install_freebsd ;;
    *)       install_source ;;
esac

say "Bitti! Başlatmak için: $APP"
