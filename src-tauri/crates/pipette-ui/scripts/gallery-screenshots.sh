#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-2.0-or-later
#
# Runs the component gallery under a virtual X server and saves screenshots.
#
#   gallery-screenshots.sh [output directory]
#
# Needs Xvfb and ImageMagick's import. The display is the first free one from
# :90, or GALLERY_DISPLAY (a number from 90). Nothing is ever opened on the
# desktop's own display: the Wayland variables and DISPLAY are removed first,
# since GPUI and GTK prefer Wayland over an X display. The desktop's settings
# (such as its dark mode) are kept out too, and the data directory is a
# temporary one.
set -euo pipefail

unset WAYLAND_DISPLAY WAYLAND_SOCKET DISPLAY
export XDG_SESSION_TYPE=x11 GDK_BACKEND=x11 GSETTINGS_BACKEND=memory
data="$(mktemp -d)"
export PIPETTE_USER_DATA_DIR="$data"

crate="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
workspace="$(cd "$crate/../.." && pwd)"
repo="$(cd "$workspace/.." && pwd)"
target="${CARGO_TARGET_DIR:-$workspace/target/port-pipette-ui}"
out="${1:-$target/gallery}"
mkdir -p "$out"

free() {
  [[ ! -e "/tmp/.X11-unix/X$1" && ! -e "/tmp/.X$1-lock" ]]
}

number="${GALLERY_DISPLAY:-}"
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

(cd "$workspace" && cargo build -p pipette-ui --example gallery --target-dir "$target")
gallery="$target/debug/examples/gallery"

Xvfb ":$number" -screen 0 1280x900x24 -nolisten tcp >"$out/xvfb.log" 2>&1 &
xvfb=$!
app=""
cleanup() {
  if [[ -n "$app" ]]; then kill "$app" 2>/dev/null || true; fi
  kill "$xvfb" 2>/dev/null || true
  wait 2>/dev/null || true
  rm -rf "$data"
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

export DISPLAY=":$number"

# shot <name> <gallery options...>
shot() {
  local name="$1"
  shift
  "$gallery" "$@" >"$out/$name.log" 2>&1 &
  app=$!
  sleep "${GALLERY_WAIT:-4}"
  if ! kill -0 "$app" 2>/dev/null; then
    echo "the gallery ended early; see $out/$name.log" >&2
    exit 1
  fi
  import -window root "$out/$name.png"
  kill "$app" 2>/dev/null || true
  wait "$app" 2>/dev/null || true
  app=""
  echo "$out/$name.png"
}

japanese="$repo/sample-packs/i18n/i18n-packs-Japanese.json"
for theme in light dark; do
  shot "controls-$theme" --theme "$theme"
  shot "forms-$theme" --theme "$theme" --scene forms
  shot "modal-$theme" --theme "$theme" --scene modal
  shot "stack-$theme" --theme "$theme" --scene stack
  shot "tooltip-$theme" --theme "$theme" --scene overlays --keys "tab"
  shot "select-$theme" --theme "$theme" --scene overlays --keys "tab tab down down"
  shot "select-up-$theme" --theme "$theme" --scene overlays --keys "tab tab tab down"
  shot "select-long-$theme" --theme "$theme" --scene overlays --keys "tab tab tab tab tab tab down"
  shot "popover-$theme" --theme "$theme" --scene overlays --keys "tab tab tab tab tab tab tab enter"
  shot "hover-bubble-$theme" --theme "$theme" --scene overlays --hover "758,422"
done
shot "tooltip-edge-light" --theme light --scene overlays --keys "tab tab tab tab"
shot "title-bar-light" --theme light --scene overlays --title-bar
shot "title-bar-dark" --theme dark --scene overlays --title-bar
shot "pack-controls" --theme "$repo/sample-packs/themes/kanagawa-wave.json"
shot "japanese-title-bar-modal" --theme light --scene modal --lang "$japanese" --title-bar
shot "zoom-150-modal" --theme light --scene modal --zoom 150
