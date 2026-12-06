#!/bin/bash
# Euclid Eight installer for macOS. Run it in Terminal with:
#
#   curl -fsSL https://github.com/mihaivasiu-cmyk/EUCLID/releases/latest/download/install.sh | bash
#
# Files downloaded with curl are not quarantined, so Gatekeeper does not block
# the plugin with "cannot be opened" (it is not notarized by Apple).
set -euo pipefail

NAME="Euclid Eight"
URL="${EUCLID_ZIP_URL:-https://github.com/mihaivasiu-cmyk/EUCLID/releases/latest/download/Euclid-Eight-macOS12-universal.zip}"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

echo "Downloading $NAME..."
curl -fsSL "$URL" -o "$TMP/plugin.zip"
ditto -x -k "$TMP/plugin.zip" "$TMP/x"

for pair in "VST3:vst3" "CLAP:clap"; do
  folder="${pair%%:*}"; ext="${pair##*:}"
  dest="$HOME/Library/Audio/Plug-Ins/$folder"
  mkdir -p "$dest"
  rm -rf "$dest/$NAME.$ext"
  ditto "$TMP/x/$NAME.$ext" "$dest/$NAME.$ext"
  xattr -cr "$dest/$NAME.$ext"
  codesign --force --deep --sign - "$dest/$NAME.$ext" >/dev/null 2>&1 || true
  echo "Installed $dest/$NAME.$ext"
done

# An older copy in the system-wide folder would be loaded instead of this one.
for old in "/Library/Audio/Plug-Ins/VST3/$NAME.vst3" "/Library/Audio/Plug-Ins/CLAP/$NAME.clap"; do
  if [ -e "$old" ]; then
    echo ""
    echo "Found an older copy at: $old"
    echo "Removing it (your Mac password may be asked for)..."
    sudo rm -rf "$old" || echo "Could not remove it. Please delete it in Finder."
  fi
done

echo ""
echo "Done. Now in Ableton Live:"
echo "  1. Quit and reopen Live."
echo "  2. Settings > Plug-Ins: turn on 'Use VST3 Plug-in System Folders'."
echo "  3. Hold Option and click 'Rescan' (a full rescan clears Live's list of failed plug-ins)."
echo "  4. Find it under Plug-Ins > VST3 > Euclid > Euclid Eight."
