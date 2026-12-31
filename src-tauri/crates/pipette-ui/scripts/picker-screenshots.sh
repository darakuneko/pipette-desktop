#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-2.0-or-later
#
# Runs the picker and editor examples under a virtual X server and saves
# screenshots.
#
#   picker-screenshots.sh [output directory]
#
# Needs Xvfb and ImageMagick's import. The display is the first free one from
# :90, or GALLERY_DISPLAY (a number from 90). Nothing is ever opened on the
# desktop's own display: the Wayland variables and DISPLAY are removed first,
# since GPUI and GTK prefer Wayland over an X display.
set -euo pipefail

unset WAYLAND_DISPLAY WAYLAND_SOCKET DISPLAY
export XDG_SESSION_TYPE=x11 GDK_BACKEND=x11 GSETTINGS_BACKEND=memory

crate="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
workspace="$(cd "$crate/../.." && pwd)"
target="${CARGO_TARGET_DIR:-$workspace/target/port-pipette-ui}"
out="${1:-$target/picker}"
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

# CARGO_BUILD names a wrapper to build with, such as one that limits memory.
(cd "$workspace" && "${CARGO_BUILD:-cargo}" build -p pipette-ui --example picker --example editors --target-dir "$target")
example="$target/debug/examples/picker"

Xvfb ":$number" -screen 0 1440x1024x24 -nolisten tcp >"$out/xvfb.log" 2>&1 &
xvfb=$!
app=""
cleanup() {
  if [[ -n "$app" ]]; then kill "$app" 2>/dev/null || true; fi
  kill "$xvfb" 2>/dev/null || true
  wait 2>/dev/null || true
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

# shot <name> <example options...>
shot() {
  local name="$1"
  shift
  "$example" "$@" >"$out/$name.log" 2>&1 &
  app=$!
  sleep "${GALLERY_WAIT:-4}"
  if ! kill -0 "$app" 2>/dev/null; then
    echo "the example ended early; see $out/$name.log" >&2
    exit 1
  fi
  import -window root "$out/$name.png"
  kill "$app" 2>/dev/null || true
  wait "$app" 2>/dev/null || true
  app=""
  echo "$out/$name.png"
}

for theme in light dark; do
  for scene in basic layers tapdance macro popover popover-lt entrybubble field; do
    shot "$scene-$theme" --theme "$theme" --scene "$scene"
  done
done
for scene in iso jis list modifiers system combo keyoverride behavior bubble reorder popover-mt popover-code \
  keyboard-devices keyboard-board packtabs; do
  shot "$scene-light" --theme light --scene "$scene"
done
shot "basic-zoom-150" --theme light --scene basic --zoom 150

example="$target/debug/examples/editors"
for theme in light dark; do
  for scene in tapdance combo ko ar; do
    shot "dialog-$scene-$theme" --theme "$theme" --scene "$scene"
  done
done
shot "dialog-combo-field-light" --theme light --scene combo-field
for scene in macro macro-edit macro-record macro-text json; do
  shot "dialog-$scene-light" --theme light --scene "$scene"
done
shot "dialog-macro-dark" --theme dark --scene macro
