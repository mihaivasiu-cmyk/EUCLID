#!/bin/bash
# Builds Euclid Eight (VST3 + CLAP) as a universal binary (Intel + Apple
# Silicon) for macOS 12 Monterey or later, and packages it as a DMG in dist/.
#
# Works on an Intel or Apple Silicon Mac with Xcode Command Line Tools
# (xcode-select --install) and Rust (https://rustup.rs). Also used by CI.
set -euo pipefail
cd "$(dirname "$0")"

TARGET="${TARGET:-universal}"   # or x86_64-apple-darwin / aarch64-apple-darwin for one architecture
export MACOSX_DEPLOYMENT_TARGET=12.0        # Monterey
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
case "$TARGET" in
  universal) ARCH_LABEL=universal ;;
  x86_64-apple-darwin) ARCH_LABEL=intel ;;
  *) ARCH_LABEL=apple-silicon ;;
esac
DMG="dist/Euclid-Eight-${VERSION}-macOS12-${ARCH_LABEL}.dmg"
NAME="Euclid Eight"

command -v cargo >/dev/null || { echo "Rust is not installed: see https://rustup.rs"; exit 1; }
if command -v rustup >/dev/null; then
  if [ "$TARGET" = universal ]; then rustup target add x86_64-apple-darwin aarch64-apple-darwin
  else rustup target add "$TARGET"; fi
fi

echo "==> Testing"
cargo test --lib --quiet

echo "==> Building $NAME $VERSION for $TARGET (macOS >= $MACOSX_DEPLOYMENT_TARGET)"
if [ "$TARGET" = universal ]; then
  cargo xtask bundle-universal euclid_eight --release
else
  cargo xtask bundle euclid_eight --release --target "$TARGET"
fi

VST3="target/bundled/$NAME.vst3"
CLAP="target/bundled/$NAME.clap"

echo "==> Checking binary"
BIN="$VST3/Contents/MacOS/$NAME"
lipo -archs "$BIN"
otool -l "$BIN" | grep -A4 LC_BUILD_VERSION | grep -E "minos|sdk"

# Ad-hoc signature: no Apple Developer account needed. Apple Silicon requires
# at least this; Gatekeeper quarantine is cleared by Install.command/install.sh.
echo "==> Signing (ad-hoc)"
codesign --force --deep --sign - "$VST3" "$CLAP"

echo "==> Packaging DMG"
STAGE="$(mktemp -d)/$NAME"
mkdir -p "$STAGE" dist
cp -R "$VST3" "$CLAP" "$STAGE/"
cp packaging/Install.command packaging/README.txt "$STAGE/"
chmod +x "$STAGE/Install.command"
rm -f "$DMG"
hdiutil create -volname "$NAME" -srcfolder "$STAGE" -fs HFS+ -format UDZO -ov "$DMG" >/dev/null
hdiutil verify "$DMG" >/dev/null

# Plain zip for the Terminal installer (install.sh): both bundles at the top level
ZIP="$PWD/dist/Euclid-Eight-macOS12-${ARCH_LABEL}.zip"
rm -f "$ZIP"
(cd target/bundled && zip -qry "$ZIP" "$NAME.vst3" "$NAME.clap")

echo ""
echo "Done: $DMG"
echo "      $ZIP"
