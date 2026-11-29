#!/bin/bash
# Install (or reinstall) the latest Gyttrium release into /Applications:
#
#   curl -fsSL https://raw.githubusercontent.com/HeyJoel/gyttrium/main/scripts/install-mac.sh | bash
#
# Releases aren't signed with an Apple Developer ID yet, so a copy downloaded
# in a browser is blocked as "damaged". Downloading with curl doesn't mark it
# that way. After this first install, the app updates itself.
set -euo pipefail

repo="HeyJoel/gyttrium"
dest="/Applications/Gyttrium.app"

url=$(curl -fsSL "https://api.github.com/repos/$repo/releases/latest" |
  grep -o '"browser_download_url": *"[^"]*\.app\.tar\.gz"' | head -1 | sed 's/.*"\(http[^"]*\)"/\1/')
[ -n "$url" ] || { echo "Couldn't find a macOS build in the latest release of $repo." >&2; exit 1; }

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
echo "Downloading $url"
curl -fL --progress-bar "$url" | tar -xz -C "$tmp"
[ -d "$tmp/Gyttrium.app" ] || { echo "The download didn't contain Gyttrium.app." >&2; exit 1; }

if pgrep -xq gyttrium; then
  echo "Quitting Gyttrium"
  osascript -e 'tell application "Gyttrium" to quit' || true
  for _ in $(seq 20); do pgrep -xq gyttrium || break; sleep 0.5; done
fi

rm -rf "$dest"
mv "$tmp/Gyttrium.app" "$dest"
echo "Installed $dest"
open "$dest"
