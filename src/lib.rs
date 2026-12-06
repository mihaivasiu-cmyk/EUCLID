//! Euclid Eight: an eight-track Euclidean drum machine.
//!
//! Each track spreads `pulses` hits evenly over `steps` (Bjorklund), rotated by
//! `rotate`, and plays a built-in synthesized drum voice. The sequencer follows
//! the host transport (tempo + song position), so it locks to Ableton's grid.
//! Each hit is also sent as a General MIDI drum note.

use nih_plug::prelude::*;
use nih_plug_egui::EguiState;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

mod editor;
pub mod euclid;
pub mod voices;

use voices::{Voice, GM_NOTES, VOICE_NAMES};

pub const NUM_TRACKS: usize = 8;

/// Default patterns: (pulses, steps, rotate). Same as the web prototype.
const DEFAULTS: [(i32, i32, i32); NUM_TRACKS] = [
    (4, 16, 0),
    (2, 16, 4),
    (3, 8, 2),
    (11, 16, 0),
    (3, 16, 2),
    (3, 7, 0),
    (4, 11, 1),
    (5, 12, 3),
];

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
pub enum Rate {
    #[name = "1/8"]
    Eighth,
    #[name = "1/8T"]
    EighthTriplet,
    #[name = "1/16"]
    Sixteenth,
    #[name = "1/16T"]
    SixteenthTriplet,
    #[name = "1/32"]
    ThirtySecond,
}

impl Rate {
    fn steps_per_beat(self) -> f64 {
        match self {
            Rate::Eighth => 2.0,
            Rate::EighthTriplet => 3.0,
            Rate::Sixteenth => 4.0,
            Rate::SixteenthTriplet => 6.0,
            Rate::ThirtySecond => 8.0,
        }
    }
}

#[derive(Params)]
pub struct TrackParams {
    #[id = "pulses"]
    pub pulses: IntParam,
    #[id = "steps"]
    pub steps: IntParam,
    #[id = "rotate"]
    pub rotate: IntParam,
    #[id = "level"]
    pub level: FloatParam,
    #[id = "tune"]
    pub tune: FloatParam,
    #[id = "decay"]
    pub decay: FloatParam,
    #[id = "mute"]
    pub mute: BoolParam,
}

impl TrackParams {
    fn new(i: usize) -> Self {
        let (p, s, r) = DEFAULTS[i];
        let n = format!("{} {}", i + 1, VOICE_NAMES[i]);
        Self {
            pulses: IntParam::new(format!("{n} Pulses"), p, IntRange::Linear { min: 0, max: 32 }),
            steps: IntParam::new(format!("{n} Steps"), s, IntRange::Linear { min: 1, max: 32 }),
            rotate: IntParam::new(format!("{n} Rotate"), r, IntRange::Linear { min: 0, max: 31 }),
            level: FloatParam::new(format!("{n} Level"), 0.8, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            tune: FloatParam::new(format!("{n} Tune"), 0.0, FloatRange::Linear { min: -12.0, max: 12.0 })
                .with_step_size(1.0)
                .with_unit(" st"),
            decay: FloatParam::new(format!("{n} Decay"), 0.5, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            mute: BoolParam::new(format!("{n} Mute"), false),
        }
    }
}

#[derive(Params)]
pub struct EuclidParams {
    #[persist = "editor-state"]
    pub editor_state: Arc<EguiState>,
    #[id = "rate"]
    pub rate: EnumParam<Rate>,
    #[id = "swing"]
    pub swing: FloatParam,
    #[id = "master"]
    pub master: FloatParam,
    #[nested(array, group = "Track")]
    pub tracks: [TrackParams; NUM_TRACKS],
}

impl Default for EuclidParams {
    fn default() -> Self {
        Self {
            editor_state: editor::default_state(),
            rate: EnumParam::new("Rate", Rate::Sixteenth),
            swing: FloatParam::new("Swing", 0.0, FloatRange::Linear { min: 0.0, max: 0.75 })
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            master: FloatParam::new(
                "Master",
                util::db_to_gain(-2.0),
                FloatRange::Skewed {
                    min: util::db_to_gain(-36.0),
                    max: util::db_to_gain(6.0),
                    factor: FloatRange::gain_skew_factor(-36.0, 6.0),
                },
            )
            .with_smoother(SmoothingStyle::Logarithmic(30.0))
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_gain_to_db(1))
            .with_string_to_value(formatters::s2v_f32_gain_to_db()),
            tracks: std::array::from_fn(TrackParams::new),
        }
    }
}

pub struct EuclidEight {
    params: Arc<EuclidParams>,
    sample_rate: f32,
    voices: [Voice; NUM_TRACKS],
    clock: euclid::StepClock,
    /// Current step for the GUI, -1 while stopped.
    playhead: Arc<AtomicI64>,
    /// Fallback clock for hosts that do not report a song position.
    own_beats: f64,
    /// Samples until each track's MIDI note-off.
    note_off_in: [Option<u32>; NUM_TRACKS],
}

impl Default for EuclidEight {
    fn default() -> Self {
        Self {
            params: Arc::new(EuclidParams::default()),
            sample_rate: 44100.0,
            voices: std::array::from_fn(Voice::new),
            clock: euclid::StepClock::default(),
            playhead: Arc::new(AtomicI64::new(-1)),
            own_beats: 0.0,
            note_off_in: [None; NUM_TRACKS],
        }
    }
}

impl Plugin for EuclidEight {
    const NAME: &'static str = "Euclid Eight";
    const VENDOR: &'static str = "Euclid";
    const URL: &'static str = "https://github.com/mihaivasiu-cmyk/EUCLID";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    // Live only loads instruments that have a MIDI (event) input bus.
    // Incoming notes also trigger the drums (GM drum note numbers).
    const MIDI_INPUT: MidiConfig = MidiConfig::Basic;
    const MIDI_OUTPUT: MidiConfig = MidiConfig::Basic;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        editor::create(self.params.clone(), self.playhead.clone())
    }

