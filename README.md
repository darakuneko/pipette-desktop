# Pipette
<p align="center">
  <img width="1024" alt="keymap-editor" src="docs/screenshots/layer-panel-collapsed.png" />
</p>
Refining the way you interact with your Vial-powered keyboards.

Pipette is an independent keymap editor compatible with [Vial](https://get.vial.today/), written in Rust with [GPUI](https://gpui.rs/).  \
Communicates with Vial keyboards via USB HID to configure keymaps, macros, lighting, and more.

[![Rust](https://img.shields.io/badge/Rust-000000?style=flat&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![GPUI](https://img.shields.io/badge/GPUI-084CCF?style=flat)](https://gpui.rs/)
[![pnpm](https://img.shields.io/badge/pnpm-F69220?style=flat&logo=pnpm&logoColor=white)](https://pnpm.io/)

## Table of Contents

- [Installation](#installation)
- [Migrating from 0.4](#migrating-from-04)
- [System Requirements](#system-requirements)
- [Usage](#usage)
- [Updating](#updating)
- [Operation Guide](#operation-guide)
- [Platform Setup](#platform-setup)
  - [Linux](#linux)
  - [macOS](#macos)
- [Features](#features)
- [Development](#development)
- [Architecture](#architecture)
- [Data & Privacy](#data--privacy)
- [Donate](#donate)
- [Contributing](#contributing)
- [Acknowledgments](#acknowledgments)
- [License](#license)

## Installation

Download the latest release for your platform:

- **Windows (x64)**  
  https://github.com/darakuneko/pipette-desktop/releases/latest/download/Pipette-win-x64.exe

- **macOS (Apple Silicon)**  
  https://github.com/darakuneko/pipette-desktop/releases/latest/download/Pipette-mac-arm64.dmg

- **Linux (x86_64 AppImage)**  
  https://github.com/darakuneko/pipette-desktop/releases/latest/download/Pipette-linux-x86_64.AppImage

### Windows installer

Run `Pipette-win-x64.exe`. Pipette is installed for your user only (no administrator rights needed), into `%LOCALAPPDATA%\Pipette` by default; the installer lets you choose another folder.

- The installer is **not code-signed**, so SmartScreen may warn about it: choose **More info › Run anyway**.
- Uninstalling Pipette does not delete your data folder (`%APPDATA%\pipette-desktop`), even with the uninstaller's option to delete app data: that option removes only the data stored under `app.pipette.desktop`.

### macOS disk image

Open `Pipette-mac-arm64.dmg` and drag **Pipette** into **Applications** (replace the old app if there is one). The app is signed with a Developer ID and notarized by Apple. It needs macOS 12 or later on Apple Silicon. Run it from Applications, not from the disk image: an app run from the disk image does not update itself (see [Updating](#updating)).

### Linux AppImage

Make the AppImage executable and run it; see [Platform Setup › Linux](#linux) for the udev rules keyboards need and [System Requirements](#system-requirements) for what the system has to provide.

## Migrating from 0.4

Pipette 0.5 and later take the 0.4 data over in place: it opens the same data folder that 0.4 used, without copying or converting it. The sync format is unchanged, so PCs still running 0.4 keep syncing with it.

### Before you install

1. Quit Pipette 0.4 from the tray menu (**Quit**), not just the window. If a sync password change is unfinished in 0.4, finish it first.
2. Back up the data folder and the autostart entry:

| OS | Data folder | Autostart entry |
|---|---|---|
| Windows | `%APPDATA%\pipette-desktop` | `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (export with `reg export`) |
| macOS | `~/Library/Application Support/pipette-desktop` | Login item (note whether **Launch at Login** is on) |
| Linux | `~/.config/pipette-desktop` | `~/.config/autostart/pipette.desktop` |

There is no supported way back to 0.4; the backup is the safety net.

### After the first launch

- Sign in to Google again (Settings › Connect › Google Account › **Connect**) and enter your sync encryption password again. Sign-in data is now protected by the OS key store, and the files 0.4 saved are not read. Changes 0.4 had not uploaded are sent once you sign in with the same Google account.
- **Launch at Login** is taken over: when on, the autostart entry starts 0.5; when off, it is removed.
- Do not run 0.4 and 0.5 at the same time. 0.5 refuses to start while 0.4 is running; on Linux and macOS it cannot stop 0.4 from starting afterwards.

#### Windows: from 0.4

The installer uninstalls 0.4 for your user (the data folder is kept) and installs per user into `%LOCALAPPDATA%\Pipette` (`pipette.exe`). If 0.4 was installed for all users, uninstall it from **Settings › Apps** first. Taskbar pins are lost; the desktop shortcut is created only if you tick it at the end of the installer. Uninstalling 0.5 does not delete `%APPDATA%\pipette-desktop`.

#### macOS: from 0.4

Replace `Pipette.app` in Applications. On macOS 12, a login item registered by 0.4 keeps working, but turning **Launch at Login** off cannot remove it; remove it in the system settings. macOS 13 and later are not affected.

#### Linux: from 0.4

Install the udev rule again; see [udev Rules](#udev-rules). If 0.4 saved its window size under GNOME Wayland, the first launch opens the window slightly taller. Proxy settings come from the `HTTPS_PROXY` / `HTTP_PROXY` / `NO_PROXY` environment variables; the GNOME proxy settings are not used.

## System Requirements

Pipette's window has a minimum size of **1280×1024**, and defaults to **1440×1024** (or larger is recommended) on first launch.

It might feel a bit large — but keyboards are wide, so this is what it takes to work with them comfortably. Sorry!

On a display whose usable work area (screen space minus the Dock, taskbar, or menu bar) is smaller than that minimum — common on smaller MacBook screens — the window is clamped to fit the visible area instead.

Pipette draws its window itself, with the graphics card or the system's software renderer. It needs no web view (WebView2 or WebKitGTK).

| OS | Graphics | Also needed |
|---|---|---|
| Windows | Direct3D 11 (Windows' own software renderer is enough) | — |
| macOS | Metal | macOS 12 or later on Apple Silicon |
| Linux | A Vulkan or OpenGL driver. Mesa's software rendering is enough (on Debian and Ubuntu `mesa-vulkan-drivers` or `libgl1-mesa-dri`) | X11 or Wayland, and for the file dialogs [xdg-desktop-portal](https://github.com/flatpak/xdg-desktop-portal) with a backend that has a file chooser |

- **Linux file dialogs:** GNOME, KDE Plasma and most desktops come with the portal. A bare window manager may not: install `xdg-desktop-portal` and a backend such as `xdg-desktop-portal-gtk`. Without it Pipette runs, but cannot import or export files, and says that it failed.
- If the window cannot be opened, Pipette says so in a system message and quits. On Linux it uses `zenity`, `kdialog`, `xmessage` or a notification, whichever is there.

## Usage

### Quick Start

1.  Connect your Vial-compatible keyboard via USB.
2.  Launch Pipette.
3.  The keyboard will be detected automatically.
4.  Select a layer and start editing key assignments.

## Updating

Pipette checks for a new version shortly after it starts (after any startup notice is closed) and shows what it found: open the release page to see what changed, **Update** to download, verify and install it, **Not now**, or **Skip this version** (a newer version is still offered). Settings → About → **Check for updates** checks at any time.

- Every update is downloaded and verified with Pipette's signing key first. Pipette then saves your work and quits as usual, installs the update, and starts again as the new version.
- A pre-release (beta) gets the betas and the releases; a release gets releases only.
- If the download or the verification fails, nothing is installed and Pipette keeps running. If the install itself fails, Pipette has already quit: start it again and it shows what went wrong (if the previous version could not be put back, it also says where a copy of it was kept). You can always download the new version from the [releases page](https://github.com/darakuneko/pipette-desktop/releases) and install it over the old one; your settings and data are kept.
- **Windows:** the installer runs without questions and starts Pipette again. Pipette is installed for your user only, so no administrator rights are needed.
- **macOS:** move Pipette to Applications first: an app run from the disk image (or from a quarantined copy) does not update itself. If Pipette cannot write to the folder it is in, macOS asks for an administrator password.
- **Linux:** only the AppImage updates itself (an extracted AppImage does not). The file is replaced where it is, so it must be writable.

## Operation Guide

For complete instructions with screenshots:

-   [Operation Guide](https://darakuneko.github.io/pipette-desktop/guide.html)

## Platform Setup

### Linux

#### AppImage executable

Make the AppImage executable before launching:

```bash
chmod +x Pipette-linux-x86_64.AppImage
```

The AppImage uses the static AppImage runtime, so `libfuse2` does not need to be installed.

#### Updating the AppImage

Pipette updates the AppImage itself (see [Updating](#updating)). The AppImage also embeds update information, so [AppImageUpdate](https://github.com/AppImageCommunity/AppImageUpdate) can update it in place, downloading only the changed parts.

#### udev Rules

udev rules are required to access keyboards:

```bash
sudo cp scripts/59-vial.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules && sudo udevadm trigger
```

`scripts/59-vial.rules` is in this repository; the AppImage also carries a copy at `usr/lib/Pipette/udev/59-vial.rules`.

If `99-vial.rules` is installed from an earlier version, install the rule above as well. Under the old name the rule runs after systemd's `73-seat-late.rules`, so a keyboard plugged in during a session can stay inaccessible. The old file is then no longer needed:

```bash
sudo rm /etc/udev/rules.d/99-vial.rules
```

#### Monitor App on Wayland (GNOME Shell extension)

The typing-view Monitor App toggle tags each minute of recording with the active application name. X11 exposes the focused window directly, but on Wayland the desktop sandboxes window focus, so Pipette falls back to a GNOME Shell extension.

To enable Monitor App on Wayland, install the **Focused Window D-Bus** GNOME Shell extension:

https://extensions.gnome.org/extension/5592/focused-window-d-bus/

Without the extension Monitor App silently records `null` for every minute on Wayland — keystroke counts still flow to the analytics, but per-app breakdowns are unavailable. Compositors other than GNOME Shell (KDE Plasma, Sway, etc.) are not currently supported; each would need its own focus-bridge implementation.

#### Distribution Policy

Pipette is officially distributed only as an AppImage on Linux.

We do not provide or document distro-specific packages (.deb, .rpm, AUR, Flatpak, Snap, etc.) in order to keep the maintenance and support scope focused on the AppImage release.

Community-maintained packages may exist, but they are not officially supported.

### macOS

#### Monitor App

The typing-view Monitor App toggle reads the name of the frontmost application, which normally works without any permission on macOS. If the application name does not appear (macOS behaviour can change between versions), allowing Pipette in **System Settings → Privacy & Security → Accessibility** may help.

#### Launch at Login on macOS 12

On macOS 13 and later, **Launch at Login** registers Pipette as a login item and removes it again when turned off. On macOS 12 Pipette does not register a login item itself: a login item that Pipette 0.4 registered keeps starting Pipette, but turning **Launch at Login** off cannot remove it. Remove it in the system settings yourself.

## Features

### Feature Availability

| Feature | No Integration | Google Account Integration |
|---|:---:|:---:|
| Keymap / macro / tap-dance / combo / key-override / alt-repeat editing | ✅ | ✅ |
| RGB lighting · QMK settings · Matrix tester | ✅ | ✅ |
| Snapshots & Favorites (local save / load) | ✅ | ✅ |
| Import / Export (`.vil` · `.pipette` · `keymap.c` · PDF) | ✅ | ✅ |
| Offline editing (`.pipette` without a keyboard) | ✅ | ✅ |
| Typing Test & Typing View | ✅ | ✅ |
| Analyze — typing analytics (heatmaps · ergonomics · bigrams · layout comparison · per-app) | ✅ | ✅ |
| MCP Integration — an AI assistant reads the keyboard and typing statistics, and changes the keyboard with your approval (or automatically, if you turn auto-approve on) | ✅ | ✅ |
| Download community language / theme / key-label packs from Hub | ✅ | ✅ |
| Cloud Sync — snapshots / favorites / settings across devices | ❌ | ✅ |
| Download remote-only keyboards on demand | ❌ | ✅ |
| Sync typing analytics across devices | ❌ | ✅ |
| Share keymaps to Hub | ❌ | ✅ (Hub) |
| Share favorites (tap dance · macro · combo · …) to Hub | ❌ | ✅ (Hub) |
| Share typing analytics to Hub | ❌ | ✅ (Hub) |
| Publish your own language / theme / key-label packs | ❌ | ✅ (Hub) |

> **Pipette Hub requires a connected Google account.** Rows marked **(Hub)** need Hub connected (set a Display Name in Settings → Data) in addition to Google sign-in. Cloud Sync also needs a sync encryption password. **Downloading community packs from Hub needs no sign-in at all.**

### Keyboard Configuration

- **Keymap Editor** — Layer-based key assignment with drag & drop, Auto Move, and a searchable keycode palette with Mod Mask/Mod-Tap wrapper modes. Basic tab supports ANSI, ISO, JIS, and List views with International (INT1–5) and Language (LANG1–5) keycode groups. Reorganized key picker tabs (System, Behavior, dedicated Combo/Key Override/Alt Repeat Key tabs) with instant key selection. Keymap change history with undo/redo via toolbar buttons, keyboard shortcuts (Ctrl/Cmd+Z, Ctrl+Y/Ctrl/Cmd+Shift+Z), and popover undo/redo. Key popover includes a layer switching sidebar for quick layer navigation without closing the popover. Drag one key onto another to swap their keycodes. Auto Layer Preview shows a layer while the pointer rests on a layer key or layer number, and can switch to it after a set time. View Matrix sets a custom key order for Auto Move and can overlay the matrix wiring on the keymap
- **Layout Editor** — Physical layout switching via slide-out panel (split backspace, bottom row variants, etc.)
- **Tap Dance** — Multi-tap key behaviors (tap, hold, double-tap, tap+hold, custom tapping term) with inline favorites
- **Combo** — Simultaneous key-press to trigger output keys; inline tile grid with detail editor modal and inline favorites
- **Key Override** — Replace key output when specific modifiers are held; inline tile grid with detail editor modal and inline favorites
- **Alternate Repeat Key** — Context-aware alternate repeat key bindings; inline tile grid with detail editor modal and inline favorites
- **Macro Editor** — Create and record macros with text, tap, hold, release, and delay actions (v1/v2 protocol) with inline favorites
- **RGB Lighting** — QMK Backlight, RGBLight, and VialRGB configuration
- **QMK Settings** — Dynamic firmware settings with boolean/integer fields
- **Matrix Tester** — Real-time key switch verification (20 ms polling)

### Data Management

- **Snapshots** — Save and restore complete keyboard states (keymap, macros, dynamic entries, QMK settings)
- **Favorites** — Inline favorites panel in every editor for saving/loading reusable configurations; not tied to a specific keyboard, so saved entries can be loaded on any compatible keyboard. Per-entry export, bulk import/export supported. Individual favorites can be uploaded to Pipette Hub
- **Data Modal** — Centralized favorite and Hub post management from the device selection screen
- **Export** — Download keymap as `.vil`, `.pipette`, `keymap.c`, PDF keymap cheat sheet, or PDF layout export (key outlines with summary pages for dynamic entries)
- **Import** — Load `.vil` files to restore keyboard state
- **Offline Editing** — Edit `.pipette` files without a physical keyboard connected; uses the embedded keyboard definition for a virtual layout

### Cloud Sync (Google Drive appDataFolder)

Sync your snapshots, favorites, and per-keyboard settings across devices via [Google Drive appDataFolder](https://developers.google.com/workspace/drive/api/guides/appdata).  \
The appDataFolder is **not** regular Google Drive storage — it is a hidden, app-specific folder that only Pipette can access. Your personal Drive files are never touched.

See [Data Guide](https://darakuneko.github.io/pipette-desktop/guide.html#data) for details on what is synced and how your data is protected.

### Pipette Hub

Upload and share your keymaps and favorite configurations on [Pipette Hub](https://pipette-hub-worker.keymaps.workers.dev), a community keymap gallery. Keyboard snapshots, tap dance, macro, combo, key override, and alt repeat key configurations can all be shared.

See [Data Guide](https://darakuneko.github.io/pipette-desktop/guide.html#data) for details on how Hub authentication works.

### Utilities

- **Typing Test** — Built-in typing test with WPM/accuracy tracking, downloadable language packs, and per-keyboard history
- **Typing View** — View-only mode displaying only the keyboard layout in a compact, resizable window with always-on-top support — ideal for overlaying on other applications
- **Multilingual UI** — Multiple languages supported via importable language packs; manage, import, and download packs from Pipette Hub in Settings → Tools → Language Packs
- **Light / Dark / System theme** with importable **Theme Packs** — download community colour schemes from Pipette Hub or author your own `.json` pack
- **Keyboard layout override** (QWERTY, Dvorak, etc.) for correct label display
- **Configurable panel side** (left / right)
- **Auto-lock timer**

## Development

### Prerequisites

- Node.js 24 and pnpm (the version in `package.json`'s `packageManager`)
- Rust (the toolchain in `src-tauri/rust-toolchain.toml`, installed by rustup)
- On Linux, the libraries the app and hidapi build against, e.g. on Ubuntu:

  ```bash
  sudo apt-get install libudev-dev libdbus-1-dev libxkbcommon-x11-dev libfontconfig-dev
  ```

  The Tauri app (see [Architecture](#architecture)) also needs `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev patchelf`.

### Commands

The app is a Cargo workspace in `src-tauri/`:

```bash
cd src-tauri
cargo build -p pipette-mcp                              # the MCP server the app starts beside it
cargo run -p pipette-ui --features dev-tools            # Run the app with the development tools
cargo build --release -p pipette-ui -p pipette-mcp      # Release programs
cargo test --workspace --features pipette-app/dev-tools,pipette-ui/dev-tools
cargo clippy --workspace --all-targets --features pipette-app/dev-tools,pipette-ui/dev-tools -- -D warnings
cargo fmt --all
```

On Linux, `bash scripts/package-appimage.sh` packs the AppImage from a release build made in `src-tauri/target/gpui` (`CARGO_TARGET_DIR`), after `(cd src-tauri && cargo fetch --locked) && pnpm run licenses:third-party` has written the list of third-party licences. The installers for Windows and macOS are made by the release workflow in `.github/workflows/`.

The end-to-end tests (`e2e-gpui/`, Linux only) drive the built app on private X servers and session buses with a virtual keyboard and a temporary data folder, never your own. See [e2e-gpui/README.md](e2e-gpui/README.md) for what they need.

```bash
pnpm install
(cd src-tauri && cargo build -p pipette-mcp)
(cd src-tauri && cargo build -p pipette-ui --features driver,dev-tools)
pnpm test:e2e-gpui
```

Checks of the TypeScript parts (the Tauri app, the scripts and the tests):

```bash
pnpm test           # Vitest
pnpm lint           # ESLint
pnpm typecheck      # TypeScript
pnpm doc:guide      # Rebuild docs/guide.html from the Markdown docs
```

The Tauri app has its own commands: `pnpm dev`, `pnpm build`, `pnpm build:debug` and `pnpm test:e2e` (WebdriverIO through [tauri-driver](https://crates.io/crates/tauri-driver), Linux only, after `pnpm build:debug`).

## Architecture

Pipette is a Rust app whose UI is drawn with [GPUI](https://gpui.rs/).

```
src-tauri/crates/pipette-ui/        The app: windows, views, tray, single instance, updates
src-tauri/crates/pipette-session/   The keyboard connection, edits and undo, unlock, recording
src-tauri/crates/                   The library crates: HID, Vial protocol, virtual keyboard,
                                    stores, cloud sync, Google auth, Drive, Hub, typing
                                    analytics, OS key store, autostart, ...
src-tauri/vendor/                   A patched copy of GPUI's Linux platform crate
src-tauri/src/, src/                The Tauri app (React UI in the OS web view)
```

The tree also holds the Tauri app that Pipette was up to 0.6. It shares the library crates and the data folder. The release workflow builds it only when asked to, as a way back.

USB HID I/O goes through hidapi (`pipette-hid`).

## Data & Privacy

See the [Data Guide](https://darakuneko.github.io/pipette-desktop/guide.html) for a complete guide on what data Pipette stores, how cloud sync works, and the security measures in place for external services.

## Donate

A cup of coffee keeps the commits coming ☕

[Amazon Wishlist](https://www.amazon.co.jp/hz/wishlist/ls/66VQJTRHISQT) | [Ko-fi](https://ko-fi.com/darakuneko)

## Contributing

Contributions are welcome! In particular:

- **Translations** — Create a language pack `.json` (use the built-in English pack as a template — export it from Settings → Tools → Language Packs) and share it on [Pipette Hub](https://pipette-hub-worker.keymaps.workers.dev) or submit a PR.
  See the [Operation Guide](https://darakuneko.github.io/pipette-desktop/guide.html) §6.3 for the pack format and management workflow.
- **Theme packs** — Design a colour theme `.json` and share it on Pipette Hub.
  See the [Theme Pack Authoring Guide](https://darakuneko.github.io/pipette-desktop/guide.html#theme) for the full colour token reference and design tips.
- **Keyboard layout composite labels** — `KeyboardLayoutDef.compositeLabels` in `src/renderer/data/keyboard-layouts.ts`
  lets a layout override the label of an individual composite keycode (e.g. `LALT(KC_L)` → "Cmd L" on macOS).
  Add the full qmkId → display string mapping to the relevant layout. Reviewers must check that the
  same label is not assigned to two different composite qmkIds within one layout (label collision).
- **Bug reports & feature requests** — Open an issue to let us know.

## Acknowledgments

Pipette is built upon the foundation laid by [Vial](https://get.vial.today/) and [Vial GUI](https://github.com/vial-kb/vial-gui).
The VIA/Vial protocol implementation, keyboard definition format, and overall design philosophy originate from these projects.
We are deeply grateful to the Vial team and contributors for making open-source keyboard configuration accessible to everyone.

The Typing Test feature is based on [Monkeytype](https://github.com/monkeytypegame/monkeytype) (GPL-3.0).
Thank you to the Monkeytype team for their excellent open-source typing test.

Typing Test sentence packs are curated from the [Tatoeba Project](https://tatoeba.org) and its contributors.
Most language packs are licensed under [CC BY 2.0 FR](https://creativecommons.org/licenses/by/2.0/fr/); some packs are dedicated to the public domain under [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/).
Thank you to the Tatoeba community for building an open corpus of example sentences.

The Aozora Bunko catalog lets you type public-domain Japanese literature. Catalog metadata (titles, authors)
is derived from the official index of [Aozora Bunko](https://www.aozora.gr.jp/) and provided via Pipette Hub; work texts
are downloaded directly from Aozora Bunko, with Aozora's ruby and editorial annotation markup cleaned during import.
Thank you to the Aozora Bunko volunteers for decades of careful digitization.

The user interface is built with [GPUI](https://gpui.rs/) from the [Zed](https://github.com/zed-industries/zed) project and [gpui-kit](https://gpui-kit.com) (both Apache-2.0). The patched copy of GPUI's Linux platform crate in `src-tauri/vendor/` keeps its [Apache-2.0 license](src-tauri/vendor/gpui_platform_linux/LICENSE-APACHE). The icons are from [Lucide](https://lucide.dev/) (see [LICENSES/lucide.txt](LICENSES/lucide.txt)).

The preview images of the layouts posted to Pipette Hub are drawn with [Liberation Sans](https://github.com/liberationfonts/liberation-fonts),
licensed under the [SIL Open Font License 1.1](LICENSES/liberation-fonts.txt).

The released packages carry `THIRD-PARTY-LICENSES.txt`, which lists the third-party software, fonts and data in them with their copyright notices and license texts.

## License

[GPL-3.0-or-later](LICENSE)
