#!/bin/bash
# Makes the files that decide how the disk image looks: make.sh [Plainview.app]
set -euo pipefail
cd "$(dirname "$0")"
work=$(mktemp -d)
trap 'hdiutil detach -quiet "$work/mount" 2> /dev/null || true; rm -rf "$work"' EXIT
sips -s format png background.svg --out "$work/background.png" > /dev/null
sips -s format png --resampleWidth 1280 background.svg --out "$work/background@2x.png" > /dev/null
sips -s dpiWidth 144 -s dpiHeight 144 "$work/background@2x.png" > /dev/null
tiffutil -cathidpicheck "$work/background.png" "$work/background@2x.png" -out "$work/background.tiff"
uvx dmgbuild@2.0.0 -s settings.py -D app="${1:-/Applications/Plainview.app}" -D background="$work/background.tiff" Plainview "$work/image.dmg"
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$work/mount" "$work/image.dmg"
ls -la "$work/mount"
cp "$work/mount/.DS_Store" DS_Store
cp "$work/mount/.background.tiff" background.tiff
