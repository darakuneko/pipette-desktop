#!/usr/bin/env bash
# Rebuild the Tauri bundle's AppImage as dist/Pipette-linux-x86_64.AppImage
# (scripts/appimage-tools.sh: static runtime, update information, .zsync). It
# adds the AppStream metainfo and names the desktop entry
# pipette-desktop.desktop, the name the metainfo's launchable refers to. The
# app itself (GPUI) is packed by scripts/package-appimage.sh.
#
# Usage: bash scripts/repack-appimage.sh [<AppImage>]
#   <AppImage>  the AppImage to rebuild, the Tauri bundle's
#               (src-tauri/target/release/bundle/appimage/*.AppImage). Without
#               it, dist/Pipette-linux-x86_64.AppImage is rebuilt in place.
# Requires: curl, sha256sum, node, unsquashfs (squashfs-tools). x86_64 only.
set -euo pipefail

SCRIPT_NAME=repack-appimage
# shellcheck source=scripts/appimage-tools.sh
source "$(dirname "${BASH_SOURCE[0]}")/appimage-tools.sh"

[[ "$(uname -m)" == "x86_64" ]] || die "only x86_64 hosts are supported"
SRC="${1-$DIST/$NAME}"
[[ -f "$SRC" ]] || die "$SRC not found; build the AppImage first"
mkdir -p "$DIST"
command -v unsquashfs >/dev/null || die "unsquashfs not found; install squashfs-tools"

VERSION="$(node -p 'require(process.argv[1]).version' "$ROOT/package.json")"

# Inside dist/ so the final mv is a rename on the same filesystem.
WORK="$(mktemp -d "$DIST/.repack.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT

# unsquashfs keeps the original modes; --appimage-extract would turn every
# directory into 700, which becomes unreadable once repacked as root-owned.
# The squashfs starts where the runtime's ELF ends (the end of its section
# header table), read from the header rather than by running the runtime.
OFFSET="$(node -e '
  const b = require("fs").readFileSync(process.argv[1]).subarray(0, 64)
  if (b.readUInt32BE(0) !== 0x7f454c46 || b[4] !== 2 || b[5] !== 1) process.exit(1)
  console.log(Number(b.readBigUInt64LE(0x28)) + b.readUInt16LE(0x3a) * b.readUInt16LE(0x3c))
' "$SRC")" || die "$SRC is not a 64-bit little-endian ELF AppImage"
unsquashfs -q -o "$OFFSET" -d "$WORK/AppDir" "$SRC"

# AppStream wants the metainfo named after its component id and the desktop
# file under usr/share/applications. appimagetool's "AppStream upstream
# metadata is missing" warning is expected: it only looks for
# <desktop name>.appdata.xml.
install -Dm644 "$METAINFO" "$WORK/AppDir/usr/share/metainfo/app.pipette.desktop.metainfo.xml"
# The Tauri bundle names its entry after the product (Pipette.desktop, a link
# into usr/share/applications); the entry moves to pipette-desktop.desktop
# with the same content. Its StartupWMClass is the main binary's name, the
# GTK program name the window has.
if [[ ! -e "$WORK/AppDir/pipette-desktop.desktop" ]]; then
  shopt -s nullglob
  entries=("$WORK/AppDir"/*.desktop)
  shopt -u nullglob
  [[ "${#entries[@]}" -eq 1 ]] || die "expected one desktop entry at the AppDir root, found ${#entries[@]}"
  entry="$(readlink -f "${entries[0]}")"
  [[ "$entry" == "$WORK/AppDir/"* && -f "$entry" ]] || die "${entries[0]} is not a file inside the AppDir"
  grep -qx 'StartupWMClass=pipette' "$entry" || die "${entries[0]} has no StartupWMClass=pipette"
  install -m644 "$entry" "$WORK/AppDir/pipette-desktop.desktop"
  rm -f "${entries[0]}" "$entry"
fi
[[ -f "$WORK/AppDir/pipette-desktop.desktop" ]] || die "pipette-desktop.desktop not found at the AppDir root"
mkdir -p "$WORK/AppDir/usr/share/applications"
ln -sf ../../../pipette-desktop.desktop "$WORK/AppDir/usr/share/applications/pipette-desktop.desktop"

pack_appimage "$WORK/AppDir" "$VERSION" "$WORK"
echo "repack-appimage: rebuilt $DIST/$NAME"
