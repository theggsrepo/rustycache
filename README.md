<div align="center">

<img src="assets/logo.svg" width="140" alt="RustyCache logo"/>

# RustyCache

**Blazing-fast, safe cache cleaning — dry-run first, trash by default.**

[![CI](https://github.com/theggsrepo/rustycache/actions/workflows/ci.yml/badge.svg)](https://github.com/theggsrepo/rustycache/actions/workflows/ci.yml)
[![Release builds](https://github.com/theggsrepo/rustycache/actions/workflows/release.yml/badge.svg)](https://github.com/theggsrepo/rustycache/actions/workflows/release.yml)
[![release](https://img.shields.io/badge/release-v1.0.2-89b4fa)](https://github.com/theggsrepo/rustycache/releases)
[![status](https://img.shields.io/badge/status-stable-a6e3a1)](https://github.com/theggsrepo/rustycache/releases)
[![platform](https://img.shields.io/badge/platform-Linux%20%7C%20Windows%20%7C%20FreeBSD%20%7C%20Android%20%7C%20macOS%20(beta)-313244)](#downloads)
[![license](https://img.shields.io/badge/license-MIT-a6e3a1)](#license)

> **RustyCache v1.0.2.** Windows and Android builds are compiled by CI; dry-run is on by default — use it first and report any issues.

A modern dark-themed GUI (built with [egui](https://github.com/emilk/egui)) for scanning and
cleaning caches on Linux, Windows, FreeBSD and Android, with a **macOS beta** build. It scans in parallel on background threads,
so the UI never freezes — and it is deliberately conservative: **nothing is deleted without an
explicit confirmation, and dry-run is on by default.**

</div>

## Screenshots

![RustyCache main window — dark theme](assets/screenshot.png)

![RustyCache — light theme](assets/screenshot-light.png)

![RustyCache demo](assets/demo.gif)

## Quick install (TUI installer)

One command — detects your distro, installs the native package when there is one
(`.deb` on Debian-like systems) and falls back to a release tarball or building
from source:

```sh
curl -fsSL https://raw.githubusercontent.com/theggsrepo/rustycache/main/install.sh | bash
```

Uninstall: append `-- --uninstall` when piping, or run `./install.sh --uninstall`.

### Linux

| Distro | Command |
|---|---|
| Debian / Ubuntu / Mint | `sudo apt install ./rustycache_1.0.2_amd64.deb` |
| Any Linux (AppImage) | `chmod +x rustycache-v1.0.2-x86_64.AppImage && ./rustycache-v1.0.2-x86_64.AppImage` |
| Any Linux (tarball) | `tar xzf rustycache-1.0.2-linux-x86_64.tar.gz && sudo cp stage/rustycache /usr/local/bin/` |
| Arch / CachyOS | An AUR `PKGBUILD` is included at [`packaging/aur/PKGBUILD`](packaging/aur/PKGBUILD) (not yet published to the AUR — build locally with `makepkg -si`, or use the tarball) |

**Installable AppImage** — register it in your application menu:

```sh
./packaging/install-appimage.sh rustycache-v1.0.2-x86_64.AppImage   # menu entry + ~/.local/bin
./packaging/install-appimage.sh --uninstall                         # remove again
```

### Windows

- **Installer:** run `rustycache-setup-v1.0.2.exe` — installs to Program Files, adds Start-menu
  and desktop shortcuts, registers an uninstaller in Add/Remove Programs.
- **Portable:** unzip `rustycache-v1.0.2-windows-x86_64.zip` and run `rustycache.exe`.
- The binaries are unsigned: if SmartScreen warns, choose **More info → Run anyway**.

### FreeBSD

```sh
tar xzf rustycache-freebsd-amd64.tar.gz
sudo cp rustycache /usr/local/bin/
rustycache
```

### Android

RustyCache for Android is a NativeActivity app (ARM64, Android 7.0+), signed with the Android debug
key for sideloading:

```sh
adb install rustycache-1.0.2-android-arm64.apk
# or copy the .apk to the phone and open it (allow "Install unknown apps")
```

- **Works out of the box** on the app's own cache folders (`/data/user/0/com.theggsrepo.rustycache/cache`
  and its external cache under `/sdcard/Android/data/...`), plus gallery thumbnails when readable.
- **Other apps' caches — Connect to Shizuku (recommended):** Android 11+ hides
  `/sdcard/Android/data` from normal apps. RustyCache shows a **Connect to Shizuku** bar at the top
  of the list:
  1. Install [Shizuku](https://shizuku.rikka.app/) and start it (wireless debugging or root).
  2. Tap **Open Shizuku**, then return — the bar updates by itself.
  3. Tap **Authorize** and allow RustyCache in the Shizuku dialog.
  4. RustyCache binds Shizuku's helper service (running as the shell user) and runs
     `appops set com.theggsrepo.rustycache MANAGE_EXTERNAL_STORAGE allow` for itself; the list
     refreshes automatically and other apps' `cache` folders appear under *Other App Caches*.
- **Alternative — All files access setting:** an **Allow access** banner opens the system's
  *All files access* screen (or `adb shell appops set com.theggsrepo.rustycache MANAGE_EXTERNAL_STORAGE allow`).
  Either path unblocks the same folders; once granted the list refreshes and rescans on its own.
- Android has no trash can, so on Android deletion is always permanent (dry-run still defaults to on).
- **Mobile-first UI:** a phone app bar with ☰ menu, logo and Scan; the sidebar lives in a slide-in
  navigation drawer (tap outside or ✕ to close); filter chips, stacked controls, full-width action
  button and truncated cards. On tablets (≥ 700 dp wide) the desktop layout is used.

### macOS (beta)

macOS support is **beta**. A `.dmg` installer (drag RustyCache to Applications) is attached to each
release alongside the other packages. It is ad-hoc signed, not notarized: on first launch right-click
**Open** (or run `xattr -cr /Applications/RustyCache.app`). Or build it from source with Xcode command
line tools:

```sh
git clone https://github.com/theggsrepo/rustycache.git
cd rustycache
./packaging/macos/build-macos.sh      # -> dist/RustyCache.app + .zip + .dmg
open dist/RustyCache.app
```

On macOS the usual `~/.cache` / tool-cache targets apply; Trash uses the macOS Trash, and
self-updates are disabled.

## Downloads

All packages are attached to the [**v1.0.2 release**](https://github.com/theggsrepo/rustycache/releases/tag/v1.0.2):

| Platform | Asset |
|---|---|
| Linux (Debian-like) | [`rustycache_1.0.2_amd64.deb`](https://github.com/theggsrepo/rustycache/releases/download/v1.0.2/rustycache_1.0.2_amd64.deb) |
| Linux (any distro) | [`rustycache-v1.0.2-x86_64.AppImage`](https://github.com/theggsrepo/rustycache/releases/download/v1.0.2/rustycache-v1.0.2-x86_64.AppImage) · [`rustycache-1.0.2-linux-x86_64.tar.gz`](https://github.com/theggsrepo/rustycache/releases/download/v1.0.2/rustycache-1.0.2-linux-x86_64.tar.gz) |
| Windows (installer) | [`rustycache-setup-v1.0.2.exe`](https://github.com/theggsrepo/rustycache/releases/download/v1.0.2/rustycache-setup-v1.0.2.exe) |
| Windows (portable) | [`rustycache-v1.0.2-windows-x86_64.zip`](https://github.com/theggsrepo/rustycache/releases/download/v1.0.2/rustycache-v1.0.2-windows-x86_64.zip) |
| FreeBSD | [`rustycache-freebsd-amd64.tar.gz`](https://github.com/theggsrepo/rustycache/releases/download/v1.0.2/rustycache-freebsd-amd64.tar.gz) |
| Android (ARM64) | [`rustycache-1.0.2-android-arm64.apk`](https://github.com/theggsrepo/rustycache/releases/download/v1.0.2/rustycache-1.0.2-android-arm64.apk) |
| macOS (beta) | [`rustycache-1.0.2-macos-arm64.dmg`](https://github.com/theggsrepo/rustycache/releases/download/v1.0.2/rustycache-1.0.2-macos-arm64.dmg) (or `-x86_64.dmg` if the runner is Intel) |

Every tag (`v*`) triggers a fresh build of all packages via
[Release builds](.github/workflows/release.yml) (FreeBSD builds in a FreeBSD VM, Android with cargo + NDK r27 + aapt2/d8/apksigner; the macOS
beta `.dmg` is built by the [macOS release](.github/workflows/macos-release.yml) workflow on a macOS runner). Every push to `main` runs [CI](.github/workflows/ci.yml) —
`cargo check --all-targets` and `cargo test` on Linux and Windows.

## Features

- **Auto-scan on launch** — sizes, file counts and per-target status the moment the app opens.
- **Parallel scanning** — one worker per core (capped), progress streamed over a channel; the UI never blocks.
- **Dry-run by default** — a prominent toggle switch with an amber **PREVIEW** badge (or a blue/red **LIVE** badge once real deletion is armed) sits in the bottom bar; while on, nothing is deleted and you get a full report.
- **Trash by default** — files go to the platform trash (Linux freedesktop trash, Windows Recycle Bin); optional permanent deletion (selectable in the sidebar). On Android there is no trash, so deletion is always permanent.
- **Safety first**:
  - `~/.claude`, `~/.config`, `~/.local/share` are never listed or cleanable.
  - Symlinked roots are rejected; the walker never follows symlinks (`follow_links(false)`).
  - Every entry is verified to be inside the target root before deletion.
  - Filesystem roots (`/`, `C:\`, …) and the home directory itself are refused.
  - A confirmation dialog is always required before cleaning.
- **Pacman cache trimming** (Linux) — one click runs `pkexec paccache -rk2` (keeps the last 2 versions of each package); only offered when both `paccache` and `pkexec` are available.
- **Download-manager-style layout** — a sidebar with category navigation and live counts (All Caches, Default Caches, Other `~/.cache` Folders, System), selection actions and method choice; the content area lists the caches as cards; the bottom bar holds the mode switch, actions and a status strip.
- **Phone-friendly** — below 700 dp of width (all phones, Android) the UI switches to an app bar (☰ menu, logo, title, Scan) with a slide-in navigation drawer, tappable filter chips, stacked controls, a full-width action button and cards with truncated paths; on tablets and desktop the sidebar can still be hidden with the ☰ button.
- **Shizuku integration (Android)** — a **Connect to Shizuku** bar starts Shizuku, asks for authorization and runs the access grant as the shell user so other apps' caches unlock without digging through Settings.
- **Modern dark UI** — Catppuccin-inspired palette, bundled **Inter** font on every platform (Regular body, Bold headings) with egui's default glyphs as emoji fallback, the app logo in the sidebar and app bar, animated hover/selection highlights, an animated dry-run switch, size bars that grow in when a scan lands, a pulsing status dot and colored status pills.
- **Manual Dark / Light themes** — a **Theme** switch in the sidebar/drawer swaps the whole palette between the Catppuccin-inspired dark theme and a Latte-inspired light theme (saved to `settings.txt`).
- **Customizable logo color** — six color swatches under **Logo color** in the sidebar/drawer rotate the logo's hue; the choice is saved (`~/.config/rustycache/settings.txt`, or the app's private `files/` dir on Android) and applies everywhere the logo appears.
- **Sort by size or name** — largest caches first (default), unscanned targets sink to the bottom.
- **In-app installation guide** — the **Help** button in the top bar shows how to install RustyCache on every OS.
- **Auto-updates** — the AppImage and Windows installer builds check GitHub Releases on launch; when a newer version exists an **Update to vX** button appears — one click downloads and installs it, no manual download.

## Auto-updates

How updating works without touching a download page:

| Build | What happens |
|---|---|
| **AppImage** (Linux) | On launch the app asks GitHub for the latest release. If a newer one exists, an **Update to vX** button appears in the header. Clicking it downloads the new AppImage, atomically replaces the running one and relaunches the app. |
| **Windows installer** (`.exe`) | Same check; clicking **Update to vX** downloads the new `rustycache-setup-*.exe`, launches it, and exits so the installer can replace the binary. |
| `.deb` / `.tar.gz` / FreeBSD / Android / macOS | No self-replacement (managed by your package manager, manual install or the Android package installer) — the update check is skipped; update normally or rebuild from source. |

The check is a single read-only request to `api.github.com` at startup and can fail silently (offline
is fine — the app just works). Builds from a source checkout and the portable `.zip` do not
self-update.

## How it works

RustyCache never deletes anything on its own — every clean goes through the same guarded pipeline:

```mermaid
flowchart LR
    A[Auto-scan on launch] --> B{Target safe?}
    B -- "symlink / outside root / ~/.config, ~/.claude, ~/.local/share / filesystem root" --> X[Rejected]
    B -- ok --> C[User selects targets]
    C --> D[Dry-run report\nnothing deleted]
    D --> E[Confirmation dialog]
    E -- confirmed --> F[Trash by default\nor permanent delete]
    F --> G[Per-target summary\nerrors counted, never fatal]
```

## What it scans

| Group | Linux / FreeBSD | Windows | Android | Default |
|---|---|---|---|---|
| Default caches | `~/.cache/thumbnails`, `~/.cache/paru/clone`, `~/.cache/yay` | — | own internal cache (`/data/user/0/<pkg>/cache`), own external cache (`/sdcard/Android/data/<pkg>/cache`), `DCIM/.thumbnails` | selected |
| Tool caches (desktop) | `~/.cargo/registry/cache`, `~/.cargo/registry/src`, `~/.npm/_cacache` | same | — | selected |
| Discovered caches | everything else under `~/.cache` | none | other apps' `cache` folders under `/sdcard/Android/data/*` (when readable) | unselected |
| System (read-only) | Linux: `/var/cache/pacman/pkg` · FreeBSD: `/var/cache/pkg` | — | — | size shown only |

Permission-denied and missing paths are skipped and counted — a scan never fails.

## Usage

1. RustyCache scans automatically on start; press **Scan** to rescan.
2. Review the target cards (size, file count, status pills) and check what you want to clean.
3. Leave **Dry-run** on for a preview, or turn it off:
   - **Trash** — move to the trash (recoverable).
   - **Permanent** — delete for good (red warning, cannot be undone).
4. Press **Clean Selected** and confirm.
5. (Linux) Use **Trim Pacman Cache** to shrink `/var/cache/pacman/pkg` via `pkexec paccache -rk2`.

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

Run the tests:

```sh
cargo test
```

### Building the Android APK

The APK is packaged without Gradle by `packaging/android/build-apk.sh`:

1. `cargo` builds `librustycache.so` for the Android target (NDK clang as linker, 16 KB ELF alignment).
2. `aidl` + `javac` + `d8` compile the small Java Shizuku bridge (`packaging/android/java`,
   `packaging/android/aidl`) and the Shizuku API jars (fetched once from Maven Central) into `classes.dex`.
3. `aapt2` links resources and the hand-written `packaging/android/AndroidManifest.xml`
   (permissions, NativeActivity, Shizuku provider).
4. `zipalign` + `apksigner` produce the signed APK.

Requirements:

- Rust with the Android target: `rustup target add aarch64-linux-android`
- Android SDK with `platforms;android-34` and `build-tools;34.0.0` (or newer: aapt2, aidl, d8,
  zipalign, apksigner) and NDK r27 (`ndk;27.0.12077973`)
- JDK 17 (`javac`, `keytool`)
- `zip`, `unzip`, `curl`

```sh
export ANDROID_HOME="$HOME/Android/Sdk"
export ANDROID_NDK_HOME="$HOME/Android/Sdk/ndk/27.0.12077973"
./packaging/android/build-apk.sh      # -> dist/rustycache-<ver>-android-arm64.apk
adb install dist/rustycache-*-android-arm64.apk
```

The script signs the release APK with `~/.android/debug.keystore` (created automatically) unless
`ANDROID_KEYSTORE` / `ANDROID_KEYSTORE_PASSWORD` point at a real release keystore.

### Packaging scripts

| Script | Output |
|---|---|
| `packaging/build-deb.sh` | `dist/rustycache_<ver>_<arch>.deb` (uses `dpkg-deb`, or `ar`+`tar` on Arch) |
| `packaging/build-appimage.sh` | `rustycache-<ver>-<arch>.AppImage` (downloads linuxdeploy on first use) |
| `packaging/install-appimage.sh` | installs an AppImage into the application menu |
| `packaging/android/build-apk.sh` | `dist/rustycache-<ver>-android-arm64.apk` (cargo + NDK + aapt2/d8/apksigner, no Gradle) |
| `packaging/macos/build-macos.sh` | `dist/RustyCache.app` + `rustycache-<ver>-macos-<arch>.zip` (beta, run on macOS) |
| `packaging/aur/PKGBUILD` | AUR package source (Arch) |
| `packaging/windows/rustycache.nsi` | Windows installer script (built by CI with NSIS) |
| `install.sh` | universal TUI installer |

## Project layout

```
src/
  lib.rs         library crate: shared code + desktop entry
  main.rs        desktop binary (calls rustycache::run)
  app.rs         egui UI: theme/fonts, logo, sidebar + mobile drawer, animations, cards, dialogs
  scanner.rs     parallel size/file scanner (std::thread + mpsc + walkdir)
  cleaner.rs     trash/permanent deletion, safety guards, paccache wrapper
  targets.rs     per-OS cache target definitions (Linux, Windows, FreeBSD, Android)
  shizuku.rs     Shizuku integration (Android; no-ops elsewhere)
  android.rs     Android NativeActivity entry + JNI calls (permissions, Shizuku bridge)
  updater.rs     GitHub Releases self-updater (AppImage / Windows installer)
assets/          logo.svg, icon64.rgba, fonts/Inter-*.ttf, screenshot.png, demo.gif
packaging/       .desktop, deb/appimage/aur/nsis/android build files, icon.png
  android/       AndroidManifest.xml, res/, java/ (Shizuku bridge), aidl/, build-apk.sh
  macos/         build-macos.sh (beta app bundle)
install.sh       universal TUI installer
.github/         ci.yml, release.yml
```

## Star history

<a href="https://www.star-history.com/#theggsrepo/rustycache&Date">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=theggsrepo/rustycache&type=Date&theme=dark"/>
    <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/svg?repos=theggsrepo/rustycache&type=Date"/>
    <img alt="Star History Chart" src="https://api.star-history.com/svg?repos=theggsrepo/rustycache&type=Date"/>
  </picture>
</a>

## Contributing

Issues and pull requests are welcome. Please run `cargo test` and `cargo fmt --check` before opening
a PR — CI runs the same checks on Linux and Windows.

## License

MIT
