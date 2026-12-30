<div align="center">

<img src="assets/logo.svg" width="140" alt="RustyCache logo"/>

# RustyCache

**Blazing-fast, safe cache cleaning — dry-run first, trash by default.**

[![CI](https://github.com/theggsrepo/rustycache/actions/workflows/ci.yml/badge.svg)](https://github.com/theggsrepo/rustycache/actions/workflows/ci.yml)
[![Release builds](https://github.com/theggsrepo/rustycache/actions/workflows/release.yml/badge.svg)](https://github.com/theggsrepo/rustycache/actions/workflows/release.yml)
[![release](https://img.shields.io/badge/release-v1.2.0-89b4fa)](https://github.com/theggsrepo/rustycache/releases)
[![status](https://img.shields.io/badge/status-stable-a6e3a1)](https://github.com/theggsrepo/rustycache/releases)
[![platform](https://img.shields.io/badge/platform-Linux%20%7C%20Windows%20%7C%20FreeBSD%20%7C%20Android%20%7C%20macOS%20(beta)%20%7C%20iOS%20jailbroken%20(beta)-313244)](#downloads)
[![license](https://img.shields.io/badge/license-MIT-a6e3a1)](#license)

> **RustyCache v1.2.0.** Windows and Android builds are compiled by CI; dry-run is on by default — use it first and report any issues.

A modern dark-themed GUI (built with [egui](https://github.com/emilk/egui)) for scanning and
cleaning caches on Linux, Windows, FreeBSD and Android, with **macOS beta** and **jailbroken iOS (beta)** builds. It scans in parallel on background threads,
so the UI never freezes — and it is deliberately conservative: **nothing is deleted without an
explicit confirmation, and dry-run is on by default.**

</div>

## Screenshots

![RustyCache main window — dark theme](assets/screenshot.png)

![RustyCache — light theme](assets/screenshot-light.png)

![RustyCache demo](assets/demo.gif)

## Quick install (TUI installer)

One command — fetches the latest release, **verifies its SHA-256 against the release `SHA256SUMS`**
and installs the native package for your system:

| System | Installed as |
|---|---|
| Debian-like (`apt-get` + `dpkg`) | `.deb` package (includes menu entry + icon) |
| Other Linux x86_64 / FreeBSD amd64 | release tarball binary → `/usr/local/bin/rustycache` + application-menu shortcut (`/usr/share/applications/rustycache.desktop` + icon) |
| Any other OS/arch | built from the tagged source with `cargo` + same shortcut |

All desktop installs create a **RustyCache** entry in the application menu (with logo) that runs the
installed binary/AppImage. `--uninstall` stops running instances and removes **every RustyCache version it
can find** — package-manager installs, `/usr/local/bin`, `/usr/bin`, `/opt/rustycache`, `~/.local/bin`,
`~/.cargo/bin`, leftover binaries/AppImages in `~/Downloads`/`~/Applications`/`~/Desktop` and PATH,
all menu entries/icons and `~/.config/rustycache` (including old v0.1.0 curl installs).

```sh
curl -fsSL https://raw.githubusercontent.com/theggsrepo/rustycache/main/install.sh | bash

# other modes
curl -fsSL .../install.sh | bash -s -- --appimage   # AppImage + menu entry in ~/.local/bin (self-updating)
curl -fsSL .../install.sh | bash -s -- --source     # build from source
curl -fsSL .../install.sh | bash -s -- --uninstall  # remove all versions, leftovers, shortcuts and config
```

Options: `--appimage`, `--binary`, `--source`, `--uninstall`, `--help`. The installer prints the
release version it installs (`RustyCache 1.2.0 installer …`) and aborts on a checksum mismatch.

### Linux

| Distro | Command |
|---|---|
| Debian / Ubuntu / Mint | `sudo apt install ./rustycache_1.2.0_amd64.deb` |
| Any Linux (AppImage) | `chmod +x rustycache-v1.2.0-x86_64.AppImage && ./rustycache-v1.2.0-x86_64.AppImage` |
| Any Linux (tarball) | `tar xzf rustycache-1.2.0-linux-x86_64.tar.gz` then install `stage/rustycache` + `stage/rustycache.png` + `stage/rustycache.desktop` (see below) |
| Arch / CachyOS | An AUR `PKGBUILD` is included at [`packaging/aur/PKGBUILD`](packaging/aur/PKGBUILD) (not yet published to the AUR — build locally with `makepkg -si`, or use the tarball) |

**Tarball install with logo and menu shortcut** — the archive contains the binary, `README.md`,
the logo (`rustycache.png`) and a desktop entry (`rustycache.desktop`):

```sh
tar xzf rustycache-1.2.0-linux-x86_64.tar.gz
sudo cp stage/rustycache /usr/local/bin/
sudo cp stage/rustycache.png /usr/share/icons/hicolor/256x256/apps/
sudo cp stage/rustycache.desktop /usr/share/applications/
```

The desktop entry has `Exec=rustycache` (found on `PATH`) and `Icon=rustycache`. The running
window also embeds the logo as its taskbar/dock icon, so it shows even when run directly.

**Installable AppImage** — register it in your application menu:

```sh
./packaging/install-appimage.sh rustycache-v1.2.0-x86_64.AppImage   # menu entry + ~/.local/bin
./packaging/install-appimage.sh --uninstall                         # remove again
```

### Windows

- **Installer:** run `rustycache-setup-v1.2.0.exe` — installs to Program Files, adds Start-menu
  and desktop shortcuts, registers an uninstaller in Add/Remove Programs.
- **Portable:** unzip `rustycache-v1.2.0-windows-x86_64.zip` (contains `rustycache.exe`, `README.md` and `icon.ico`) and run `rustycache.exe`.
- The binaries are unsigned: if SmartScreen warns, choose **More info → Run anyway**.
- Windows builds link the C runtime statically — no Visual C++ Redistributable / `VCRUNTIME140.dll`
  is needed. CI verifies this on every build (`packaging/windows/check-crt-static.py`).
- `rustycache.exe` has the RustyCache logo embedded as its file icon (plus product/version details
  in Properties); the installer and Start-menu/desktop shortcuts use the same icon.

### FreeBSD

```sh
tar xzf rustycache-freebsd-amd64.tar.gz
sudo cp rustycache /usr/local/bin/
sudo cp rustycache.png /usr/local/share/icons/hicolor/256x256/apps/
sudo cp rustycache.desktop /usr/local/share/applications/
rustycache
```

The archive ships the logo and desktop entry alongside the binary, and the window carries the
logo as its taskbar icon.

### Android

RustyCache for Android is a NativeActivity app (ARM64, Android 7.0+), signed with the Android debug
key for sideloading:

```sh
adb install rustycache-1.2.0-android-arm64.apk
# or copy the .apk to the phone and open it (allow "Install unknown apps")
```

- **Works out of the box** on the app's own cache folders (`/data/user/0/com.theggsrepo.rustycache/cache`
  and its external cache under `/sdcard/Android/data/...`), plus gallery thumbnails when readable.
- **Other apps' caches — Connect to Shizuku:** Android 11+ blocks `/sdcard/Android/data` in the
  FUSE storage layer for every app process — even one holding *All files access*, so a plain
  `MANAGE_EXTERNAL_STORAGE` grant is **not** enough. Only the shell user (ADB/root) can read those
  folders, so RustyCache uses Shizuku for them. A **Connect to Shizuku** bar is always shown at the
  top of the list:
  1. Install [Shizuku](https://shizuku.rikka.app/) and start it (wireless debugging or root).
  2. Tap **Open Shizuku**, then return — the bar updates by itself.
  3. Tap **Authorize** and allow RustyCache in the Shizuku dialog.
  4. Once connected, RustyCache lists every other app's `cache` folder under *Other App Caches*
     (`find`/`du`-style commands run as the shell user through Shizuku's remote-process API, using
     the same age filter), shows their real sizes/file counts, and cleans them through the shell
     user. It also runs `appops set com.theggsrepo.rustycache MANAGE_EXTERNAL_STORAGE allow` for
     itself so shared storage is readable.
- While Shizuku is not connected, a banner explains why other apps' caches are hidden. Target
  discovery, scanning and the age filter work the same as on desktop; cleaning goes through the
  usual dry-run → confirm → clean flow (Android has no trash can, so deletes are permanent).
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

### iOS — jailbroken devices (beta)

A `.ipa` is attached to each release (`rustycache-<ver>-ios-arm64.ipa`) for **jailbroken iPhones**
(TrollStore, Filza, or `ldid`/AppSync). It is NOT App Store / TestFlight — it is fake-signed with
`platform-application` + `com.apple.private.security.no-sandbox` entitlements so it can run outside
the usual sandbox on a jailbroken device.

- Install with **TrollStore** (open the `.ipa` in Filza/TrollStore) or `ideviceinstaller -i` /
  `ipainstaller` on a jailbroken device.
- Uses the wgpu/Metal renderer and winit's UIKit backend; the phone layout (drawer, chips,
  full-width actions, touch) is the same as the Android build.
- iOS has no trash can: deletion is permanent (dry-run still defaults to on).
- Exclude list, age filter, stats and themes work as on desktop (`config.toml` in the app container).
- Minimum iOS 14, ARM64. Built by `.github/workflows/ios-release.yml` on a macOS runner
  (`packaging/ios/build-ipa.sh`); the app icon is generated from `assets/logo.svg`.

On macOS the usual `~/.cache` / tool-cache targets apply; Trash uses the macOS Trash, and
self-updates are disabled.

## Downloads

All packages are attached to the [**v1.2.0 release**](https://github.com/theggsrepo/rustycache/releases/tag/v1.2.0):

| Platform | Asset |
|---|---|
| Linux (Debian-like) | [`rustycache_1.2.0_amd64.deb`](https://github.com/theggsrepo/rustycache/releases/download/v1.2.0/rustycache_1.2.0_amd64.deb) |
| Linux (any distro) | [`rustycache-v1.2.0-x86_64.AppImage`](https://github.com/theggsrepo/rustycache/releases/download/v1.2.0/rustycache-v1.2.0-x86_64.AppImage) · [`rustycache-1.2.0-linux-x86_64.tar.gz`](https://github.com/theggsrepo/rustycache/releases/download/v1.2.0/rustycache-1.2.0-linux-x86_64.tar.gz) |
| Windows (installer) | [`rustycache-setup-v1.2.0.exe`](https://github.com/theggsrepo/rustycache/releases/download/v1.2.0/rustycache-setup-v1.2.0.exe) |
| Windows (portable) | [`rustycache-v1.2.0-windows-x86_64.zip`](https://github.com/theggsrepo/rustycache/releases/download/v1.2.0/rustycache-v1.2.0-windows-x86_64.zip) |
| FreeBSD | [`rustycache-freebsd-amd64.tar.gz`](https://github.com/theggsrepo/rustycache/releases/download/v1.2.0/rustycache-freebsd-amd64.tar.gz) |
| Android (ARM64) | [`rustycache-1.2.0-android-arm64.apk`](https://github.com/theggsrepo/rustycache/releases/download/v1.2.0/rustycache-1.2.0-android-arm64.apk) |
| macOS (beta) | [`rustycache-1.2.0-macos-arm64.dmg`](https://github.com/theggsrepo/rustycache/releases/download/v1.2.0/rustycache-1.2.0-macos-arm64.dmg) |
| iOS — jailbroken (beta) | [`rustycache-1.2.0-ios-arm64.ipa`](https://github.com/theggsrepo/rustycache/releases/download/v1.2.0/rustycache-1.2.0-ios-arm64.ipa) |
| Checksums | `SHA256SUMS` — SHA-256 of every release asset (verified by the built-in updater) |

Every tag (`v*`) triggers a fresh build of all packages via
[Release builds](.github/workflows/release.yml) (FreeBSD builds in a FreeBSD VM, Android with cargo + NDK r27 + aapt2/d8/apksigner; the macOS
beta `.dmg` is built by the [macOS release](.github/workflows/macos-release.yml) workflow on a macOS runner).
Before publishing, the workflow verifies that every artifact carries the tag's version (Linux binaries,
AppImage, `.deb` metadata, FreeBSD binary, Windows binary and the APK manifest) so all platforms always
ship the same release. Every push to `main` runs [CI](.github/workflows/ci.yml) —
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
- **Manual Dark / Light themes** — a **Theme** switch in the sidebar/drawer swaps the whole palette between the Catppuccin-inspired dark theme and a Latte-inspired light theme (saved to `config.toml`).
- **Customizable logo color** — six color swatches under **Logo color** in the sidebar/drawer rotate the logo's hue; the choice is saved (`~/.config/rustycache/config.toml`, or the app's private `files/` dir on Android) and applies everywhere the logo appears.
- **Expanded targets** — Windows `%TEMP%`/`%LOCALAPPDATA%\Temp`, GPU shader caches (D3DSCache, NVIDIA, AMD, Intel) and cache-only browser folders (Chrome, Edge, Brave, Chromium, Firefox `cache2`/`startupCache`); cross-platform dev caches (pip, uv, pnpm, yarn, go, gradle, flatpak per-app caches); Docker/Podman root caches shown as read-only size; FreeBSD `pkg clean` button with its own confirmation dialog.
- **Age filter (`mtime`)** — **All / >7d / >30d / >90d** chips in the list: the scanner and cleaner only count and delete files modified longer ago than the threshold; newer files and the folders holding them stay. Saved as the default in `config.toml`.
- **Structured config (`config.toml`)** — theme, logo color, persistent **exclude list**, default age filter and lifetime **stats** (bytes/files cleaned, clean runs), with automatic migration from the old `settings.txt`.
- **Excludes & Stats window** — sidebar button (also inside the mobile drawer) opens a window to view lifetime stats, add/remove excluded paths and manage persistent excludes; excluded paths are never listed, scanned or cleaned.
- **Headless CLI** — `--dry-run`, `--clean`, `--permanent --yes`, `--older-than <days>`, `--json`, `--help`; launches the GUI when called without flags.
- **Checksum-verified updates** — releases ship a `SHA256SUMS` file and the updater refuses to replace or run a download whose SHA-256 does not match.
- **Sort by size or name** — largest caches first (default), unscanned targets sink to the bottom.
- **In-app installation guide** — the **Help** button in the top bar shows how to install RustyCache on every OS.
- **Auto-updates** — every desktop build (Linux AppImage, Linux `.deb`/tarball, Windows, FreeBSD, macOS beta) checks GitHub Releases on launch; when a newer version exists an **Update to vX** button appears — one click downloads, checksum-verifies and installs it, no manual download.

## Auto-updates

How updating works without touching a download page:

On launch the app asks GitHub for the latest release. If a newer one exists an **Update to vX**
button appears in the header; clicking it downloads the asset for the running platform, verifies its
SHA-256 and installs it:

| Build | What happens |
|---|---|
| **AppImage** (Linux) | Downloads the new AppImage, stages it next to the running file (so replacing works even when `/tmp` is on a different filesystem, e.g. tmpfs), atomically renames it over the old AppImage and relaunches the app. |
| **Linux binary** (`.deb`, `.tar.gz`, source build) | Downloads the release tarball, extracts the new binary and atomically replaces the running executable, then relaunches. If the executable lives in a root-owned directory (`/usr/bin`, `/usr/local/bin`, `/opt`) it asks the polkit agent (`pkexec install`) for permission. |
| **FreeBSD** | Same tarball replacement as the Linux binary build. |
| **Windows** (installer or portable `.exe`) | Downloads `rustycache-setup-*.exe`, launches it and exits so the installer can replace the binary. |
| **macOS (beta)** | Downloads the `.dmg` and opens it in Finder (`hdiutil attach`) so the new app can be dragged to Applications. |
| **Android** | Not self-updating yet — install the new APK manually. |

The check is a single read-only request to `api.github.com` at startup and can fail silently (offline
is fine — the app just works).

**Checksum verification:** every release includes `SHA256SUMS` (generated in the release workflow).
Before replacing or launching anything, the updater downloads `SHA256SUMS`, finds the entry for the
asset and verifies the downloaded file's SHA-256; a missing checksum list or a mismatch aborts the
update and deletes the download.

Network access uses `curl`, `wget` or FreeBSD's `fetch`, whichever is available.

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

| Group | Linux / FreeBSD / macOS | Windows | Android | Default |
|---|---|---|---|---|
| Default caches | `~/.cache/thumbnails`, `~/.cache/paru/clone`, `~/.cache/yay` | — | own internal cache (`/data/user/0/<pkg>/cache`), own external cache (`/sdcard/Android/data/<pkg>/cache`), `DCIM/.thumbnails` | selected |
| Tool caches (desktop) | `~/.cargo/registry/cache`, `~/.cargo/registry/src`, `~/.npm/_cacache` | same | — | selected |
| Dev caches | `~/.cache/pip`, `~/.cache/uv`, `~/.cache/yarn`, `~/.cache/go-build`, `~/.pnpm-store`, `~/.gradle/caches`, `~/go/pkg/mod/cache/download` (macOS: `~/Library/Caches/{pip,uv,yarn,go-build,Homebrew}`) | `%LOCALAPPDATA%{pip\Cache, uv\cache, Yarn\Cache, yarn\berry\cache, pnpm\store, go-build}`, `%\.gradle\caches`, `~\.pnpm-store`, `~\go\pkg\mod\cache\download` | — | selected (only when present) |
| Flatpak | `~/.var/app/<app-id>/cache` (one target per app) | — | — | unselected |
| Windows temp + GPU | — | `%TEMP%`, `%LOCALAPPDATA%\Temp`, `D3DSCache`, `NVIDIA\DXCache`, `NVIDIA\GLCache`, `AMD\DxCache`, `Intel\ShaderCache` | — | selected (only when present) |
| Browser caches | discovered under `~/.cache` | Chrome/Edge/Brave/Chromium `<User Data>/<Profile>/{Cache,Code Cache,GPUCache}`, Firefox `Profiles/*/{cache2,startupCache}` — cache folders only | — | selected |
| Discovered caches | everything else under `~/.cache` | none | other apps' `cache` folders under `/sdcard/Android/data/*` (when readable) | unselected |
| System (read-only) | Linux: `/var/cache/pacman/pkg` · FreeBSD: `/var/cache/pkg` · `/var/lib/docker`, `/var/lib/containers` (Docker/Podman root) | — | — | size shown only |

Permission-denied and missing paths are skipped and counted — a scan never fails. Rootless
Docker/Podman stores live under `~/.local/share`, which is protected and never listed or touched,
so only the system-wide stores are shown (as read-only size).

## Usage

1. RustyCache scans automatically on start; press **Scan** to rescan.
2. Review the target cards (size, file count, status pills) and check what you want to clean.
3. Leave **Dry-run** on for a preview, or turn it off:
   - **Trash** — move to the trash (recoverable).
   - **Permanent** — delete for good (red warning, cannot be undone).
4. Press **Clean Selected** and confirm.
5. Use the **Age** chips (**All / >7d / >30d / >90d**) to only count and clean files older than the chosen age; newer files are left untouched.
6. (Linux) Use **Trim Pacman Cache** to shrink `/var/cache/pacman/pkg` via `pkexec paccache -rk2`.
7. (FreeBSD) Use **Clean pkg Cache** — asks for confirmation, then runs `pkexec pkg clean -y` for `/var/cache/pkg`.
8. Open **Excludes & stats…** in the sidebar (or the mobile drawer) to view lifetime stats and manage the persistent exclude list.

## Command-line interface

Running `rustycache` with any option uses the headless CLI instead of the GUI (same targets, scanner,
cleaner and safety guards):

```sh
rustycache --dry-run                          # preview (default): delete nothing
rustycache --dry-run --older-than 30 --json   # machine-readable JSON, files older than 30 days
rustycache --clean                            # really delete — moves matching files to the trash
rustycache --clean --permanent --yes          # permanent delete (must be explicit)
rustycache --help
```

| Option | Meaning |
|---|---|
| `--dry-run` | Preview only — scan and report, delete nothing. Wins over `--clean`; also the default when no `--clean` is given. |
| `--clean` | Delete matching files. Trash by default (Windows Recycle Bin / freedesktop / macOS Trash); on Android permanent. |
| `--permanent` | Delete permanently instead of trashing — requires `--clean` **and** `--yes`. |
| `--yes` | Confirms permanent deletion. |
| `--older-than <days>` | Only include files older than `days` days (mtime); `0` = all. Defaults to `min_age_days` from `config.toml`. |
| `--json` | Print JSON (`mode`, `dry_run`, `older_than_days`, `targets[]`, `totals`). |
| `-h`, `--help` | Usage text. |

Real CLI cleans also update the lifetime stats. On Windows the release build attaches to the parent
console so CLI output works from a terminal.

## Configuration (`config.toml`)

Stored at `~/.config/rustycache/config.toml` (Linux/FreeBSD; `%APPDATA%\rustycache\config.toml` on
Windows, `~/Library/Application Support/rustycache/config.toml` on macOS, `files/config.toml` in the
app's private dir on Android):

```toml
theme = "dark"            # "dark" or "light"
logo_hue = 0.0            # logo color rotation in degrees
min_age_days = 0          # default age filter (0 = all files)
exclude = ["~/important-cache", "/mnt/big/do-not-touch"]   # persistent excludes

[stats]                   # lifetime stats (updated by real GUI and CLI cleans)
bytes_cleaned = 0
files_cleaned = 0
clean_runs = 0
```

- **Backwards compatibility:** if `config.toml` is missing but the legacy `settings.txt`
  (`logo_hue=…`, `theme=…`) exists next to it, it is migrated automatically on first launch.
- **Excludes:** paths in `exclude` (leading `~` expanded to the home directory) are never listed,
  scanned or cleaned — they are filtered out of the target list and the cleaner refuses them as
  roots (`RootProtected`), just like `~/.claude`, `~/.config` and `~/.local/share`.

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
2. `javac` + `d8` compile the small Java Shizuku bridge (`packaging/android/java`) together with
   the Shizuku API jars (fetched once from Maven Central) into `classes.dex`.
3. `aapt2` links resources and the hand-written `packaging/android/AndroidManifest.xml`
   (permissions, NativeActivity, Shizuku provider).
4. `zipalign` + `apksigner` produce the signed APK.

Requirements:

- Rust with the Android target: `rustup target add aarch64-linux-android`
- Android SDK with `platforms;android-34` and `build-tools;34.0.0` (or newer: aapt2, d8,
  zipalign, apksigner) and NDK r27 (`ndk;27.0.12077973`)
- JDK 17 (`javac`, `keytool`)
- `zip`, `unzip`, `curl`

```sh
export ANDROID_HOME="$HOME/Android/Sdk"
export ANDROID_NDK_HOME="$HOME/Android/Sdk/ndk/27.0.12077973"
./packaging/android/build-apk.sh      # -> dist/rustycache-<ver>-android-arm64.apk
adb install dist/rustycache-*-android-arm64.apk
```

### Android release signing

The script signs the release APK with `~/.android/debug.keystore` (created automatically) unless a
real release keystore is provided through environment variables:

| Variable | Meaning |
|---|---|
| `ANDROID_KEYSTORE` | Path to the signing keystore (`.jks` / `.keystore`) |
| `ANDROID_KEYSTORE_PASSWORD` | Keystore (and key) password |
| `ANDROID_TARGET` | Rust target triple (default `aarch64-linux-android`) |
| `ANDROID_BUILD_TOOLS` / `ANDROID_PLATFORM_JAR` | Optional overrides for SDK paths |

The release workflow reads two optional repository secrets:
`ANDROID_KEYSTORE_BASE64` (base64-encoded keystore) and `ANDROID_KEYSTORE_PASSWORD`; when they are
not set it falls back to the debug keystore. **No secrets or keystores are committed to the
repository** — configure them under Settings → Secrets and variables → Actions.

### Packaging scripts

| Script | Output |
|---|---|
| `packaging/build-deb.sh` | `dist/rustycache_<ver>_<arch>.deb` (uses `dpkg-deb`, or `ar`+`tar` on Arch) |
| `packaging/build-appimage.sh` | `rustycache-<ver>-<arch>.AppImage` (downloads linuxdeploy on first use) |
| `packaging/install-appimage.sh` | installs an AppImage into the application menu |
| `packaging/android/build-apk.sh` | `dist/rustycache-<ver>-android-arm64.apk` (cargo + NDK + aapt2/d8/apksigner, no Gradle) |
| `packaging/macos/build-macos.sh` | `dist/RustyCache.app` + `rustycache-<ver>-macos-<arch>.zip` (beta, run on macOS) |
| `packaging/ios/build-ipa.sh` | `dist/rustycache-<ver>-ios-arm64.ipa` (jailbroken beta, run on macOS with the iOS Rust target) |
| `packaging/aur/PKGBUILD` | AUR package source (Arch) |
| `packaging/windows/rustycache.nsi` | Windows installer script (built by CI with NSIS) |
| `install.sh` | quick installer for `curl | bash` (checksum-verified `.deb` / binary / AppImage / source) |

## Project layout

```
src/
  lib.rs         library crate: shared code + desktop entry
  main.rs        desktop binary (calls rustycache::run)
  app.rs         egui UI: theme/fonts, logo, sidebar + mobile drawer, age filter, excludes/stats, cards, dialogs
  cli.rs         headless CLI (--dry-run/--clean/--older-than/--json)
  config.rs      config.toml (theme, logo, excludes, age, lifetime stats) + settings.txt migration
  scanner.rs     parallel size/file scanner (std::thread + mpsc + walkdir)
  cleaner.rs     trash/permanent deletion, safety guards, paccache wrapper
  targets.rs     per-OS cache target definitions (Linux, Windows, FreeBSD, Android)
  shizuku.rs     Shizuku integration (Android; no-ops elsewhere)
  android.rs     Android NativeActivity entry + JNI calls (permissions, Shizuku bridge)
  updater.rs     GitHub Releases self-updater (AppImage, Linux/FreeBSD binary, Windows installer, macOS dmg)
assets/          logo.svg, icon64.rgba, fonts/Inter-*.ttf, screenshot.png, demo.gif
packaging/       .desktop, deb/appimage/aur/nsis/android build files, icon.png
  android/       AndroidManifest.xml, res/, java/ (Shizuku bridge), build-apk.sh
  macos/         build-macos.sh (beta app bundle)
  ios/           Info.plist, entitlements, app icons, build-ipa.sh (jailbroken beta)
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