    fn initialize(
        &mut self,
        _layout: &AudioIOLayout,
        config: &BufferConfig,
        _ctx: &mut impl InitContext<Self>,
    ) -> bool {
        self.sample_rate = config.sample_rate;
        for v in &mut self.voices {
            v.set_sample_rate(config.sample_rate);
        }
        true
    }

    fn reset(&mut self) {
        for v in &mut self.voices {
            v.reset();
        }
        self.clock.stop();
        self.note_off_in = [None; NUM_TRACKS];
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let transport = context.transport();
        let playing = transport.playing;
        let tempo = transport.tempo.unwrap_or(120.0);
        let host_beats = transport.pos_beats();
        let beats_per_sample = tempo / 60.0 / self.sample_rate as f64;
        let start_beats = host_beats.unwrap_or(self.own_beats);

        let spb = self.params.rate.value().steps_per_beat();
        let swing = self.params.swing.value() as f64;

        if !playing {
            self.clock.stop();
            self.playhead.store(-1, Ordering::Relaxed);
        }

        let mut next_event = context.next_event();
        for (i, channels) in buffer.iter_samples().enumerate() {
            // Incoming MIDI notes play the matching voice
            while let Some(event) = next_event {
                if event.timing() > i as u32 {
                    break;
                }
                if let NoteEvent::NoteOn { note, .. } = event {
                    if let Some(t) = GM_NOTES.iter().position(|&n| n == note) {
                        let p = &self.params.tracks[t];
                        self.voices[t].trigger(p.tune.value(), p.decay.value());
                    }
                }
                next_event = context.next_event();
            }

            // MIDI note-offs
            for t in 0..NUM_TRACKS {
                if let Some(n) = self.note_off_in[t] {
                    if n == 0 {
                        context.send_event(NoteEvent::NoteOff {
                            timing: i as u32,
                            voice_id: None,
                            channel: 9,
                            note: GM_NOTES[t],
                            velocity: 0.0,
                        });
                        self.note_off_in[t] = None;
                    } else {
                        self.note_off_in[t] = Some(n - 1);
                    }
                }
            }

            if playing {
                let beats = start_beats + i as f64 * beats_per_sample;
                if let Some(step) = self.clock.tick(beats, spb, swing) {
                    self.playhead.store(step, Ordering::Relaxed);
                    self.fire(step, i as u32, context);
                }
            }

            let mut out = 0.0f32;
            for (t, v) in self.voices.iter_mut().enumerate() {
                out += v.next() * self.params.tracks[t].level.value();
            }
            // gentle saturation keeps summed hits from clipping hard
            let out = (out * 0.9).tanh() * self.params.master.smoothed.next();
            for s in channels {
                *s = out;
            }
        }

        if playing && host_beats.is_none() {
            self.own_beats = start_beats + buffer.samples() as f64 * beats_per_sample;
        }

        ProcessStatus::KeepAlive
    }
}

impl EuclidEight {
    fn fire(&mut self, step: i64, timing: u32, context: &mut impl ProcessContext<Self>) {
        let gate = (self.sample_rate * 0.05) as u32;
        let params = self.params.clone();
        for t in 0..NUM_TRACKS {
            let p = &params.tracks[t];
            if p.mute.value() {
                continue;
            }
            if euclid::is_hit(p.pulses.value(), p.steps.value(), p.rotate.value(), step) {
                self.voices[t].trigger(p.tune.value(), p.decay.value());
                if self.note_off_in[t].take().is_some() {
                    context.send_event(NoteEvent::NoteOff {
                        timing,
                        voice_id: None,
                        channel: 9,
                        note: GM_NOTES[t],
                        velocity: 0.0,
                    });
                }
                context.send_event(NoteEvent::NoteOn {
                    timing,
                    voice_id: None,
                    channel: 9,
                    note: GM_NOTES[t],
                    velocity: p.level.value().max(0.05),
                });
                self.note_off_in[t] = Some(gate);
            }
        }
    }
}

impl ClapPlugin for EuclidEight {
    const CLAP_ID: &'static str = "com.euclid.euclid-eight";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Eight-track Euclidean drum machine");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::Instrument,
        ClapFeature::DrumMachine,
        ClapFeature::Stereo,
    ];
}

impl Vst3Plugin for EuclidEight {
    // Kept from the original stub so existing Live sets still find the plugin.
    const VST3_CLASS_ID: [u8; 16] = *b"EuclidEight00001";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Instrument, Vst3SubCategory::Drum];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instrument_has_midi_input_for_ableton() {
        // Live rejects VST3 instruments without an event input bus:
        // "plugin has instrument category, but no valid event input bus"
        assert!(!matches!(EuclidEight::MIDI_INPUT, MidiConfig::None));
    }
}

nih_export_clap!(EuclidEight);
nih_export_vst3!(EuclidEight);
