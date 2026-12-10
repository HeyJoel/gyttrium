#!/bin/bash
# Install (or reinstall) the latest Gyttrium release:
#
#   curl -fsSL https://raw.githubusercontent.com/HeyJoel/gyttrium/main/scripts/install-mac.sh | bash
#
# An existing copy in /Applications or ~/Applications is replaced where it is.
# A new install goes in /Applications, or in ~/Applications if this account
# can't write to /Applications (a standard, non-admin user), as Chrome and
# other apps do. macOS treats both as Applications folders.
#
# Releases are only ad-hoc signed, not with an Apple Developer ID, so macOS
# won't open a copy downloaded in a browser until it's allowed in System
# Settings › Privacy & Security. Downloading with curl doesn't mark it as
# downloaded, so it opens straight away. After this first install, the app
# updates itself.
set -euo pipefail

repo="HeyJoel/gyttrium"
app="Gyttrium.app"
user_apps="$HOME/Applications"

# Choose where to install before downloading, so a problem shows up at once.
dir=""
for d in /Applications "$user_apps"; do
  # Replacing it means deleting it, so the app itself must be ours to change too.
  if [ -d "$d/$app" ] && [ -w "$d" ] && [ -w "$d/$app" ]; then dir="$d"; break; fi
done
if [ -z "$dir" ]; then
  if [ -d "/Applications/$app" ]; then
    # Installed by an admin: a second copy in ~/Applications would only confuse.
    echo "Gyttrium is installed in /Applications, which this account can't change." >&2
    echo "Ask an admin to run this script, or to remove that copy so you can install your own." >&2
    exit 1
  elif [ -w /Applications ]; then
    dir="/Applications"
  else
    dir="$user_apps"
    mkdir -p "$dir"
    echo "This account can't write to /Applications, so installing into $dir instead."
  fi
fi
dest="$dir/$app"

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
