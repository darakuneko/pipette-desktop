#!/usr/bin/env bash
# Build the macOS app from its release build: dist/Pipette-mac-arm64.dmg and
# dist/Pipette-mac-arm64.app.tar.gz, the same app as the in-app update takes
# it. Pipette.app holds pipette (crates/pipette-ui), pipette-mcp beside it,
# the icon and the licences (LICENSE and the list of the third-party software,
# dist/THIRD-PARTY-LICENSES.txt, which `pnpm run licenses:third-party` writes).
#
# Usage: bash scripts/package-macos.sh [<release directory>]
#   <release directory>  where `cargo build --release` put the programs;
#                        by default target/release.
#
# With APPLE_SIGNING_IDENTITY the app is signed with the hardened runtime,
# notarized by Apple and stapled, and the dmg is signed. That needs all of:
#   APPLE_CERTIFICATE, APPLE_CERTIFICATE_PASSWORD  the .p12, in base64
#   APPLE_ID, APPLE_PASSWORD, APPLE_TEAM_ID        whom it is notarized as
# Without it the app is not signed, for a try on one's own Mac.
# Requires macOS with the Xcode command line tools, and node.
set -euo pipefail

die() {
  echo "package-macos: $*" >&2
  exit 1
}

[[ "$(uname -s)" == Darwin ]] || die "only macOS can build the app"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
RELEASE="${1-$ROOT/target/release}"
DIST="$ROOT/dist"
PACKAGING="$ROOT/crates/pipette-ui/packaging/macos"
NOTICES="$DIST/THIRD-PARTY-LICENSES.txt"
for file in "$RELEASE/pipette" "$RELEASE/pipette-mcp" "$NOTICES"; do
  [[ -f "$file" ]] || die "$file not found"
done
VERSION="$(node -p 'require(process.argv[1]).version' "$ROOT/package.json")"

WORK="$(mktemp -d "$DIST/.package.XXXXXX")"
KEYCHAIN="$WORK/signing.keychain-db"
MOUNT="$WORK/mount"
cleanup() {
  hdiutil detach -quiet "$MOUNT" 2>/dev/null || true
  security delete-keychain "$KEYCHAIN" 2>/dev/null || true
  rm -rf "$WORK"
}
trap cleanup EXIT

# --- The bundle --------------------------------------------------------------

VOLUME="$WORK/volume"
APP="$VOLUME/Pipette.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
install -m755 "$RELEASE/pipette" "$RELEASE/pipette-mcp" "$APP/Contents/MacOS/"
install -m644 "$ROOT/LICENSE" "$NOTICES" "$ROOT/build/icon.icns" "$APP/Contents/Resources/"
sed "s/VERSION/$VERSION/" "$PACKAGING/Info.plist" > "$APP/Contents/Info.plist"
plutil -lint "$APP/Contents/Info.plist"

# --- Signing -----------------------------------------------------------------

sign() {
  codesign --force --timestamp --keychain "$KEYCHAIN" --sign "$APPLE_SIGNING_IDENTITY" "$@"
}

