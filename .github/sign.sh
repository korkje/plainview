#!/bin/bash
# Signs Plainview.app, has Apple check it, and packs it in a disk image:
#   KEY=AuthKey.p8 KEY_ID=… ISSUER=… .github/sign.sh <Plainview.app> <image.dmg>
set -euo pipefail
app=$1 image=$2
identity=$(security find-identity -v -p codesigning | awk '/Developer ID Application/ {print $2; exit}')
[ -n "$identity" ] || { echo "There is no Developer ID Application certificate"; exit 1; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

check() {
  local answer
  answer=$(xcrun notarytool submit "$1" --key "$KEY" --key-id "$KEY_ID" --issuer "$ISSUER" --wait --timeout 30m --output-format json)
  echo "$answer"
  if [ "$(plutil -extract status raw - <<< "$answer")" != Accepted ]; then
    xcrun notarytool log "$(plutil -extract id raw - <<< "$answer")" --key "$KEY" --key-id "$KEY_ID" --issuer "$ISSUER"
    exit 1
  fi
}

# From the inside out: the command first, and then the app around it.
for part in "$app/Contents/MacOS/plainview" "$app"; do
  codesign --force --options runtime --timestamp --sign "$identity" "$part"
done
codesign --verify --deep --strict "$app"
ditto -c -k --keepParent "$app" "$work/app.zip"
check "$work/app.zip"
# So that it also opens without a connection to Apple.
xcrun stapler staple "$app"

mkdir "$work/image"
ditto "$app" "$work/image/Plainview.app"
ln -s /Applications "$work/image/Applications"
# The layout of the window, made by image/make.sh.
cp "$(dirname "$0")/image/DS_Store" "$work/image/.DS_Store"
cp "$(dirname "$0")/image/background.tiff" "$work/image/.background.tiff"
hdiutil create -quiet -volname Plainview -srcfolder "$work/image" -format UDZO "$image"
codesign --timestamp --sign "$identity" "$image"
check "$image"
xcrun stapler staple "$image"

spctl --assess --type execute --verbose "$app"
spctl --assess --type open --context context:primary-signature --verbose "$image"
