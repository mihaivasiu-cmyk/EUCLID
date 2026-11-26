#!/bin/bash
set -e
echo "Building Euclid Eight VST3..."
cargo build --release
echo ""
echo "If the build succeeded, the library is in target/release/"
echo "For a proper .vst3 bundle, run:"
echo "  cargo run -p xtask -- bundle euclid-eight --release"
echo "(requires cloning the full nih-plug repo or adding the xtask)"
echo ""
echo "Then copy the resulting .vst3 to:"
echo "  ~/Library/Audio/Plug-Ins/VST3/"
