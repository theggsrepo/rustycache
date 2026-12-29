#!/usr/bin/env bash
#
# RustyCache — quick installer.
#
# Fetches the latest release from GitHub, verifies its SHA-256 checksum and
# installs it the native way for the system:
#   - Debian-like (apt):  .deb package
#   - other Linux x86_64: release tarball -> /usr/local/bin/rustycache
#   - FreeBSD amd64:      release tarball -> /usr/local/bin/rustycache
#   - anything else:      builds from the tagged source with cargo
#
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/theggsrepo/rustycache/main/install.sh | bash
#   curl -fsSL ... | bash -s -- --appimage     # AppImage + menu entry in ~/.local/bin
#   curl -fsSL ... | bash -s -- --uninstall
#   ./install.sh [--appimage | --binary | --source] [--uninstall] [--help]

set -euo pipefail

REPO="theggsrepo/rustycache"
REPO_URL="https://github.com/${REPO}"
RAW_URL="https://raw.githubusercontent.com/${REPO}/main"
APP="rustycache"
ACTION="install"
MODE="auto" # auto | appimage | binary | source

say() { printf '\033[1;34m==>\033[0m %s\n' "$*"; }
err() { printf '\033[1;31mError:\033[0m %s\n' "$*" >&2; }
die() { err "$*"; exit 1; }
have() { command -v "$1" >/dev/null 2>&1; }

usage() {
    cat <<EOF
RustyCache installer — installs the latest release (checksum-verified).

Usage:
  install.sh [options]

Options:
  --appimage   Install the AppImage to ~/.local/bin with a desktop entry
  --binary     Install the Linux/FreeBSD release binary to /usr/local/bin
  --source     Build from source with cargo
  --uninstall  Remove RustyCache (package, binary, AppImage, menu entry)
  -h, --help   Show this help

Without options the installer picks the native package for your system
(.deb on Debian-like distros, the release tarball elsewhere).
EOF
}

for arg in "$@"; do
    case "$arg" in
        --appimage) MODE="appimage" ;;
        --binary | --tarball) MODE="binary" ;;
        --source) MODE="source" ;;
        --uninstall) ACTION="uninstall" ;;
        -h | --help)
            usage
            exit 0
            ;;
        *)
            err "Unknown option: $arg"
            usage >&2
            exit 2
            ;;
    esac
done

# ----------------------------------------------------------------------
# Helpers
# ----------------------------------------------------------------------

latest_tag() {
    local tag=""
    # The /releases/latest redirect carries the tag and is not rate limited
    # like the GitHub API, so try it first.
    if have curl; then
        tag="$(curl -fsSLI -o /dev/null -w '%{url_effective}' "${REPO_URL}/releases/latest" 2>/dev/null |
            sed -n 's|.*/tag/||p' || true)"
        if [[ -z "$tag" ]]; then
            tag="$(curl -fsSL "https://api.github.com/repos/${REPO}/releases/latest" 2>/dev/null |
                grep -m1 '"tag_name"' | cut -d'"' -f4 || true)"
        fi
    elif have wget; then
        tag="$(wget -qO- "https://api.github.com/repos/${REPO}/releases/latest" 2>/dev/null |
            grep -m1 '"tag_name"' | cut -d'"' -f4 || true)"
    fi
    [[ -n "$tag" ]] || return 1
    printf '%s\n' "$tag"
}

fetch_text() { # url
    local url="$1"
    if have curl && curl -fsSL --max-time 30 "$url"; then return 0; fi
    if have wget && wget -qO- --timeout=30 "$url"; then return 0; fi
    if have fetch && fetch -q -T 30 -o - "$url"; then return 0; fi
    return 1
}

download() { # url dest
    local url="$1" dest="$2"
    say "Downloading $(basename "$dest")..."
    if have curl && curl -fSL --retry 3 --retry-delay 2 -o "$dest" "$url"; then return 0; fi
    if have wget && wget -qO "$dest" --tries=3 "$url"; then return 0; fi
    if have fetch && fetch -q -T 300 -o "$dest" "$url"; then return 0; fi
    return 1
}

sha256_of() { # file
    if have sha256sum; then
        sha256sum "$1" | awk '{print $1}'
    elif have shasum; then
        shasum -a 256 "$1" | awk '{print $1}'
    elif have openssl; then
        openssl dgst -sha256 "$1" | awk '{print $NF}'
    else
        die "No SHA-256 tool found (need sha256sum, shasum or openssl)."
    fi
}

