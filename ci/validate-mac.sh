#!/bin/bash
# CI check: the built plugin must load and process audio in a real VST3 host.
set -euo pipefail
cd "$(dirname "$0")/.."
VST3="target/bundled/Euclid Eight.vst3"
CLAP="target/bundled/Euclid Eight.clap"

echo "== Bundle layout"
find "$VST3" "$CLAP" -maxdepth 3
plutil -lint "$VST3/Contents/Info.plist" "$CLAP/Contents/Info.plist"
plutil -p "$VST3/Contents/Info.plist" | grep -E "CFBundleExecutable|CFBundleIdentifier|CFBundlePackageType"

echo "== Signature"
codesign --verify --deep --strict --verbose=2 "$VST3"
codesign -dv "$VST3" 2>&1 | grep -E "Signature|Format|Identifier"

echo "== Load test in pluginval, once per architecture"
curl -fsSL -o /tmp/pv.zip https://github.com/Tracktion/pluginval/releases/latest/download/pluginval_macOS.zip
rm -rf /tmp/pv && ditto -x -k /tmp/pv.zip /tmp/pv
PV=/tmp/pv/pluginval.app/Contents/MacOS/pluginval
lipo -archs "$PV"
/usr/sbin/softwareupdate --install-rosetta --agree-to-license >/dev/null 2>&1 || true
for A in $(lipo -archs "$VST3/Contents/MacOS/Euclid Eight"); do
  echo "-- $A"
  arch -"$A" "$PV" --strictness-level 5 --validate-in-process --skip-gui-tests "$VST3"
  echo "pluginval $A: PASSED"
done
