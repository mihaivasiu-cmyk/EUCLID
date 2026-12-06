EUCLID EIGHT
Eight-track Euclidean drum machine (VST3 + CLAP)
Universal: runs on Intel and Apple Silicon Macs, macOS 12 Monterey or later.

INSTALL
1. Right-click "Install.command" and choose Open (the first time macOS asks
   for confirmation because the installer is not from the App Store).
2. In Ableton Live: Settings > Plug-Ins > turn on "Use VST3 Plug-in System
   Folders" and click Rescan.
3. Drop Plug-Ins > VST3 > Euclid > Euclid Eight onto a MIDI track and press
   Play. The patterns follow Live's tempo and song position.

Manual install: copy "Euclid Eight.vst3" to ~/Library/Audio/Plug-Ins/VST3/,
then in Terminal run:
  xattr -dr com.apple.quarantine ~/Library/Audio/Plug-Ins/VST3/"Euclid Eight.vst3"

USING IT
Each of the eight tracks (Kick, Snare, Clap, Closed Hat, Open Hat, Low Tom,
High Tom, Rim) places PULSES hits as evenly as possible over STEPS, shifted by
ROTATE. Different step counts drift against each other (polymeter).
Global: Rate (1/8 to 1/32, incl. triplets), Swing, Master.
Per track: Pulses, Steps, Rotate, Level, Tune, Decay, Mute.
In Live, click the triangle in the device title bar to show the parameters;
all of them can be automated or mapped to a controller.

Each hit is also sent as a General MIDI drum note on channel 10 for hosts that
accept MIDI from plugins.