verify_download() { # file asset_name
    local file="$1" name="$2" sums expected actual
    sums="$(fetch_text "${REPO_URL}/releases/download/${TAG}/SHA256SUMS")" ||
        die "Could not download SHA256SUMS for ${TAG}."
    expected="$(printf '%s\n' "$sums" | awk -v n="$name" '($2 == n || $2 == ("*" n)) {print $1; exit}')"
    [[ -n "$expected" ]] || die "No SHA256SUMS entry for ${name}."
    actual="$(sha256_of "$file")"
    if [[ "${actual,,}" != "${expected,,}" ]]; then
        die "Checksum mismatch for ${name} (expected ${expected}, got ${actual})."
    fi
    say "Checksum OK."
}

# Replace a root-owned binary atomically (avoids ETXTBSY on a running app).
install_binary_atomically() { # src dest
    local src="$1" dest="$2" staged
    staged="$(dirname "$dest")/.${APP}.new"
    sudo mkdir -p "$(dirname "$dest")"
    sudo install -m755 "$src" "$staged"
    sudo mv -f "$staged" "$dest"
}

# Base share dir for desktop entries/icons (system-wide or per-user).
shortcut_base() { # scope (system|user)
    if [[ "$1" == "system" ]]; then
        case "$OS" in
            FreeBSD) printf '%s\n' "/usr/local/share" ;;
            *) printf '%s\n' "/usr/share" ;;
        esac
    else
        printf '%s\n' "${HOME}/.local/share"
    fi
}

# Creates a desktop-entry shortcut + icon for the RustyCache application menu.
# `icon_source` is an optional local PNG (e.g. bundled in the release tarball);
# when omitted the icon is fetched from the repository.
install_shortcut() { # exec_path scope (system|user) [icon_source]
    local exec_path="$1" scope="$2" icon_source="${3:-}" base apps_dir icon_dir desktop icon
    base="$(shortcut_base "$scope")"
    apps_dir="${base}/applications"
    icon_dir="${base}/icons/hicolor/256x256/apps"
    desktop="${TMP}/${APP}.desktop"
    icon="${TMP}/${APP}.png"
    cat > "$desktop" <<EOF
[Desktop Entry]
Type=Application
Version=1.0
Name=RustyCache
GenericName=Cache Cleaner
Comment=Scan and clean user and package caches with dry-run and trash support
Exec=${exec_path}
Icon=${APP}
Terminal=false
Categories=System;Utility;FileTools;
StartupNotify=true
StartupWMClass=rustycache
EOF
    if [[ -n "$icon_source" && -s "$icon_source" ]]; then
        cp "$icon_source" "$icon"
    else
        fetch_text "${RAW_URL}/packaging/icon.png" > "$icon" 2>/dev/null || true
    fi
    if [[ "$scope" == "system" ]]; then
        sudo mkdir -p "$apps_dir" "$icon_dir"
        sudo install -m644 "$desktop" "${apps_dir}/${APP}.desktop"
        if [[ -s "$icon" ]]; then
            sudo install -m644 "$icon" "${icon_dir}/${APP}.png"
        fi
        if have update-desktop-database; then
            sudo update-desktop-database "$apps_dir" >/dev/null 2>&1 || true
        fi
    else
        mkdir -p "$apps_dir" "$icon_dir"
        cp "$desktop" "${apps_dir}/${APP}.desktop"
        if [[ -s "$icon" ]]; then
            cp "$icon" "${icon_dir}/${APP}.png"
        fi
        if have update-desktop-database; then
            update-desktop-database "$apps_dir" >/dev/null 2>&1 || true
        fi
    fi
}

# ----------------------------------------------------------------------
# Install methods
# ----------------------------------------------------------------------

install_deb() {
    local name="rustycache_${VER}_amd64.deb"
    download "${REPO_URL}/releases/download/${TAG}/${name}" "${TMP}/${name}" || die "Download failed."
    verify_download "${TMP}/${name}" "$name"
    say "Installing .deb package..."
    sudo apt-get install -y "${TMP}/${name}"
    say "Installed. Run: ${APP}"
}

