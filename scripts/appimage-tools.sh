# What scripts/package-appimage.sh and scripts/repack-appimage.sh share: the
# pinned appimagetool and static type2 runtime (no libfuse2 needed on the
# host), and the step that packs an AppDir as
# dist/Pipette-linux-x86_64.AppImage, the release name, with AppImage update
# information that names the release's .zsync, and ships that .zsync next to
# it. Sourced, after `set -euo pipefail`; SCRIPT_NAME names the caller in
# errors.
# Requires: curl, sha256sum. x86_64 only.

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIST="$ROOT/dist"
NAME="Pipette-linux-x86_64.AppImage"
UPDATE_INFO="gh-releases-zsync|darakuneko|pipette-desktop|latest|$NAME.zsync"
METAINFO="$ROOT/build/linux/app.pipette.desktop.metainfo.xml"

APPIMAGETOOL_URL="https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage"
APPIMAGETOOL_SHA256="ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0"
RUNTIME_URL="https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64"
RUNTIME_SHA256="2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d"

CACHE="${XDG_CACHE_HOME:-$HOME/.cache}/pipette-appimage-tools"

die() {
  echo "$SCRIPT_NAME: $*" >&2
  exit 1
}

# Download $1 to $CACHE/$3 unless a copy with SHA256 $2 is already cached.
fetch() {
  local url="$1" sha="$2" dest="$CACHE/$3"
  if [[ -f "$dest" && -x "$dest" ]] && echo "$sha  $dest" | sha256sum --check --status; then
    return
  fi
  mkdir -p "$CACHE"
  curl -fsSL --retry 3 -o "$dest.part" "$url"
  echo "$sha  $dest.part" | sha256sum --check --status || die "checksum mismatch for $url"
  chmod +x "$dest.part"
  mv -f "$dest.part" "$dest"
}

# Pack the AppDir $1, versioned $2, into $DIST with the work directory $3.
pack_appimage() {
  local appdir="$1" version="$2" work="$3"
  fetch "$APPIMAGETOOL_URL" "$APPIMAGETOOL_SHA256" appimagetool-x86_64.AppImage
  fetch "$RUNTIME_URL" "$RUNTIME_SHA256" runtime-x86_64

  # Run appimagetool from an extracted copy so the host needs no FUSE. The
  # bundle also provides mksquashfs and zsyncmake.
  mkdir "$work/tool"
  (cd "$work/tool" && "$CACHE/appimagetool-x86_64.AppImage" --appimage-extract >/dev/null)

  # Pass only the file name so the URL inside the .zsync stays relative.
  mkdir "$work/out"
  (cd "$work/out" && VERSION="$version" ARCH=x86_64 "$work/tool/squashfs-root/AppRun" \
    --runtime-file "$CACHE/runtime-x86_64" -u "$UPDATE_INFO" "$appdir" "$NAME")

  # appimagetool only warns and still succeeds when it cannot write the .zsync.
  [[ -s "$work/out/$NAME.zsync" ]] || die "$NAME.zsync was not generated"
  [[ "$("$work/out/$NAME" --appimage-updateinformation)" == "$UPDATE_INFO" ]] \
    || die "update information mismatch"

  mv -f "$work/out/$NAME" "$DIST/$NAME"
  mv -f "$work/out/$NAME.zsync" "$DIST/$NAME.zsync"
}
