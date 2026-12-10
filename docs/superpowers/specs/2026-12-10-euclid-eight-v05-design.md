# Euclid Eight 0.5 – 0.7: building the web test app into the plugin

**Spec:** the published web test app (Observatory version, 2026-12-10) is the reference for every
behaviour and layout. Where this document and the app disagree, the app wins.

## Why
The user designed and play-tested everything in the web app: jam live, then arrange in Live.
The plugin must now do the same inside Ableton Live 12 on a 2015 Intel MacBook Pro (macOS 12.7),
VST3 + CLAP, universal binary built on GitHub Actions.

## Stages (each ships its own DMG for testing in Live)
1. **0.5 — engine + main screen**
   - Projects (up to 99, files in ~/Documents/Euclid Eight/Projects) and scenes (up to 99 per
     project, length 1–16 bars), copy/paste, queued switching (at end / next bar / at once),
     song mode (chain of scene × repeats, start from an entry), JAM / SONG switch.
   - Per-step velocity, chance, rolls; FILL (hold), MUTATE, SUGGEST, UNDO.
   - Stutter (hold, 1/4–1/32, per-track grab; empty slice rolls the last hit).
   - Six send effects incl. Granulizer; KILL / FREEZE; send matrix with throws; XY pads.
   - FX on/off per track, MUTE ALL (restores previous mutes).
   - Key / MIDI-note learn (right-click), stored in the project; notes arrive from Live's track.
   - "Scene" becomes a host parameter so Live records scene changes as automation.
   - Window scales 60–100 % from a corner grip (13" screen); Observatory look.
2. **0.6 — the alien pad**: lasers / smoke / grace master effects with LATCH, FADE (0.1–12 s),
   smooth glide and swell, animations (beams, smoke, third eye, crystals). Host parameters for
   each point's on / X / Y so slides record as automation.
3. **0.7 — sample editor**: large waveform, in/out, fade in/out with shape, zoom, audition/loop,
   normalize, reverse, trim, reset; edits stored with the project (original file never changed).

## Decisions
- Patterns live in persisted plugin state (JSON), not host parameters. Track sound settings
  (level, pitch, length, pan, mute, solo, sends) stay host parameters. Parameter IDs change in
  0.5; Live sets saved with 0.4 lose their old pattern settings (acceptable while in 0.x).
- The audio thread never blocks: it `try_read`s the project and keeps a snapshot of the playing
  scene; the GUI writes under the lock.
- Pitch / sample engine, sample loading (out-of-process chooser on macOS) as in 0.4.

## Left to the builder
Exact DSP of the granulizer / crystallizer in Rust (port of the web versions), egui drawing
details, file naming of saved projects.