install_binary() {
    local name="rustycache-${VER}-linux-x86_64.tar.gz" bin
    download "${REPO_URL}/releases/download/${TAG}/${name}" "${TMP}/${name}" || die "Download failed."
    verify_download "${TMP}/${name}" "$name"
    tar -xzf "${TMP}/${name}" -C "$TMP"
    bin="${TMP}/stage/${APP}"
    if [[ ! -f "$bin" ]]; then
        bin="$(find "$TMP" -type f -name "$APP" | head -n 1)"
    fi
    [[ -n "$bin" && -f "$bin" ]] || die "The release archive does not contain ${APP}."
    local icon_src="${TMP}/stage/${APP}.png"
    [[ -s "$icon_src" ]] || icon_src="$(find "$TMP" -maxdepth 2 -type f -name "${APP}.png" | head -n 1 || true)"
    say "Installing binary to /usr/local/bin/${APP}..."
    install_binary_atomically "$bin" "/usr/local/bin/${APP}"
    install_shortcut "/usr/local/bin/${APP}" system "$icon_src"
    say "Installed. Run: ${APP} (application menu entry created)"
}

install_freebsd() {
    local name="rustycache-freebsd-amd64.tar.gz"
    download "${REPO_URL}/releases/download/${TAG}/${name}" "${TMP}/${name}" || die "Download failed."
    verify_download "${TMP}/${name}" "$name"
    tar -xzf "${TMP}/${name}" -C "$TMP"
    [[ -f "${TMP}/${APP}" ]] || die "The release archive does not contain ${APP}."
    local icon_src="${TMP}/${APP}.png"
    say "Installing binary to /usr/local/bin/${APP}..."
    install_binary_atomically "${TMP}/${APP}" "/usr/local/bin/${APP}"
    install_shortcut "/usr/local/bin/${APP}" system "$icon_src"
    say "Installed. Run: ${APP} (application menu entry created)"
}

install_appimage() {
    local name="rustycache-v${VER}-x86_64.AppImage"
    local bin_dir="${HOME}/.local/bin"
    local target="${bin_dir}/${APP}.AppImage"
    download "${REPO_URL}/releases/download/${TAG}/${name}" "${TMP}/${name}" || die "Download failed."
    verify_download "${TMP}/${name}" "$name"
    mkdir -p "$bin_dir"
    install -m755 "${TMP}/${name}" "${target}.new"
    mv -f "${target}.new" "$target"
    install_shortcut "$target" user
    say "Installed AppImage to ${target} (menu entry: RustyCache)."
    say "Run: ${target}"
}

install_source() {
    have cargo || die "Rust (cargo) is required to build from source."
    have git || die "git is required to build from source."
    say "Building ${TAG} from source..."
    git clone --quiet --depth 1 --branch "$TAG" "$REPO_URL" "${TMP}/src"
    (cd "${TMP}/src" && cargo build --release)
    install_binary_atomically "${TMP}/src/target/release/${APP}" "/usr/local/bin/${APP}"
    install_shortcut "/usr/local/bin/${APP}" system
    say "Installed. Run: ${APP} (application menu entry created)"
}

