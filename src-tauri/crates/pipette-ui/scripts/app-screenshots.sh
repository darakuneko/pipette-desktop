#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-2.0-or-later
#
# Runs the app on the virtual keyboard under a virtual X server, clicks
# through it with gpui-kit's driver and saves screenshots: the device list,
# the connected keymap, another layer, a renamed layer, two keys swapped by
# dragging, the undo, a keycode picked for a key, the picker's Keyboard tab,
# the key popover, a layer preview, the Menu's Save tab with a saved layout,
# its settings with the preview's dialog and the View Matrix, the entry dialog,
# the unlock dialog, QMK settings, lighting, the dark theme, and a quit. Then,
# on the keyboards of examples/scenes: a dummy keyboard with layout options,
# the warning of an old firmware, the error of a keyboard that cannot be
# opened, the connecting view, the Key Tester, the report of a keyboard left
# partly written, the windows of the installed packs, the notice of a label
# that is not installed, what damaged lists are told with and, on a Hub in
# memory, the account and the pack windows' Hub side.
#
#   app-screenshots.sh [output directory]
#
# Needs Xvfb, python3 and ImageMagick's import. The display is the first free one from :90, or
# APP_DISPLAY (a number from 90). Nothing is ever opened on the desktop's own
# display: the Wayland variables and DISPLAY are removed first, since GPUI
# prefers Wayland over an X display. The data directory is a temporary one,
# the keyboard is the virtual one, and the app reaches no desktop key store.
#
# CARGO builds (default cargo); RUN, when set, is put before the program.
set -euo pipefail

unset WAYLAND_DISPLAY WAYLAND_SOCKET DISPLAY
export XDG_SESSION_TYPE=x11 GDK_BACKEND=x11 GSETTINGS_BACKEND=memory

crate="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
workspace="$(cd "$crate/../.." && pwd)"
target="${CARGO_TARGET_DIR:-$workspace/target/port-pipette-ui}"
out="${1:-$target/app}"
mkdir -p "$out"

free() {
  [[ ! -e "/tmp/.X11-unix/X$1" && ! -e "/tmp/.X$1-lock" ]]
}

number="${APP_DISPLAY:-}"
number="${number#:}"
if [[ -z "$number" ]]; then
  for candidate in $(seq 90 199); do
    if free "$candidate"; then
      number="$candidate"
      break
    fi
  done
