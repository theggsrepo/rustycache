<div align="center">

<img src="assets/logo.svg" width="160" alt="RustyCache logo"/>

# RustyCache ⚡

**Blazing-fast, safe cache cleaning — dry-run first, trash by default.**

</div>

RustyCache is a modern dark-themed desktop GUI (built with [egui](https://github.com/emilk/egui))
for scanning and cleaning user and package caches on Arch-based systems
(CachyOS, Arch Linux, ...). It scans in parallel on background threads, so the
UI never freezes, and it is deliberately conservative: nothing is deleted
without an explicit confirmation, and dry-run is on by default.

![RustyCache](https://img.shields.io/badge/version-1.0-89b4fa) ![platform](https://img.shields.io/badge/platform-Linux-313244) ![license](https://img.shields.io/badge/license-MIT-a6e3a1)

## Features

- **Auto-scan on launch** — sizes, file counts and per-target status the moment the app opens.
- **Parallel scanning** — one worker per core (capped), progress streamed over a channel; the UI never blocks.
- **Dry-run by default** — see exactly what would be cleaned before anything happens.
- **Trash by default** — files go to the freedesktop trash (`trash` crate); optional permanent deletion.
- **Safety first**:
  - `~/.claude`, `~/.config`, `~/.local/share` are never listed or cleanable.
  - Symlinked roots are rejected; the walker never follows symlinks (`follow_links(false)`).
  - Every entry is verified to be inside the target root before deletion.
  - A confirmation dialog is always required before cleaning.
- **Pacman cache trimming** — one click runs `pkexec paccache -rk2` (keeps the last 2 versions of each package); only offered when both `paccache` and `pkexec` are available.
- **Modern dark UI** — Catppuccin-inspired palette, hover-highlighting cards, proportional size bars and colored status pills.

## What it scans

| Group | Targets | Default |
|---|---|---|
| Default caches | `~/.cache/thumbnails`, `~/.cache/paru/clone`, `~/.cache/yay`, `~/.cargo/registry/cache`, `~/.cargo/registry/src`, `~/.npm/_cacache` | selected |
| Other `~/.cache` folders | everything else under `~/.cache` | unselected |
| System (read-only) | `/var/cache/pacman/pkg` | size shown only |

Permission-denied and missing paths are skipped and counted — a scan never fails.

## Building

Requirements: Rust (2021 edition), a C compiler for `eframe`/glow.

```sh
git clone https://github.com/wectorlion-lang/rustycache.git
cd rustycache
cargo build --release
./target/release/rustycache
```

Or install straight from a checkout:

```sh
cargo install --path .
```

### AppImage

An AppImage packaging script is included:

```sh
./packaging/build-appimage.sh
```

It checks for the required tools (`cargo`, `patchelf`, `wget`/`curl`), builds a
release binary, generates an icon if needed and produces
`rustycache-<version>-<arch>.AppImage`.

## Usage

1. RustyCache scans automatically on start; press **Scan** to rescan.
2. Review the target cards (size, file count, status pills) and check what you want to clean.
3. Leave **Dry-run** on for a preview, or turn it off:
   - **Trash** — move to the trash (recoverable).
   - **Permanent** — delete for good (red warning, cannot be undone).
4. Press **Clean Selected** and confirm.
5. Use **Trim Pacman Cache (keep 2)** to shrink `/var/cache/pacman/pkg` via `paccache`.

## License

MIT
