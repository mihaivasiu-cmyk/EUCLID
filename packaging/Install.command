#!/bin/bash
# Installs Euclid Eight for the current user (no admin password needed).
set -e
HERE="$(cd "$(dirname "$0")" && pwd)"
NAME="Euclid Eight"
VST3_DIR="$HOME/Library/Audio/Plug-Ins/VST3"
CLAP_DIR="$HOME/Library/Audio/Plug-Ins/CLAP"

mkdir -p "$VST3_DIR" "$CLAP_DIR"
rm -rf "$VST3_DIR/$NAME.vst3" "$CLAP_DIR/$NAME.clap"
cp -R "$HERE/$NAME.vst3" "$VST3_DIR/"
cp -R "$HERE/$NAME.clap" "$CLAP_DIR/"
# The build is not notarized: clear the download quarantine flag and sign it
# locally, so Gatekeeper does not report "cannot be opened".
xattr -cr "$VST3_DIR/$NAME.vst3" "$CLAP_DIR/$NAME.clap"
codesign --force --deep --sign - "$VST3_DIR/$NAME.vst3" "$CLAP_DIR/$NAME.clap" >/dev/null 2>&1 || true

echo ""
echo "Installed:"
echo "  $VST3_DIR/$NAME.vst3"
echo "  $CLAP_DIR/$NAME.clap"
echo ""
echo "In Ableton Live: Settings > Plug-Ins, turn on 'Use VST3 Plug-in System Folders',"
echo "then click Rescan. Euclid Eight appears under Plug-Ins > VST3 > Euclid."
echo ""
read -n 1 -s -r -p "Press any key to close."