fi
if [[ ! "$number" =~ ^[0-9]+$ ]] || ((10#$number < 90)); then
  echo "refusing to run on display :$number (use a free one from :90)" >&2
  exit 1
fi
if ! free "$number"; then
  echo "display :$number is in use" >&2
  exit 1
fi

(cd "$workspace" && ${CARGO:-cargo} build -p pipette-ui --features driver --target-dir "$target")
(cd "$workspace" && ${CARGO:-cargo} build -p pipette-ui --example scenes --features driver --target-dir "$target")
# Names of their own, so that a later build does not swap the programs out.
program="$target/debug/pipette-ui-screenshots"
ln -f "$target/debug/pipette" "$program"
scenes="$target/debug/pipette-ui-scenes"
ln -f "$target/debug/examples/scenes" "$scenes"

data="$(mktemp -d)"
socket="$data/driver.sock"
pid_file="$data/app.pid"
# Writes its process id and becomes the program, for RUN to start. A file, since
# RUN may expand "$" in its arguments.
cat >"$data/launch.sh" <<'SH'
echo "$$" >"$1" && exec "$2"
SH
Xvfb ":$number" -screen 0 1440x1024x24 -nolisten tcp >"$out/xvfb.log" 2>&1 &
xvfb=$!
app=""
cleanup() {
  if [[ -n "$app" ]]; then
    if [[ -s "$pid_file" ]]; then kill -KILL "$(<"$pid_file")" 2>/dev/null || true; fi
    kill "$app" 2>/dev/null || true
  fi
  kill "$xvfb" 2>/dev/null || true
  wait 2>/dev/null || true
  rm -rf "$data" "$program" "$scenes"
}
trap cleanup EXIT

for _ in $(seq 50); do
  [[ -e "/tmp/.X11-unix/X$number" ]] && break
  sleep 0.1
done
sleep 0.5
if ! kill -0 "$xvfb" 2>/dev/null; then
  echo "Xvfb did not start; see $out/xvfb.log" >&2
  exit 1
fi

# Sends one command to the driver and prints its reply; a failed command ends
# the script.
drive() {
  python3 -I - "$socket" "$1" <<'PY'
import json, socket, sys

path, command = sys.argv[1], sys.argv[2]
client = socket.socket(socket.AF_UNIX)
client.settimeout(30)
client.connect(path)
client.sendall((command + "\n").encode())
reply = b""
while not reply.endswith(b"\n"):
    chunk = client.recv(65536)
    if not chunk:
        break
    reply += chunk
print(reply.decode().strip())
if not json.loads(reply).get("ok"):
    sys.stderr.write(f"{command}: {reply.decode()}\n")
    sys.exit(1)
PY
}

# Waits until an element with the id is shown.
await() {
  for _ in $(seq 100); do
    if drive "find id:$1" 2>/dev/null | grep -q '"x"'; then
      return
    fi
    sleep 0.1
  done
  echo "no element $1" >&2
  exit 1
}

# The centre of the keymap key (row, column) of the virtual keyboard.
key() {
  drive "find id:keymap-keyboard" | python3 -I -c '
import json, sys

row, column = int(sys.argv[1]), int(sys.argv[2])
board = json.load(sys.stdin)["elements"][0]["bounds"]
x, y = board["x"], board["y"]
print(f"{x + 29 + 54 * column} {y + 29 + 54 * row}")
' "$1" "$2"
}

# Clicks the switch at the right end of the row with the id.
switch() {
  drive "click $(drive "find id:$1" | python3 -I -c '
import json, sys

row = json.load(sys.stdin)["elements"][0]["bounds"]
print(row["x"] + row["width"] - 34, row["y"] + row["height"] / 2)
')" >/dev/null
}

shot() {
  drive "wait 800" >/dev/null
  import -display ":$number" -window root "$out/$1.png"
  echo "$out/$1.png"
}

# The program (or the one given), with the keyboard in memory and no desktop
# key store. PIPETTE_SCENE picks a scene of examples/scenes.
start() {
  rm -f "$socket" "$pid_file"
  ${RUN:-} env DISPLAY=":$number" PIPETTE_USER_DATA_DIR="$data" PIPETTE_VIRTUAL_DEVICE=only PIPETTE_E2E=1 \
    DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent GPUI_KIT_DRIVER="socket:$socket" \
    GPUI_KIT_DRIVER_SIZE=1440x1024 \
    PIPETTE_SCENE="${PIPETTE_SCENE:-}" sh "$data/launch.sh" "$pid_file" "${1:-$program}" >>"$out/app.log" 2>&1 &
  app=$!
  # RUN may wait for its turn before it starts the program.
  for _ in $(seq 6000); do
    [[ -S "$socket" ]] && return
    kill -0 "$app" 2>/dev/null || break
    sleep 0.1
  done
  echo "the app did not start; see $out/app.log" >&2
  exit 1
}

# SIGTERM runs the quit sequence; waits for the process to end.
quit() {
  local pid
  pid="$(<"$pid_file")"
  kill -TERM "$pid"
  for _ in $(seq 400); do
    if ! kill -0 "$pid" 2>/dev/null; then
      wait "$app"
      app=""
      return
    fi
    sleep 0.1
  done
  echo "the app did not quit" >&2
  exit 1
}

: >"$out/app.log"
start
await device-button-0
shot 01-device-selection
drive "click id:device-button-0" >/dev/null
await primary-pane
await status-bar
shot 02-keymap

drive "click id:layer-num-1" >/dev/null
shot 03-layer-1
drive "click id:layer-name-1" >/dev/null
drive "type Nav" >/dev/null
drive "key enter" >/dev/null
shot 04-renamed
drive "click id:layer-num-0" >/dev/null

from="$(key 0 0)"
to="$(key 0 1)"
drive "drag $from to $to" >/dev/null
shot 05-swapped
drive "click id:undo-button" >/dev/null
shot 06-undone

at="$(key 2 3)"
drive "click $at" >/dev/null
shot 07-selected
drive "click id:pick-KC_A" >/dev/null
shot 08-assigned
drive "key escape" >/dev/null
drive "click id:picker-tab-keyboard" >/dev/null
drive "click id:picker-device-pipette:virtual-device" >/dev/null
shot 09-keyboard-tab
drive "click id:picker-tab-basic" >/dev/null

drive "click $(key 2 3) count=2" >/dev/null
await popover-tab-key
shot 19-key-popover
drive "key escape" >/dev/null
# Hovering starts with the first move after a key press.
drive "move 4 4" >/dev/null
drive "move id:layer-num-1" >/dev/null
shot 20-layer-preview
drive "move 4 4" >/dev/null

drive "click id:picker-tab-tapDance" >/dev/null
shot 26-tab-footer
drive "click id:td-tile-0" >/dev/null
await td-modal
shot 25-entry-dialog
drive "click id:favorite-store-save-input" >/dev/null
drive "type home row" >/dev/null
drive "click id:favorite-store-save-submit" >/dev/null
shot 33-favorites
drive "click id:td-modal-close" >/dev/null
drive "click id:tap-hold-settings-btn" >/dev/null
await editor-qmk-settings
shot 27-qmk-tap-hold
drive "click id:qmk-settings-close" >/dev/null
drive "click id:picker-tab-behavior" >/dev/null
drive "click id:magic-settings-btn" >/dev/null
await editor-qmk-settings
shot 28-qmk-magic
drive "click id:qmk-settings-close" >/dev/null
drive "click id:picker-tab-lighting" >/dev/null
drive "click id:lighting-settings-btn" >/dev/null
await editor-lighting
shot 29-lighting
drive "click id:picker-mode-hsv" >/dev/null
shot 30-lighting-hsv
drive "click id:lighting-modal-close" >/dev/null
drive "click id:picker-tab-basic" >/dev/null

drive "click id:menu-button" >/dev/null
await overlay-data-panel
drive "click id:layout-store-save-input" >/dev/null
drive "type Daily" >/dev/null
drive "key enter" >/dev/null
await layout-store-list
shot 23-save-tab
drive "click id:overlay-tabs-tab-tools" >/dev/null
shot 10-menu
drive "click id:overlay-layer-hover-preview-edit" >/dev/null
await layer-preview-settings
shot 21-preview-settings
drive "key escape" >/dev/null
drive "click id:overlay-view-matrix-edit" >/dev/null
await view-matrix-modal
drive "click id:view-matrix-wires-toggle" >/dev/null
shot 22-view-matrix
drive "click id:view-matrix-wires-toggle" >/dev/null
drive "key escape" >/dev/null
drive "click id:menu-button" >/dev/null
drive "click id:overlay-tabs-tab-tools" >/dev/null
drive "scroll id:overlay-panel-content 0 -800" >/dev/null
shot 24-settings-rows
drive "click id:lock-button" >/dev/null
await unlock-dialog
shot 11-unlock-dialog

quit
echo "quit: $(grep -c '' "$out/app.log") lines in $out/app.log"

# A second launch with the dark theme: the last keyboard is restored.
python3 -I - "$data/config.json" <<'PY'
import json, sys

path = sys.argv[1]
with open(path) as file:
    config = json.load(file)
config["theme"] = "dark"
with open(path, "w") as file:
    json.dump(config, file, indent="\t")
PY
start
await primary-pane
shot 12-restored-dark
drive "click id:disconnect-button" >/dev/null
await device-button-0
shot 13-device-selection-dark
quit

# A scene of its own userData directory; `restore` reopens the keyboard of
# examples/scenes at the start.
scene() {
  PIPETTE_SCENE="$1"
  find "$data" -mindepth 1 -maxdepth 1 ! -name launch.sh -exec rm -rf {} +
  if [[ "${2:-}" == restore ]]; then
    printf '%s' '{"lastDevice": {"vendorId": 31353, "productId": 61539, "serialNumber": "vial:f64c2b3c"}}' >"$data/config.json"
  fi
  start "$scenes"
}

scene layout
await primary-pane
shot 14-dummy-keyboard
drive "click id:menu-button" >/dev/null
shot 15-layout-options
quit

scene protocol restore
await banner-protocol
shot 16-old-firmware
quit

scene error
await device-button-0
drive "click id:device-button-0" >/dev/null
await device-error
shot 17-open-error
quit

scene connecting restore
await connecting-overlay
shot 18-connecting
quit

scene tester
await device-button-0
drive "click id:device-button-0" >/dev/null
await primary-pane
drive "click id:menu-button" >/dev/null
drive "click id:overlay-tabs-tab-tools" >/dev/null
await overlay-matrix-row
switch overlay-matrix-row
sleep 2
drive "click id:menu-button" >/dev/null
shot 31-key-tester
quit

scene unrestored
await device-button-0
drive "click id:device-button-0" >/dev/null
await primary-pane
drive "click id:menu-button" >/dev/null
await overlay-data-panel
drive "click id:layout-store-save-input" >/dev/null
drive "type Daily" >/dev/null
drive "key enter" >/dev/null
await layout-store-list
entry="$(python3 -I - "$data" <<'PY'
import glob, json, sys

index, = glob.glob(sys.argv[1] + "/sync/keyboards/*/snapshots/index.json")
with open(index) as file:
    print(json.load(file)["entries"][0]["id"])
PY
)"
drive "click id:menu-button" >/dev/null
drive "click $(key 2 3)" >/dev/null
drive "click id:pick-KC_A" >/dev/null
drive "key escape" >/dev/null
drive "click id:menu-button" >/dev/null
await layout-store-list
drive "click id:layout-entry-load-$entry" >/dev/null
drive "click id:layout-entry-load-confirm-$entry" >/dev/null
await layout-store-error-banner
await device-button-0
shot 32-device-list-unrestored
quit

scene packs
await device-button-0
drive "click id:device-button-0" >/dev/null
await primary-pane
drive "click id:quick-edit-button" >/dev/null
shot 34-footer-edit
drive "click id:quick-settings-language" >/dev/null
await language-packs-list
shot 35-language-packs
drive "click id:language-packs-modal-close" >/dev/null
drive "click id:quick-settings-theme" >/dev/null
await theme-packs-list
shot 36-theme-packs
drive "click id:theme-packs-builtin-dark" >/dev/null
shot 37-theme-packs-dark
drive "click id:theme-packs-close" >/dev/null
drive "click id:quick-settings-key-labels" >/dev/null
await key-labels-list
shot 38-key-labels
drive "click id:key-labels-modal-close" >/dev/null
drive "click id:quick-edit-button" >/dev/null
# The second layout of the footer's select, which is then deleted.
drive "click id:layout-select" >/dev/null
drive "key down" >/dev/null
drive "key enter" >/dev/null
drive "click id:quick-edit-button" >/dev/null
drive "click id:quick-settings-key-labels" >/dev/null
await key-labels-list
label="$(python3 -I - "$data" <<'PY'
import json, sys

with open(sys.argv[1] + "/sync/key-labels/index.json") as file:
    entries = json.load(file)["entries"]
print(next(entry["id"] for entry in entries if entry["name"].startswith("Onishi")))
PY
)"
drive "click id:key-labels-delete-$label" >/dev/null
drive "click id:key-labels-confirm-delete-$label" >/dev/null
drive "click id:key-labels-modal-close" >/dev/null
drive "click id:disconnect-button" >/dev/null
await device-button-0
drive "click id:device-button-0" >/dev/null
await missing-key-label-dialog
shot 39-missing-label
quit