if [[ -n "${APPLE_SIGNING_IDENTITY:-}" ]]; then
  for name in APPLE_CERTIFICATE APPLE_CERTIFICATE_PASSWORD APPLE_ID APPLE_PASSWORD APPLE_TEAM_ID; do
    [[ -n "${!name:-}" ]] || die "$name is not set"
  done
  # The only kind of identity Gatekeeper accepts outside the App Store.
  [[ "$APPLE_SIGNING_IDENTITY" == "Developer ID Application: "* ]] \
    || die "APPLE_SIGNING_IDENTITY is not a Developer ID Application identity"

  # The certificate goes into a keychain of its own, deleted at the end.
  # Nothing of it is printed.
  p12="$WORK/certificate.p12"
  (umask 077 && printf '%s' "$APPLE_CERTIFICATE" | base64 --decode > "$p12") \
    || die "APPLE_CERTIFICATE is not base64"
  password="$(openssl rand -hex 16)"
  security create-keychain -p "$password" "$KEYCHAIN"
  security set-keychain-settings -t 3600 -u "$KEYCHAIN"
  security unlock-keychain -p "$password" "$KEYCHAIN"
  security import "$p12" -k "$KEYCHAIN" -f pkcs12 -P "$APPLE_CERTIFICATE_PASSWORD" -T /usr/bin/codesign >/dev/null \
    || die "the certificate cannot be imported with its password"
  rm -f "$p12"
  # Lets codesign use the key without a dialog.
  security set-key-partition-list -S apple-tool:,apple: -k "$password" "$KEYCHAIN" >/dev/null
  # codesign looks for the certificate's chain in the keychains on the list.
  keychains=()
  while IFS= read -r line; do keychains+=("$(sed 's/^ *"//; s/"$//' <<< "$line")"); done < <(security list-keychains -d user)
  security list-keychains -d user -s "$KEYCHAIN" ${keychains[@]+"${keychains[@]}"}
  security find-identity -v -p codesigning "$KEYCHAIN" | grep -qF "\"$APPLE_SIGNING_IDENTITY\"" \
    || die "the certificate has no valid identity named APPLE_SIGNING_IDENTITY"

  # The program inside first: the signature of the bundle covers it.
  for code in "$APP/Contents/MacOS/pipette-mcp" "$APP"; do
    sign --options runtime --entitlements "$PACKAGING/entitlements.plist" "$code"
  done
  codesign --verify --deep --strict --verbose=2 "$APP"

  ditto -c -k --keepParent "$APP" "$WORK/notarize.zip"
  account=(--apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" --team-id "$APPLE_TEAM_ID")
  answer="$(xcrun notarytool submit "$WORK/notarize.zip" "${account[@]}" --wait --timeout 30m --output-format json)" \
    || die "the app could not be sent to be notarized: $answer"
  if [[ "$(plutil -extract status raw - <<< "$answer")" != Accepted ]]; then
    xcrun notarytool log "$(plutil -extract id raw - <<< "$answer")" "${account[@]}" >&2 || true
    die "Apple did not accept the app: $answer"
  fi
  # The ticket in the app: it opens without asking Apple over the network.
  xcrun stapler staple "$APP"
else
  echo "package-macos: APPLE_SIGNING_IDENTITY is not set: the app is not signed or notarized" >&2
fi

# --- The archive of the update -------------------------------------------------

# Without the `._` files macOS would add for extended attributes, which the
# app's own unpacking would take for files of the bundle. And as ustar: in its
# own format, macOS's tar stores a file with holes in parts, which its own
# unpacking puts together again and the app's (the tar crate) does not.
COPYFILE_DISABLE=1 tar --format ustar -czf "$WORK/app.tar.gz" -C "$VOLUME" Pipette.app
python3 -I - "$WORK/app.tar.gz" <<'PY' || die "the app could not unpack the archive of the update"
import sys, tarfile
with tarfile.open(sys.argv[1]) as archive:
    for entry in archive:
        if entry.pax_headers or entry.type not in (tarfile.REGTYPE, tarfile.DIRTYPE):
            sys.exit(f"{entry.name}: type {entry.type}, headers {entry.pax_headers}")
PY

# --- The dmg -------------------------------------------------------------------

ln -s /Applications "$VOLUME/Applications"
cp "$ROOT/build/icon.icns" "$VOLUME/.VolumeIcon.icns"
hdiutil create -quiet -volname Pipette -srcfolder "$VOLUME" -fs HFS+ -format UDRW "$WORK/volume.dmg"
mkdir "$MOUNT"
hdiutil attach -quiet -nobrowse -noautoopen -mountpoint "$MOUNT" "$WORK/volume.dmg"
# Marks the volume as one with an icon of its own.
SetFile -a C "$MOUNT"
# What macOS noted about the volume while it was open.
rm -rf "$MOUNT/.fseventsd"
# Spotlight and the like may hold a new volume for a moment.
for try in 1 2 3 4 5; do
  hdiutil detach -quiet "$MOUNT" && break
  [[ "$try" != 5 ]] || die "the volume stays in use"
  sleep 2
done
hdiutil convert -quiet "$WORK/volume.dmg" -format UDZO -imagekey zlib-level=9 -o "$WORK/Pipette.dmg"
if [[ -n "${APPLE_SIGNING_IDENTITY:-}" ]]; then sign "$WORK/Pipette.dmg"; fi

mv -f "$WORK/app.tar.gz" "$DIST/Pipette-mac-arm64.app.tar.gz"
mv -f "$WORK/Pipette.dmg" "$DIST/Pipette-mac-arm64.dmg"
echo "package-macos: built $DIST/Pipette-mac-arm64.dmg and $DIST/Pipette-mac-arm64.app.tar.gz"
