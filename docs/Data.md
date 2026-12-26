# Data Guide

This document describes what data Pipette stores, where it lives, and how external services are used.

---

## Table of Contents

- [Local Data](#local-data)
  - [App Settings](#app-settings)
  - [Per-Keyboard Settings](#per-keyboard-settings)
  - [Typing Analytics](#typing-analytics)
  - [Snapshots](#snapshots)
  - [Favorites](#favorites)
  - [Key Labels](#key-labels)
  - [UI Language Packs](#ui-language-packs)
  - [Typing Test Language Packs](#typing-test-language-packs)
  - [Logs](#logs)
  - [MCP Integration](#mcp-integration)
  - [Authentication Credentials](#authentication-credentials)
- [Keyboard-Side Data](#keyboard-side-data)
- [Cloud Sync (Google Drive appDataFolder)](#cloud-sync-google-drive-appdatafolder)
  - [How It Works](#how-it-works)
  - [What Is Synced](#what-is-synced)
  - [Security & Privacy](#security--privacy)
  - [Google OAuth Scopes](#google-oauth-scopes)
- [Pipette Hub](#pipette-hub)
  - [What Is It](#what-is-it)
  - [How It Works](#how-it-works-1)
  - [What Is Uploaded](#what-is-uploaded)
  - [Security & Privacy](#security--privacy-1)
- [Export Formats](#export-formats)
- [Reset Operations](#reset-operations)

---

## Local Data

All local data is stored under the OS user data directory — the same directory Pipette 0.4 used, so an update from 0.4 keeps your data where it is:

| OS | Path |
|----|------|
| Linux | `~/.config/pipette-desktop/` (`$XDG_CONFIG_HOME/pipette-desktop/` when that is set) |
| macOS | `~/Library/Application Support/pipette-desktop/` |
| Windows | `%APPDATA%/pipette-desktop/` |

A debug build, a build with the development tools, and a release build started from inside its Cargo target directory (`pnpm dev`, `pnpm build:debug`, or a `.app` bundle or `pipette.exe` still under `src-tauri/target`) use `app.pipette.desktop/` in the same place instead, so they never open the data of the installed Pipette, and they do not take updates from the releases. A release build started from anywhere else counts as an installed Pipette, even when you built it from source: on Linux any executable outside the target directory and every AppImage, on macOS an app bundle (`.app`), on Windows the `pipette.exe` the installer put next to its `uninstall.exe`. Such a build uses `pipette-desktop/`. Uninstalling Pipette does not delete this directory (on Windows, the uninstaller's option to delete app data removes only the `app.pipette.desktop` data, not `pipette-desktop`).

### App Settings

General preferences that apply across all keyboards.

| Item | Description |
|------|-------------|
| Theme | Light, Dark, or System |
| Language | Active UI language pack (built-in English or any imported pack) |
| Auto-lock timer | 10 - 60 minutes |
| Default keyboard layout | QWERTY, Dvorak, etc. |
| Default auto-advance | Move to next key after assignment |
| Default layer panel open | Initial state of the layer list panel for new keyboards |
| Default basic view type | Default Basic tab view (ANSI / ISO / JIS / List) |
| Default split key mode | Default split-key display mode (split or flat) |
| Default quick select | Default quick-select mode for the keycode popover |
| Max keymap history | Maximum number of keymap changes kept in edit history |
| Auto sync | Enable/disable cloud sync |
| Hub enabled | Enable/disable Pipette Hub integration |
| Window position & size | Restored on next launch |
| Typing recording consent | Whether the typing-analytics recording consent dialog has been accepted (gates the REC tab Start button) |
| Typing-view heatmap window | Window length (minutes) for the typing-view real-time heatmap overlay |
| Monitor App enabled | Whether to capture the active application name during typing-analytics recording. Required for the App filter and By App tab in Analyze |
| Debug Mode | Whether the app writes its log files (see [Logs](#logs)) |
| MCP Integration | Whether MCP clients can connect (see [MCP Integration](#mcp-integration)) |
| MCP auto-approve | Whether changes from MCP clients are written without asking, and whether the approval window offers it |

### Per-Keyboard Settings

Settings tied to a specific keyboard, identified by its unique ID.

| Item | Description |
|------|-------------|
| Keyboard layout override | Display labels using a specific layout |
| Auto-advance | Per-keyboard override |
| Layer names | Custom names for each layer (Pipette-only; not written to firmware or visible in other apps) |
| Layer panel open | Whether the layer list panel is expanded |
| Basic view type | Basic tab view (ANSI / ISO / JIS / List) |
| Split key mode | How split-key tiles are displayed (split or flat) |
| Quick select | Quick-select mode for the keycode popover |
| Keymap scale | Keymap zoom level |
| View matrix | Custom key positions for the Auto Move advance order (sparse — only overridden keys; others follow the physical matrix) |
| View mode | Last active view (Editor / Typing Test / Typing View) — auto-restored on reconnect |
| Typing test history | WPM/accuracy records (up to 500 entries) |
| Typing test config | Mode, word count, and other test preferences |
| Typing test language | Selected language pack |
| Typing view preferences | Compact window size and always-on-top setting |
| Record enabled | User-chosen state of the REC toggle in the typing view; recording is gated additionally on Typing View being open |
| Typing view menu tab | Last active menu pane tab in Typing View (Window / REC) |
| Typing sync span | How many days of typing-analytics history to sync (per-device JSONL) |
| Analyze finger assignments | Manual `row,col → finger` overrides for the Ergonomics tab |
| Analyze goal | Daily keystroke goal, target consecutive days, and goal-edit history for the Streak / Goal cards |
| Analyze filters | Per-tab filter state (device scope, app scope, view modes, ranking limits, snapshot selection) for the Analyze dashboard |
| Analyze compare filters | Same shape as Analyze filters, bound to the secondary pane in the Analyze split-view |

The settings file for a keyboard is created the first time you change one of these settings; until then the defaults are used in memory only, so a keyboard you merely connect never overwrites settings saved for it on another device.

### Typing Analytics

Per-keyboard typing history that feeds the Analyze page (see OPERATION-GUIDE §1.4). Two sources feed the same stream: typing tests run in the editor are always recorded (each keystroke tagged with the test material and run id), while ambient typing is recorded only while you are in Typing View with the REC toggle set to Start — the REC toggle gates the Typing View stream only, not typing tests.

| Item | Description |
|------|-------------|
| Keystroke events | Per-keystroke records aggregated into minute buckets |
| Minute stats | WPM, Backspace %, interval percentiles, and other per-minute summaries |
| Matrix activity | Per-cell press counts with the active layer at the time |
| Sessions | Start / end markers for each typing session |
| Keymap snapshots | Point-in-time keymap captures used to resolve heatmap positions and layer-op targets |
| App tag | Active application name attached to each minute when Monitor App is on. Minutes that observed only one app carry that name; minutes that observed multiple apps are tagged as unknown; minutes captured while Monitor App was off are not tagged. Powers the App filter and the By App tab in Analyze |

**What is synced, what is local cache**

| Storage | Path (under user data directory) | Scope |
|---------|-----------------------------------|-------|
| Per-device typing log (master) | `sync/keyboards/{uid}/devices/{machineHash}/{YYYY-MM-DD}.jsonl` | **Synced** across your signed-in devices |
| Deleted ranges of a device | `sync/keyboards/{uid}/devices/{machineHash}/deleted-ranges.json` | **Synced** — the time ranges deleted from that device's data, under Data › Sync › Typing on another device or with Delete All under Data › Local › Typing on the device itself; other devices hide those ranges, and the device that recorded the data removes them from its own log when it syncs |
| Applied deleted ranges | `sync/keyboards/{uid}/devices/{machineHash}/deleted-ranges-applied.json` (this device's own directory) | Local only — which deleted ranges this device has already removed from its own log |
| Keymap snapshots (master) | `typing-analytics/keymaps/{uid}/{machineHash}/*.json` | Local only (per machine) |
| Query cache (SQLite) | `local/typing-analytics.db` | Local only — rebuilt from the JSONL master when missing or stale |

The JSONL master is the source of truth and survives cache rebuilds. When the app can't find the SQLite cache (first launch on a new machine, file corruption, schema upgrade), it replays the JSONL log to rebuild it; no data is lost.

**Layer names in the chart** come from Per-Keyboard Settings above, not from typing analytics — renaming a layer in the layer panel updates the axis label in Analyze the next time you open it.

### Snapshots

Complete point-in-time captures of a keyboard's state. Each snapshot contains:

| Item | Description |
|------|-------------|
| Keymap | All layers, all keys |
| Encoder mappings | Clockwise/counter-clockwise assignments per layer |
| Layout options | Physical layout selections |
| Macros | All macro definitions |
| Tap Dance entries | All tap dance configurations |
| Combos | All combo definitions |
| Key Overrides | All key override rules |
| Alternate Repeat Keys | All alt repeat key mappings |
| QMK Settings | All firmware settings |
| Layer names | Custom layer names |
| Keyboard definition | Physical key layout and matrix info (v2+) |

Snapshots are created manually via "Save Current State" and stored as `.pipette` files. They can be restored to the keyboard or exported as `.vil` files.

The `.pipette` format has two versions:
- **v1** (legacy): No `version` field, no keyboard definition embedded.
- **v2** (current): Includes `version: 2` and embeds the `KeyboardDefinition` (physical key layout, matrix dimensions) so the snapshot can render a virtual keyboard without a physical device connected.

Legacy v1 files are automatically migrated to v2 when loaded with a connected device.

### Favorites

Reusable configurations that work across any keyboard. Individual entries can be uploaded to Pipette Hub.

| Type | Description |
|------|-------------|
| Tap Dance | Saved tap dance entry |
| Macro | Saved macro sequence |
| Combo | Saved combo definition |
| Key Override | Saved key override rule |
| Alternate Repeat Key | Saved alt repeat key mapping |

Each favorite entry may have an associated `hubPostId` if it has been uploaded to Hub. Renaming a Hub-uploaded favorite also updates its title on Hub.

### Key Labels

Maps QMK keycode ids to keycap legends used by the Keymap Editor, the Keycodes Overlay Panel, the Settings → Defaults dropdown, and the Layout Comparison view. QWERTY ships built-in; every other label set (Dvorak, Colemak, French, Brazilian, …) is downloaded from Pipette Hub or imported as a `.json` file. The store is shared across keyboards (it survives Reset Keyboard Data) and syncs entry-by-entry across machines.

A Key Label `.json` is a small JSON object:

```json
{
  "name": "Brazilian (QWERTY)",
  "map": { "KC_2": "2\n@", "KC_QUOT": "ç", "KC_GRAVE": "KC_LALT" },
  "compositeLabels": { "LSFT(KC_2)": "@", "LALT(KC_L)": "KC_LALT" }
}
```

| Field | Required | Purpose |
|------|:--:|---------|
| `name` | Yes | Display name and uniqueness key for overwrite-on-import |
| `map` | Yes | `QMK keycode id → label string`. Lines are split on `\n` to control the cap layout (1 = centred, 2 = stacked, 3 = three slices, 4 = 2 × 2 quadrants). Empty parts leave a slot blank |
| `compositeLabels` | No | Overrides for composite keycodes (e.g. `LT(0,KC_A)`, `LSFT(KC_2)`). Composite caps render the inner key in an inset rectangle, so only the first two `\n` parts of the outer label are honoured |

Values may also be plain QMK keycode ids (e.g. `"LALT(KC_L)": "KC_LALT"`). The editor runs the value through `keycodeLabel()` before display, so a keycode-id value resolves to that keycode's canonical legend automatically.

See `docs/OPERATION-GUIDE.md` §6.2 for the full authoring guide and the modal walkthrough.

### UI Language Packs

Translation packs that localise the entire Pipette UI. English is built-in; additional languages (e.g. Japanese) are imported from a `.json` file or downloaded from Pipette Hub. Managed in Settings → Tools → Language Packs (see `OPERATION-GUIDE.md` §6.3).

Installed packs sync across devices via Cloud Sync. The active language selection is stored in App Settings (not synced).

### Typing Test Language Packs

Word lists downloaded from the server for the typing test. Can be managed (download / delete) from the typing test language selector.

### Logs

Rotating log files for troubleshooting (`logs/pipette-0.log` to `logs/pipette-4.log`, rotated at 5 MB). They are written only while **Debug Mode** is ON (Settings › Tools, default OFF; see the [Operation Guide](OPERATION-GUIDE.md#66-launch-at-login--stay-in-system-tray--debug-mode)); while it is ON, the folder they are written to is shown under the toggle. Turning it ON starts writing right away, without a restart; turning it OFF deletes every log file, and while it is OFF nothing is recorded, a crash included. They record what happened around connecting a keyboard, syncing, updating, and so on. When you report a problem you can turn Debug Mode ON, reproduce the problem, and attach the log to your report yourself, and the developer uses it to find the cause. Pipette itself only writes, rotates, and deletes them: it does not read them for anything else, and sharing them is always your choice. Lines can include file paths, keyboard IDs, and HID device IDs (USB vendor ID and product ID); your home folder in a path is written as `~` where possible (for example `~/.config/pipette-desktop`). Check the lines for personal information before you share them. Reset Local Data with App Settings selected turns Debug Mode OFF and deletes them.

The log files stay on this computer: they are not synced to Cloud Sync, and Pipette does not send them to Pipette Hub or anywhere else. Keystrokes, keymap contents, passwords, and tokens are not written to them. The one exception is the `VIAL_DEBUG_HID` environment variable: when you set it for troubleshooting while Debug Mode is ON, every HID report sent to and received from the keyboard (keymap contents included) is written to the log.

### MCP Integration

Files for the MCP integration (Settings › Tools › **MCP Integration**, see the [Operation Guide](OPERATION-GUIDE.md#68-mcp-integration)), in `mcp/` (on Linux and macOS readable by your user only). None of them is synced.

| Item | Description |
|------|-------------|
| `mcp/token` | A random key that Pipette's MCP command (`pipette-mcp`) presents when it connects. Written each time the integration starts and deleted when it stops or Pipette quits |
| `mcp/pipette.sock` | The socket MCP clients connect through (Linux and macOS; Windows uses a named pipe instead). Exists only while the integration is ON |
| `mcp/backups/{uid}/` | The keyboard's state saved before each MCP change to it, the last 10 per keyboard (older ones are deleted). Only on this PC; not your snapshots. Turning the integration OFF keeps them; Reset Keyboard Data (that keyboard) and Reset Local Data with keyboard data selected delete them. Lighting changes are not backed up |

On Linux, **Install Command** for the AppImage copies `pipette-mcp` to `~/.local/bin/pipette-mcp`, outside the data folder; Pipette never deletes it, and no reset removes it.

### Authentication Credentials

OAuth tokens and the sync password are stored encrypted (AES-256-GCM) in `local/auth/`, with a key kept in the OS key store (Keychain on macOS, Credential Manager on Windows, Secret Service on Linux). They are never stored in plain text. The name of the key's entry in the key store is recorded in `local/auth/key-account` (not a secret), so moving or copying the data folder keeps the sign-in and the sync password once this version has opened that folder at least once; a folder moved before that needs a new sign-in. Copies share the same key, so running Reset Local Data with App Settings selected in one copy means the other copy needs a new sign-in too (no data is lost). A new data folder created at the old path of a moved folder shares that folder's key the same way, so Reset in either one means the other needs a new sign-in. Using an older version in a moved folder also needs a new sign-in. On Linux the key store needs a running, unlocked keyring service (for example GNOME Keyring or KWallet). The sign-in files Pipette 0.4 saved (`local/auth/*.enc`) are not read, so after an update from 0.4 you sign in to Google and enter the sync password again. At each startup Pipette deletes them in the background, together with other files older versions left in the data folder (such as the 0.4 browser cache). It skips this while Pipette 0.4 is running with the same data folder.

Changes not yet sent to Cloud Sync are listed by sync unit name in `local/sync-pending.json`, together with the opaque ID of the Google account they were made under (the `sub` claim of Google's sign-in token — not your email address), so they are never sent to a different account. Only this list of unsent changes is kept per account: your local data itself is shared, so a manual sync or background sync sends it to whichever account is signed in. This file is not synced.

While a sync password change is in progress, the old and new sync passwords are also kept on this machine (encrypted the same way, in `local/auth/tauri-sync-password-change-keys.bin`) together with a non-secret progress file (`local/auth/sync-password-change.json`: direction, step, and the identity of its Google Drive lock). Both are deleted when the change finishes, is reverted, or is abandoned. They are never synced.

---

## Keyboard-Side Data

The following data is stored in the keyboard's own memory (EEPROM / dynamic RAM). This data persists even if Pipette is uninstalled — it is erased only by a keyboard factory reset.

- Keymap (all layers)
- Encoder mappings
- Layout options
- Macro buffer
- Tap Dance, Combo, Key Override, Alternate Repeat Key entries
- QMK Settings values
- Lighting configuration (backlight, RGB)
- Lock/unlock state

Pipette reads and writes this data via USB HID using the VIA/Vial protocol. Changes are applied directly to the keyboard when you edit them.

---

## Cloud Sync (Google Drive appDataFolder)

### How It Works

Pipette uses [Google Drive **appDataFolder**](https://developers.google.com/workspace/drive/api/guides/appdata) to sync your data across devices. The appDataFolder is **not** regular Google Drive storage — it is a hidden, app-specific folder that only the app which created it (identified by its OAuth client ID) can access. Its contents are invisible to the user and to other Google Drive applications.

- Sync is **opt-in** — you must sign in with Google and set a sync password to enable it
- Synced data is **end-to-end encrypted** before upload (AES-256-GCM with a key derived from your sync password via PBKDF2)
- Sync happens automatically when changes are detected (with a 10-second debounce) and via periodic polling (every 3 minutes). With Auto Sync on, polling starts when the app launches — even with no keyboard connected — and its first check runs about 15 seconds after launch
- Pending changes are flushed on app exit. Quitting waits for a sync that is already running to finish first, for up to 30 seconds. Changes made while Auto Sync is off or before you sign in / set the sync password are kept and sent once Auto Sync is on and the credentials are ready. Changes not yet sent when the app exits (including after a crash) are kept on this machine and sent after the next launch. Changes made while signed in to one Google account are never sent to a different account; they wait until you sign in to that account again
- **Selective sync scope**: Not all keyboards' data is downloaded at once. On device connection, favorites are downloaded first, then the connected keyboard's snapshots and settings are downloaded (in full) once its UID is confirmed. Keyboards you have never connected on this machine are left undownloaded; their data is fetched on demand when you open them from the **Data** modal's Sync section. Manual sync (**Sync**) and background polling keep the currently connected keyboard and favorites in sync — other keyboards' data is never pulled down automatically
- **Open screens follow along**: when a sync brings in another device's change, lists that are open (saved keymaps, favorites, Analyze conditions, Key Labels, Typing Test texts — including the text a new run uses — the Data modal's keyboards) update in place, without clearing a name you are typing or a pending delete confirmation. The connected keyboard's settings (layer names, display options, typing test options, …) are re-read the same way, except the current view mode, a paused typing test, the Typing View window size, and the **Record** toggle; changes to the typing test's mode, length and language wait until you leave the typing test, and the key picker tab order waits while you are reordering tabs. The Analyze view follows the keyboard it shows the same way (conditions, finger assignments, goal settings, layer names, typing test results), keeping a goal you are still editing; the key picker follows the zoom of a keyboard loaded into it
- **When two devices change the same item**: each saved item (snapshots, favorites, Analyze conditions, Key Labels, Typing Test texts, language and theme packs) keeps separate times for its content, its name and its Hub link (and, for language packs, whether it is enabled), and each part is resolved on its own: renaming an item on one device and editing its content on another keeps both changes. When the same part changes on two devices, the later change wins. Deleting an item wins over renames and Hub link changes made on other devices, and over content edits made before the delete; saving it again on purpose — downloading it from Pipette Hub again, importing a file with the same name, or updating a saved keymap — brings it back. The automatic startup update of Hub-linked language packs never brings a deleted pack back. The order of items in a list is kept per device and is not synced
- **Duplicate copies**: Google Drive does not keep file names unique, so two devices creating the same file at once can leave two copies. Sync always uses the newest copy; background sync renames the other copies to trash names (still encrypted, still in the appDataFolder) instead of deleting them. A trash copy is deleted 30 days after the rename while a current copy exists, and the newest trash copy is put back automatically when no current copy is left. The Data modal's **Sync › Trash** lists them with Restore and Delete (this device's own typing days can only be deleted: they are uploaded again from this device's local data)
- **Lightweight keyboard name index**: A small synced index (UID → keyboard name) is kept so that remote-only keyboards can be shown by name in the Data modal before their full data is ever downloaded. The index holds only UIDs and keyboard names — no keymap, macro, or setting data

### What Is Synced

| Data | Sync Unit |
|------|-----------|
| Snapshots | Per keyboard |
| Per-keyboard settings | Per keyboard |
| Favorites | Per type (tap dance, macro, etc.) |
| UI Language Packs | Per pack (index + body) |
| Keyboard name index (UID → name) | Single shared index |

App settings (theme, language, window state, etc.) are **not** synced.

### Security & Privacy

| Concern | How it's addressed |
|---------|--------------------|
| **What permissions does Pipette request?** | The only Drive-related scope is `drive.appdata`, which allows access exclusively to Pipette's own Application Data folder. Additionally, `openid`, `email`, and `profile` are requested for identity verification (see scope table below). |
| **Can Pipette access my Google Drive files?** | **No.** The `drive.appdata` scope grants access exclusively to a hidden folder created by Pipette. It cannot list, read, modify, or delete any of your personal files, documents, photos, or other Drive content. |
| **Can other apps see Pipette's data?** | **No.** The Application Data folder is invisible to the user and to other applications. Only the app that created it (identified by its OAuth client ID) can access it. |
| **Is my data encrypted?** | **Yes.** All data is encrypted with AES-256-GCM using a key derived from your sync password (PBKDF2, 600,000 iterations) before it leaves your device. Google stores only encrypted blobs. |
| **Can Pipette's developers read my synced data?** | **No.** Encryption happens on your device with your password. Without your sync password, the encrypted data is unreadable. |
| **What happens if I sign out?** | Local data is preserved. Cloud data remains in Google Drive appDataFolder but is no longer synced. You can sign back in to resume syncing. |
| **How do I delete all cloud data?** | Use the Data modal (☰ menu) — **Sync › Keyboards** → select a keyboard → **Delete All** removes that keyboard's cloud copy; **Sync › Cloud Data** resets Favorites, Language Packs, Theme Packs, Key Labels, and imported Typing Test Texts, each with its own two-step-confirm **Reset** row. Resetting a Cloud Data target only removes its Google Drive copy — a surviving local store re-uploads it on the next sync (the same behavior Favorites already has), so pair a Cloud Data reset with the matching local deletion if you want the data gone for good. The keyboard name index (`meta_keyboard-names.enc`) and password check (`password-check.enc`) are retained; deletions are propagated to other signed-in devices via tombstone entries in the name index (garbage-collected after 30 days). |
| **What is stored on Google?** | Encrypted files named by sync unit (e.g., `keyboards_{uid}_snapshots.enc`, `favorites_tapDance.enc`, `meta_keyboard-names.enc`, `password-check.enc`). File names contain keyboard UIDs but no personal information. While a sync password change is in progress, an unencrypted lock file `password-change-lock.json` also exists; it holds only a random lock id, an anonymized machine hash, and the start time, and is deleted when the change finishes. Unencrypted marker files `sync-format-v{n}.json` also exist: each holds only the number of the sync format a Pipette version uses (no personal data), and is written before that version syncs so that a newer format stops older versions from syncing. A lower-numbered marker is removed once a newer one is visible. |
| **How does authentication work?** | Standard Google OAuth 2.0 with PKCE (Proof Key for Code Exchange) via a local loopback redirect. No passwords are sent to any third-party server. |
| **What happens if I change my password?** | All synced files are re-encrypted with the new password. No data is deleted — files are decrypted and re-encrypted in place. While the change runs, a lock on Google Drive pauses sync on every machine; an interrupted change can be continued, reverted, or abandoned later. Afterwards the other machines report that the sync password does not match; enter the new password there with **Re-enter Password** (it is checked against Google Drive before it is saved, and the old one is kept if it fails). See `OPERATION-GUIDE.md` §6.1. |
| **What are undecryptable files?** | Files that cannot be decrypted with your current sync password or are otherwise unreadable (e.g., leftover from a previous password). |

### Google OAuth Scopes

| Scope | Purpose |
|-------|---------|
| `drive.appdata` | Read/write Pipette's own Application Data folder |
| `openid` | Verify user identity |
| `email` | Display signed-in email address |
| `profile` | Display user name |

---

## Pipette Hub

### What Is It

[Pipette Hub](https://pipette-hub-worker.keymaps.workers.dev) is a community keymap gallery where you can share your keyboard configurations.

### How It Works

- Uploading requires signing in with the same Google account used for sync
- Pipette sends your Google `id_token` to the Hub server, which verifies it against Google's public keys and issues a short-lived Hub session token
- **Keyboard snapshot uploads** include: keymap data (`.vil` and `.pipette` formats), a `keymap.c` export, a PDF cheat sheet, and a thumbnail screenshot
- **Favorite entry uploads** include: the favorite configuration as a JSON file (Pipette's favorite export format with QMK keycode names)

### What Is Uploaded

**Keyboard Snapshots:**

| Item | Description |
|------|-------------|
| Title | User-provided post title |
| Keyboard name | Name of the keyboard |
| `.vil` file | Keymap in VIL format |
| `.pipette` file | Keymap in Pipette format |
| `keymap.c` | QMK-compatible C source |
| PDF | Printable keymap cheat sheet |
| Thumbnail | Screenshot of the current keymap view |

**Favorite Entries (Tap Dance, Macro, Combo, Key Override, Alt Repeat Key):**

| Item | Description |
|------|-------------|
| Title | Favorite entry label |
| Post type | Entry type (`td`, `macro`, `combo`, `ko`, `ark`) |
| JSON file | Favorite configuration in Pipette export format (with QMK keycode names) |

### Security & Privacy

| Concern | How it's addressed |
|---------|--------------------|
| **What permissions does Hub require?** | No additional permissions beyond the Google sign-in already used for sync. Hub authenticates using the same Google `id_token`. |
| **Can Hub access my Google Drive or other data?** | **No.** Hub only receives and verifies your Google `id_token` to confirm your identity. It does not request any Google API scopes and cannot access any of your Google data. |
| **Who can upload and delete posts?** | Only the authenticated owner. Pipette is the official client for uploading and deleting posts, and all actions require a valid Hub session token tied to your Google account. |
| **Can I delete my uploads?** | **Yes.** You can delete your own posts from within Pipette. |
| **Where is Hub data stored?** | On Cloudflare infrastructure (Workers, D1 database, R2 storage). |
| **Is the Hub server open source?** | The Hub server is a separate project. Pipette's source code (this repository) is fully open — you can verify exactly what data is sent. |

---

## Export Formats

Pipette can export keymap data in several formats. These are local file downloads and do not involve any network requests.

| Format | Extension | Description |
|--------|-----------|-------------|
| VIL | `.vil` | Complete keyboard state (compatible with Vial GUI) |
| Pipette | `.pipette` | Pipette's snapshot format (includes layer names) |
| keymap.c | `.c` | QMK-compatible C source code |
| PDF (Keymap) | `.pdf` | Printable keymap cheat sheet |
| PDF (Layout) | `.pdf` | Layout export with key outlines and summary pages for dynamic entries |

---

## Reset Operations

| Operation | Snapshots | Settings | Favorites | Cloud Data | Hub Posts | App Settings |
|-----------|:---------:|:--------:|:---------:|:----------:|:--------:|:------------:|
| Reset Keyboard Data | Deleted | Deleted | - | Deleted for that keyboard | - | - |
| Reset Local Data | Selected targets deleted | Selected targets deleted | Selected targets deleted | - | - | Selected targets reset to defaults (log files deleted) |
| Reset Sync Data | - | - | - | Selected targets deleted | - | - |
| Change Password | - | - | - | All files re-encrypted (duplicate copies moved to Trash first) | - | - |
| Sign Out | - | - | - | - | - | - |
| Export/Import Local Data | Included | Included | Included | - | - | - |

> **Note**: Reset Local Data allows you to select individual targets — keyboard data, favorites, and app settings can each be reset independently.

> **Note**: Reset Keyboard Data also deletes that keyboard's MCP backups (`mcp/backups/{uid}/`), and Reset Local Data with keyboard data selected deletes every keyboard's. Reset Local Data with App Settings selected turns MCP Integration OFF, which deletes `mcp/token` and the socket.
>
> **Note**: While a password-change lock is on Google Drive or this machine has an unfinished sync password change, Reset Sync Data is refused with an error, and so is Reset Keyboard Data. If the lock can't be checked (for example while offline), Reset Keyboard Data still resets the local data and skips the Google Drive delete. While Google Drive needs a newer Pipette (a `sync-format-v{n}.json` marker newer than this version supports, see `OPERATION-GUIDE.md` §6.1), Reset Sync Data is refused and Reset Keyboard Data resets the local data and skips the Google Drive delete. While a password change is actually running on this machine (a sync is in progress), Reset Local Data is refused whatever is selected; otherwise it is refused only when App Settings is selected and this machine has an unfinished change, because App Settings include the change's saved state.
>
> **Note**: A reset never overlaps a sync: while a sync is running (for a reset that removes keyboard data, this includes the Analyze view's analytics sync of those keyboards), the reset is refused with an error and can be retried once the sync finishes, and a sync requested during a reset runs once the reset finishes (the Analyze view's analytics sync of a keyboard being reset is skipped and runs again the next time the view opens).

> **Note**: Reset Sync Data's targets are not tied to one keyboard: keyboard data, Favorites, Language Packs, Theme Packs, Key Labels, and imported Typing Test Texts can each be reset independently, deleting only that target's copy on Google Drive (local copies on this device are untouched). Per-keyboard remote deletion lives in the Data modal's **Sync › Keyboards** list; the remaining global targets live in **Sync › Cloud Data** — both surface only the targets that actually exist on the remote and require a two-step confirmation before deleting. A reset also deletes the Trash copies of what it removes, so they are not put back afterwards.
>
> **Note**: Reset Keyboard Data also removes that keyboard's typing analytics: the active recording session is flushed and closed, the keyboard's rows are tombstoned in the SQLite query cache, and its JSONL master files are unlinked — so the keyboard disappears from the Analyze view immediately instead of lingering in the stale cache.
>
> **Note**: Reset Local Data and Reset Sync Data do not delete the local keyboard name index (`sync/meta/keyboard-names.json`) or the remote index file (`meta_keyboard-names.enc`). Reset Keyboard Data and Reset Sync Data mark the affected UIDs as deleted in the index (tombstone, 30-day TTL) so other signed-in devices see the removal; the index file itself is retained. Reconnecting the physical keyboard revives a tombstoned name: on connect the entry is restored from the USB product name (and propagates via the index merge), while a name the user set on an active entry is never overwritten.