scene lists
await device-button-0
shot 40-damaged-lists
quit

scene hub
await device-button-0
drive "click id:settings-button" >/dev/null
drive "click id:settings-tab-data" >/dev/null
drive "scroll id:settings-panel 0 -800" >/dev/null
await hub-display-name-input
shot 41-hub-account
drive "click id:settings-close" >/dev/null
drive "click id:device-button-0" >/dev/null
await primary-pane
drive "click id:quick-edit-button" >/dev/null
drive "click id:quick-settings-language" >/dev/null
await language-packs-list
shot 42-language-posts
drive "click id:language-packs-tab-hub" >/dev/null
await language-packs-search-button
shot 43-language-hub
drive "click id:language-packs-modal-close" >/dev/null
drive "click id:quick-settings-key-labels" >/dev/null
await key-labels-list
shot 44-key-labels-hub-actions
drive "click id:key-labels-modal-close" >/dev/null
drive "click id:disconnect-button" >/dev/null
await data-button
drive "click id:data-button" >/dev/null
await nav-local
drive "click id:nav-local" >/dev/null
drive "click id:nav-local-favorites" >/dev/null
drive "click id:nav-fav-tapDance" >/dev/null
await fav-hub-upload-btn-scene-3
shot 45-data-favorite-posts
drive "click id:fav-hub-upload-btn-scene-3" >/dev/null
await upload-confirm-submit
drive "click id:upload-confirm-visibility-private" >/dev/null
await upload-confirm-expiry-select
shot 46-upload-confirm
drive "click id:upload-confirm-cancel" >/dev/null
drive "click id:nav-hub" >/dev/null
await nav-hub-keyboards
drive "click id:nav-hub-keyboards" >/dev/null
drive "click id:nav-hub-kb-GPK60-63R" >/dev/null
await hub-post-list
shot 47-data-hub-posts
drive "click id:data-modal-close" >/dev/null
drive "click id:device-button-0" >/dev/null
await primary-pane
drive "click id:picker-tab-tapDance" >/dev/null
await td-tile-0
drive "click id:td-tile-0" >/dev/null
await fav-hub-actions-scene-3
shot 48-column-favorite-posts
quit
