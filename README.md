# Euclid Eight

An eight-track Euclidean drum machine plugin (VST3 + CLAP) built with
[nih-plug](https://github.com/robbert-vdh/nih-plug).

Each track spreads **pulses** hits as evenly as possible over **steps**
(Bjorklund), shifted by **rotate**, and plays its own synthesized voice: Kick,
Snare, Clap, Closed Hat, Open Hat, Low Tom, High Tom, Rim. Tracks with
different step counts drift against each other (polymeter). The sequencer
follows the host's tempo and song position, so it stays locked to Ableton's
grid. Every hit is also sent as a General MIDI drum note.

| Global | Per track |
|---|---|
| Step length (1/8, 1/8T, 1/16, 1/16T, 1/32), Swing, Master | Hits, Steps, Rotate, Volume, Pitch, Length, Pan, Mute, Solo, 5 sends, per-step velocity |

The plugin window shows all eight patterns as rings. Click any dot on a ring,
or any pad in the track list, to add or delete a hit by hand (the track is
marked EDITED; changing hits, steps or rotate returns it to its Euclidean
pattern). Each track can play its built-in drum synth or a WAV, AIFF or MP3
sample from disk; the Live set remembers the file and any hand edits.

Every track can be sent to five effect returns: Delay (tempo-synced),
Reverb, Flanger, Chorus and an LFO Filter (tempo-synced sweep). Each step has
its own velocity. Clear, Save and Load work on the selected track; saved
patterns go to `~/Documents/Euclid Eight/Patterns` and can be loaded onto any
track in any set.

## Try it in the browser

`web/index.html` is a standalone prototype with the same patterns, voices and
defaults. Open it in any browser and press Space.

## Build the macOS DMG (universal, Monterey and later)

On any Mac (Intel or Apple Silicon) with Xcode Command Line Tools and
[Rust](https://rustup.rs):

```sh
./build-mac.sh
# -> dist/Euclid-Eight-0.3.0-macOS12-universal.dmg
```

The script runs the tests, builds one universal binary (Intel + Apple Silicon)
with `MACOSX_DEPLOYMENT_TARGET=12.0`, ad-hoc signs the bundles, and packages
them with an installer script into a DMG. `TARGET=x86_64-apple-darwin` builds
Intel only.

Without a Mac: run the **Build macOS DMG** workflow from the repo's Actions tab
(or push a `v*` tag). The DMG is attached to the run, and to the GitHub release
for tags.

## Develop

```sh
cargo test --lib                              # pattern, clock and voice tests
cargo xtask bundle euclid_eight --release     # bundles in target/bundled/
```

## Layout

- `src/euclid.rs`: Euclidean patterns, swing and the step clock (no plugin types, unit-tested)
- `src/voices.rs`: the eight drum voices
- `src/lib.rs`: parameters, host sync, audio and MIDI output
- `packaging/`: installer script and README that ship inside the DMG
- `web/`: browser prototype
