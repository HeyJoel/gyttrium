#!/bin/sh
# Regenerates every app icon from src-tauri/icons/icon.svg.
#
# icon.svg is drawn on Apple's grid: the tile sits inside a transparent
# margin, which macOS expects. Windows draws icons nearly edge to edge, so
# with that margin the icon looks smaller than its neighbours in the taskbar.
# The Windows files (icon.ico and the Square*/Store logos) are therefore made
# from a copy of icon.svg with most of the margin cropped off.
set -eu
cd "$(dirname "$0")/.."
icons=src-tauri/icons

npx tauri icon "$icons/icon.svg"
rm -rf "$icons/android" "$icons/ios"
cp "$icons/64x64.png" static/favicon.png

if ! grep -q 'viewBox="0 0 1024 1024"' "$icons/icon.svg"; then
  echo "icon.svg must keep viewBox=\"0 0 1024 1024\" for the Windows crop" >&2
  exit 1
fi
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
# The tile spans 100..924; keep a 16px margin around it.
sed 's/viewBox="0 0 1024 1024"/viewBox="84 84 856 856"/' "$icons/icon.svg" > "$tmp/icon-windows.svg"
npx tauri icon "$tmp/icon-windows.svg" --output "$tmp/out"
cp "$tmp/out/icon.ico" "$tmp/out/StoreLogo.png" "$tmp/out"/Square*Logo.png "$icons/"
