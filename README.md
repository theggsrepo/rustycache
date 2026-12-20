<div align="center">

<img src="assets/logo.svg" width="140" alt="RustyCache logo"/>

# RustyCache

**Blazing-fast, safe cache cleaning — dry-run first, trash by default.**

[![Release builds](https://github.com/theggsrepo/rustycache/actions/workflows/release.yml/badge.svg)](https://github.com/theggsrepo/rustycache/actions/workflows/release.yml)
[![release](https://img.shields.io/badge/release-v2.0-89b4fa)](https://github.com/theggsrepo/rustycache/releases)
[![platform](https://img.shields.io/badge/platform-Linux%20%7C%20Windows%20%7C%20macOS-313244)](#downloads)
[![license](https://img.shields.io/badge/license-MIT-a6e3a1)](#license)

A modern dark-themed desktop GUI (built with [egui](https://github.com/emilk/egui)) for scanning and
cleaning caches on Linux, Windows and macOS. It scans in parallel on background threads, so the UI
never freezes — and it is deliberately conservative: **nothing is deleted without an explicit
confirmation, and dry-run is on by default.**

</div>

## Downloads

Grab the latest build for your platform from the
[**Releases**](https://github.com/theggsrepo/rustycache/releases) page:

| Platform | File |
|---|---|
| Linux (Debian/Ubuntu) | `rustycache_<ver>_amd64.deb` |
| Linux (any distro) | `rustycache-<ver>-x86_64.AppImage` or `rustycache-<ver>-linux-x86_64.tar.gz` |
| Windows | `rustycache-windows-x86_64.zip` (contains `rustycache.exe`) |
| macOS (Apple Silicon) | `rustycache-macos-aarch64.dmg` (or `.zip` with `RustyCache.app`) |
| FreeBSD | `rustycache-freebsd-amd64.tar.gz` |

Every tag (`v*`) triggers a fresh build of all packages via
[GitHub Actions](.github/workflows/release.yml) on native runners
(FreeBSD builds in a FreeBSD VM). Every push is also
[checked and tested](.github/workflows/ci.yml) on Linux, Windows and macOS.

## Installation guide

### Linux — .deb (Debian, Ubuntu, Mint, …)

```sh
sudo apt install ./rustycache_*_amd64.deb
rustycache
```

### Linux — AppImage (Arch, CachyOS, Fedora, …)

```sh
chmod +x rustycache-*-x86_64.AppImage
./rustycache-*-x86_64.AppImage
```

### Linux — tar.gz (any distro)

```sh
tar xzf rustycache-*-linux-x86_64.tar.gz
sudo cp rustycache /usr/local/bin/
```

### Windows

1. Unzip `rustycache-windows-x86_64.zip`.
2. Double-click `rustycache.exe`.
3. If SmartScreen warns: **More info → Run anyway** (the binary is unsigned).

### macOS (Apple Silicon)

1. Unzip `rustycache-macos-aarch64.zip`.
2. Move `RustyCache.app` to **Applications**.
3. First launch: right-click the app → **Open** (bypasses Gatekeeper for unsigned apps), or `xattr -cr RustyCache.app` in Terminal.

### FreeBSD

```sh
tar xzf rustycache-freebsd-amd64.tar.gz
sudo cp rustycache /usr/local/bin/
rustycache
```

Needs X11/Wayland with OpenGL; the FreeBSD package cache (`/var/cache/pkg`) is shown read-only.

### Any OS — build from source

```sh
git clone https://github.com/theggsrepo/rustycache.git
cd rustycache
cargo build --release
./target/release/rustycache
```

## How it works

RustyCache never deletes anything on its own — every clean goes through the same guarded pipeline:

```mermaid
flowchart LR
    A[Auto-scan on launch] --> B{Target safe?}
    B -- "symlink / outside root / ~/.config, ~/.claude, ~/.local/share" --> X[Rejected]
    B -- ok --> C[User selects targets]
    C --> D[Dry-run report\nnothing deleted]
    D --> E[Confirmation dialog]
    E -- confirmed --> F[Trash by default\nor permanent delete]
    F --> G[Per-target summary\nerrors counted, never fatal]
```

## Features

- **Auto-scan on launch** — sizes, file counts and per-target status the moment the app opens.
- **Parallel scanning** — one worker per core (capped), progress streamed over a channel; the UI never blocks.
- **Dry-run by default** — see exactly what would be cleaned before anything happens.
- **Trash by default** — files go to the platform trash (Linux freedesktop trash, Windows Recycle Bin, macOS Trash); optional permanent deletion.
- **Safety first**:
  - `~/.claude`, `~/.config`, `~/.local/share` are never listed or cleanable.
  - Symlinked roots are rejected; the walker never follows symlinks (`follow_links(false)`).
  - Every entry is verified to be inside the target root before deletion.
  - A confirmation dialog is always required before cleaning.
- **Pacman cache trimming** (Linux) — one click runs `pkexec paccache -rk2` (keeps the last 2 versions of each package); only offered when both `paccache` and `pkexec` are available.
- **Modern dark UI** — Catppuccin-inspired palette, hover-highlighting cards, proportional size bars and colored status pills.
- **In-app installation guide** — the **Help** button in the top bar shows how to install RustyCache on every OS.

## What it scans

| Group | Linux / FreeBSD | Windows / macOS | Default |
|---|---|---|---|
| Default caches | `~/.cache/thumbnails`, `~/.cache/paru/clone`, `~/.cache/yay` | — | selected |
| Tool caches (all platforms) | `~/.cargo/registry/cache`, `~/.cargo/registry/src`, `~/.npm/_cacache` | same | selected |
| Discovered caches | everything else under `~/.cache` | macOS: `~/Library/Caches/*` (Windows: none) | unselected |
| System (read-only) | Linux: `/var/cache/pacman/pkg` · FreeBSD: `/var/cache/pkg` | — | size shown only |

Permission-denied and missing paths are skipped and counted — a scan never fails.

## Usage

1. RustyCache scans automatically on start; press **Scan** to rescan.
2. Review the target cards (size, file count, status pills) and check what you want to clean.
3. Leave **Dry-run** on for a preview, or turn it off:
   - **Trash** — move to the trash (recoverable).
   - **Permanent** — delete for good (red warning, cannot be undone).
4. Press **Clean Selected** and confirm.
5. (Linux) Use **Trim Pacman Cache (keep 2)** to shrink `/var/cache/pacman/pkg` via `paccache`.

## Building from source

Requirements: Rust (stable), a C compiler for `eframe`/glow.

```sh
git clone https://github.com/theggsrepo/rustycache.git
cd rustycache
cargo build --release
./target/release/rustycache
```

Or install straight from a checkout:

```sh
cargo install --path .
```

### Packaging scripts

| Script | Output |
|---|---|
| `packaging/build-deb.sh` | `dist/rustycache_<ver>_<arch>.deb` |
| `packaging/build-appimage.sh` | `rustycache-<ver>-<arch>.AppImage` |

Both check for the tools they need and explain what is missing.
The AppImage builder downloads [linuxdeploy](https://github.com/linuxdeploy/linuxdeploy) on first
use; the .deb builder falls back to plain `ar` + `tar` when `dpkg-deb` is unavailable (e.g. on Arch).

Windows and macOS packages are built by CI on native runners — see
[release.yml](.github/workflows/release.yml).

## License

MIT
