#!/usr/bin/env bash
# Build dist/Pipette-linux-x86_64.AppImage of the app from its release build:
# pipette (crates/pipette-ui) and pipette-mcp, the udev rules, the desktop
# entry, the icon and the AppStream metainfo, the licences (LICENSE and the
# list of the third-party software, dist/THIRD-PARTY-LICENSES.txt, which
# `pnpm run licenses:third-party` writes), and the libraries a desktop may
# not have (xkbcommon's X11 keyboard library and what it needs), found next to
# the program by its run path. The rest comes from the system: glibc, D-Bus,
# udev, XCB, fontconfig and the Vulkan or GL driver.
#
# Usage: bash scripts/package-appimage.sh [<release directory>]
#   <release directory>  where `cargo build --release` put the programs;
#                        by default src-tauri/target/gpui/release, a target
#                        directory of its own: the Tauri app's build also
#                        makes a program named pipette.
# Requires: curl, sha256sum, node, patchelf, ldd, readelf. x86_64 only.
set -euo pipefail

SCRIPT_NAME=package-appimage
# shellcheck source=scripts/appimage-tools.sh
source "$(dirname "${BASH_SOURCE[0]}")/appimage-tools.sh"

# Packed with the app, found by its run path.
BUNDLED=(libxkbcommon.so.0 libxkbcommon-x11.so.0 libxcb-xkb.so.1)
# What the programs may load from the system.
SYSTEM=(libc.so.6 libm.so.6 libdl.so.2 libpthread.so.0 librt.so.1 libgcc_s.so.1 ld-linux-x86-64.so.2
  libdbus-1.so.3 libudev.so.1 libxcb.so.1 libfontconfig.so.1 libfreetype.so.6)

[[ "$(uname -m)" == "x86_64" ]] || die "only x86_64 hosts are supported"
RELEASE="${1-$ROOT/src-tauri/target/gpui/release}"
for program in pipette pipette-mcp; do
  [[ -f "$RELEASE/$program" ]] || die "$RELEASE/$program not found; build it first"
done
NOTICES="$DIST/THIRD-PARTY-LICENSES.txt"
[[ -f "$NOTICES" ]] || die "$NOTICES not found; write it with pnpm run licenses:third-party"
# The Tauri app's program carries the address of its page.
! grep -a -q 'tauri\.html' "$RELEASE/pipette" || die "$RELEASE/pipette is the Tauri app, not the GPUI one"
for tool in patchelf ldd readelf node; do
  command -v "$tool" >/dev/null || die "$tool not found"
done

# A library the programs newly need must be decided on: packed or the
# system's.
for program in pipette pipette-mcp; do
  while read -r library; do
    [[ " ${BUNDLED[*]} ${SYSTEM[*]} " == *" $library "* ]] \
      || die "$program needs $library, which is neither packed nor expected of the system"
  done < <(readelf -d "$RELEASE/$program" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p')
done

VERSION="$(node -p 'require(process.argv[1]).version' "$ROOT/package.json")"
mkdir -p "$DIST"
# Inside dist/ so the final mv is a rename on the same filesystem.
WORK="$(mktemp -d "$DIST/.package.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
APPDIR="$WORK/AppDir"

install -Dm755 "$RELEASE/pipette" "$APPDIR/usr/bin/pipette"
install -Dm755 "$RELEASE/pipette-mcp" "$APPDIR/usr/bin/pipette-mcp"
ln -s usr/bin/pipette "$APPDIR/AppRun"

# Where the Tauri app's AppImage has the udev rules.
install -Dm644 "$ROOT/scripts/59-vial.rules" "$APPDIR/usr/lib/Pipette/udev/59-vial.rules"

install -Dm644 "$ROOT/LICENSE" "$APPDIR/usr/share/doc/pipette/LICENSE"
install -Dm644 "$NOTICES" "$APPDIR/usr/share/doc/pipette/THIRD-PARTY-LICENSES.txt"

install -m644 "$ROOT/src-tauri/crates/pipette-ui/packaging/linux/pipette-desktop.desktop" \
  "$APPDIR/pipette-desktop.desktop"
mkdir -p "$APPDIR/usr/share/applications"
ln -s ../../../pipette-desktop.desktop "$APPDIR/usr/share/applications/pipette-desktop.desktop"
install -Dm644 "$ROOT/build/icon.png" "$APPDIR/usr/share/icons/hicolor/1024x1024/apps/pipette.png"
install -m644 "$ROOT/build/icon.png" "$APPDIR/pipette.png"
ln -s pipette.png "$APPDIR/.DirIcon"
install -Dm644 "$METAINFO" "$APPDIR/usr/share/metainfo/app.pipette.desktop.metainfo.xml"

resolved="$(ldd "$APPDIR/usr/bin/pipette")"
for library in "${BUNDLED[@]}"; do
  path="$(awk -v name="$library" '$1 == name && $2 == "=>" { print $3 }' <<<"$resolved")"
  [[ -f "$path" ]] || die "$library is not on this system (ldd: ${path:-not found})"
  install -Dm755 "$(readlink -f "$path")" "$APPDIR/usr/lib/$library"
  # Each finds the others it needs beside itself.
  patchelf --set-rpath '$ORIGIN' "$APPDIR/usr/lib/$library"
done
patchelf --set-rpath '$ORIGIN/../lib' "$APPDIR/usr/bin/pipette"

pack_appimage "$APPDIR" "$VERSION" "$WORK"
echo "package-appimage: built $DIST/$NAME"