uninstall() {
    say "Removing RustyCache (all installed versions)..."
    local p f dir

    # Stop running instances first — an old window keeps running from memory
    # and looks like the old version is still installed.
    if have pkill; then
        pkill -x "$APP" 2>/dev/null || true
        pkill -f "/${APP}\.AppImage" 2>/dev/null || true
    fi

    # 1) Package-manager installs
    if have pacman && pacman -Qi "$APP" >/dev/null 2>&1; then
        sudo pacman -Rns --noconfirm "$APP" || true
    fi
    if have dpkg && dpkg -s "$APP" >/dev/null 2>&1; then
        sudo apt-get remove -y "$APP" || sudo dpkg -r "$APP" || true
    fi
    if have rpm && rpm -q "$APP" >/dev/null 2>&1; then
        sudo rpm -e "$APP" || true
    fi
    if have cargo; then
        cargo uninstall "$APP" >/dev/null 2>&1 || true
    fi

    # 2) Known system locations (v0.1.0 curl installer, tarball, .deb, source)
    local sys_paths=(
        "/usr/local/bin/${APP}"
        "/usr/local/bin/.${APP}.new"
        "/usr/bin/${APP}"
        "/bin/${APP}"
        "/opt/${APP}"
        "/usr/local/lib/${APP}"
        "/usr/lib/${APP}"
        "/usr/local/etc/${APP}"
        "/usr/share/applications/${APP}.desktop"
        "/usr/local/share/applications/${APP}.desktop"
        "/usr/share/icons/hicolor/256x256/apps/${APP}.png"
        "/usr/local/share/icons/hicolor/256x256/apps/${APP}.png"
    )
    for p in "${sys_paths[@]}"; do
        if [[ -e "$p" || -L "$p" ]]; then
            sudo rm -rf -- "$p" && say "Removed $p"
        fi
    done

    # 3) Leftover binaries / AppImages from any version in PATH and common
    #    install dirs (e.g. rustycache-v0.1.0-x86_64.AppImage in ~/Downloads,
    #    an old copy in ~/.local/bin or ~/.cargo/bin).
    local scan_dirs=()
    local old_ifs="$IFS"
    IFS=':'
    for dir in ${PATH:-}; do scan_dirs+=("$dir"); done
    IFS="$old_ifs"
    scan_dirs+=(
        "/usr/local/bin" "/usr/bin" "/bin"
        "${HOME}/.local/bin" "${HOME}/bin" "${HOME}/.cargo/bin"
        "${HOME}/Applications" "${HOME}/Downloads" "${HOME}/Desktop"
    )
    local -A seen=()
    for dir in "${scan_dirs[@]}"; do
        [[ -n "$dir" && -d "$dir" ]] || continue
        [[ -n "${seen[$dir]:-}" ]] && continue
        seen[$dir]=1
        while IFS= read -r -d '' f; do
            [[ -e "$f" || -L "$f" ]] || continue
            if [[ -w "$(dirname "$f")" ]]; then
                rm -rf -- "$f" && say "Removed $f"
            else
                sudo rm -rf -- "$f" && say "Removed $f"
            fi
        done < <(find "$dir" -maxdepth 1 \( -iname "${APP}" -o -iname "${APP}.*" -o -iname "${APP}-*" -o -iname "${APP}_*" -o -iname "RustyCache*" \) -print0 2>/dev/null)
    done

    # 4) User shortcuts / icons and any desktop entry that launches RustyCache
    rm -f "${HOME}/.local/share/applications/${APP}.desktop" \
        "${HOME}/.local/share/icons/hicolor/256x256/apps/${APP}.png" \
        "${HOME}/.local/bin/.${APP}.AppImage.new"
    if [[ -d "${HOME}/.local/share/applications" ]]; then
        while IFS= read -r -d '' f; do
            rm -f -- "$f" && say "Removed $f"
        done < <(find "${HOME}/.local/share/applications" -maxdepth 1 -name '*.desktop' -print0 2>/dev/null |
            while IFS= read -r -d '' d; do
                if grep -qi "$APP" "$d" 2>/dev/null; then printf '%s\0' "$d"; fi
            done)
    fi

    # 5) User config from any version (old settings.txt / config.toml)
    if [[ -d "${HOME}/.config/${APP}" ]]; then
        rm -rf -- "${HOME}/.config/${APP}" && say "Removed ${HOME}/.config/${APP}"
    fi

    hash -r 2>/dev/null || true
    if have update-desktop-database; then
        update-desktop-database "${HOME}/.local/share/applications" >/dev/null 2>&1 || true
    fi
    local leftover
    leftover="$(command -v "$APP" 2>/dev/null || true)"
    if [[ -n "$leftover" ]]; then
        say "Note: '$APP' still resolves to $leftover — run 'hash -r' or open a new terminal."
    fi
    say "All RustyCache versions removed."
}

# ----------------------------------------------------------------------
# Main
# ----------------------------------------------------------------------

if [[ "$ACTION" == "uninstall" ]]; then
    uninstall
    exit 0
fi

OS="$(uname -s)"
ARCH="$(uname -m)"
TAG="$(latest_tag)" || die "Could not determine the latest release (offline?)."
VER="${TAG#v}"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

say "RustyCache ${VER} installer (${OS} ${ARCH})"

if [[ "$MODE" == "source" ]]; then
    install_source
    exit 0
fi

case "$OS" in
    Linux)
        if [[ "$ARCH" != "x86_64" ]]; then
            say "No prebuilt Linux binary for ${ARCH}; building from source."
            install_source
        elif [[ "$MODE" == "appimage" ]]; then
            install_appimage
        elif [[ "$MODE" == "binary" ]]; then
            install_binary
        elif have apt-get && have dpkg; then
            install_deb
        else
            install_binary
        fi
        ;;
    FreeBSD)
        if [[ "$ARCH" != "amd64" && "$ARCH" != "x86_64" ]]; then
            say "No prebuilt FreeBSD binary for ${ARCH}; building from source."
            install_source
        else
            install_freebsd
        fi
        ;;
    *)
        say "No prebuilt package for ${OS}; building from source."
        install_source
        ;;
esac
