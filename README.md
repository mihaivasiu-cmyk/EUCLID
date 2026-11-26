# Euclid Eight

Build on macOS:

```
cargo build --release
```

The real framework is pulled from git. After a successful build you still need
the nih-plug `xtask` bundler (or manual wrapping) to produce a proper
`.vst3` bundle that Ableton will load.

This environment cannot produce a signed Mac binary or DMG.
