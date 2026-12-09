//! Euclid Eight: an eight-track Euclidean drum machine.
//!
//! Each track spreads `pulses` hits evenly over `steps` (Bjorklund), rotated by
//! `rotate`, and plays a built-in synthesized drum voice. The sequencer follows
//! the host transport (tempo + song position), so it locks to Ableton's grid.
//! Each hit is also sent as a General MIDI drum note. Patterns can be edited
//! hit by hit, and each track can play a sample from disk instead.

use nih_plug::prelude::*;
use nih_plug_egui::EguiState;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU8, Ordering};
use std::sync::Arc;

mod editor;
pub mod euclid;
pub mod fx;
pub mod patterns;
pub mod samples;
pub mod voices;

use samples::SampleSlots;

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
    #[id = "solo"]
    pub solo: BoolParam,
    #[id = "pan"]
    pub pan: FloatParam,
    #[id = "snd_dly"]
    pub send_delay: FloatParam,
    #[id = "snd_rev"]
    pub send_reverb: FloatParam,
    #[id = "snd_flg"]
    pub send_flanger: FloatParam,
    #[id = "snd_cho"]
    pub send_chorus: FloatParam,
    #[id = "snd_flt"]
    pub send_filter: FloatParam,
}

/// Default sends, so the effects can be heard straight away.
const DEFAULT_SENDS: [[f32; NUM_FX]; NUM_TRACKS] = [
    [0.0, 0.0, 0.0, 0.0, 0.0],
    [0.0, 0.35, 0.0, 0.0, 0.0],
    [0.0, 0.25, 0.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 0.0, 0.0],
    [0.3, 0.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 0.3, 0.0],
    [0.25, 0.0, 0.0, 0.0, 0.0],
];
pub const NUM_FX: usize = 5;
pub const FX_NAMES: [&str; NUM_FX] = ["Delay", "Reverb", "Flanger", "Chorus", "LFO Filter"];

fn pct_param(name: String, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage())
}

impl TrackParams {
    pub fn send(&self, fx: usize) -> &FloatParam {
        match fx {
            0 => &self.send_delay,
            1 => &self.send_reverb,
            2 => &self.send_flanger,
            3 => &self.send_chorus,
            _ => &self.send_filter,
        }
    }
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
            solo: BoolParam::new(format!("{n} Solo"), false),
            pan: FloatParam::new(format!("{n} Pan"), 0.0, FloatRange::Linear { min: -1.0, max: 1.0 })
                .with_value_to_string(Arc::new(|v| {
                    if v.abs() < 0.01 { "C".into() } else if v < 0.0 { format!("{:.0}L", -v * 100.0) } else { format!("{:.0}R", v * 100.0) }
                })),
            send_delay: pct_param(format!("{n} Send Delay"), DEFAULT_SENDS[i][0]),
            send_reverb: pct_param(format!("{n} Send Reverb"), DEFAULT_SENDS[i][1]),
            send_flanger: pct_param(format!("{n} Send Flanger"), DEFAULT_SENDS[i][2]),
            send_chorus: pct_param(format!("{n} Send Chorus"), DEFAULT_SENDS[i][3]),
            send_filter: pct_param(format!("{n} Send LFO Filter"), DEFAULT_SENDS[i][4]),
        }
    }
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
pub enum DelayTime {
    #[name = "1/16"]
    Sixteenth,
    #[name = "1/8"]
    Eighth,
    #[name = "1/8 dotted"]
    DottedEighth,
    #[name = "1/4"]
    Quarter,
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
pub enum FilterType {
    #[name = "Low-pass"]
    LowPass,
    #[name = "High-pass"]
    HighPass,
    #[name = "Band-pass"]
    BandPass,
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
pub enum LfoRate {
    #[name = "4 bars"]
    FourBars,
    #[name = "1 bar"]
    OneBar,
    #[name = "1/2"]
    Half,
    #[name = "1/4"]
    Quarter,
    #[name = "1/8"]
    Eighth,
}

/// The five effect returns.
#[derive(Params)]
pub struct FxParams {
    #[id = "dly_on"]
    pub delay_on: BoolParam,
    #[id = "dly_time"]
    pub delay_time: EnumParam<DelayTime>,
    #[id = "dly_fb"]
    pub delay_fb: FloatParam,
    #[id = "dly_tone"]
    pub delay_tone: FloatParam,
    #[id = "dly_ret"]
    pub delay_ret: FloatParam,
    #[id = "rev_on"]
    pub reverb_on: BoolParam,
    #[id = "rev_size"]
    pub reverb_size: FloatParam,
    #[id = "rev_damp"]
    pub reverb_damp: FloatParam,
    #[id = "rev_ret"]
    pub reverb_ret: FloatParam,
    #[id = "flg_on"]
    pub flanger_on: BoolParam,
    #[id = "flg_rate"]
    pub flanger_rate: FloatParam,
    #[id = "flg_depth"]
    pub flanger_depth: FloatParam,
    #[id = "flg_fb"]
    pub flanger_fb: FloatParam,
    #[id = "flg_ret"]
    pub flanger_ret: FloatParam,
    #[id = "cho_on"]
    pub chorus_on: BoolParam,
    #[id = "cho_rate"]
    pub chorus_rate: FloatParam,
    #[id = "cho_depth"]
    pub chorus_depth: FloatParam,
    #[id = "cho_ret"]
    pub chorus_ret: FloatParam,
    #[id = "flt_on"]
    pub filter_on: BoolParam,
    #[id = "flt_type"]
    pub filter_type: EnumParam<FilterType>,
    #[id = "flt_cut"]
    pub filter_cut: FloatParam,
    #[id = "flt_res"]
    pub filter_res: FloatParam,
    #[id = "flt_lrate"]
    pub filter_lrate: EnumParam<LfoRate>,
    #[id = "flt_depth"]
    pub filter_depth: FloatParam,
    #[id = "flt_ret"]
    pub filter_ret: FloatParam,
}

impl FxParams {
    /// Flanger/chorus rate in Hz from the 0..1 knob.
    pub fn flanger_hz(&self) -> f32 {
        0.05 + self.flanger_rate.value() * 3.0
    }
    pub fn chorus_hz(&self) -> f32 {
        0.1 + self.chorus_rate.value() * 3.0
    }
    /// Filter cutoff in Hz from the 0..1 knob (80 Hz .. ~14 kHz).
    pub fn cutoff_hz(&self) -> f32 {
        80.0 * 2f32.powf(self.filter_cut.value() * 7.5)
    }
    pub fn on(&self, fx: usize) -> bool {
        [&self.delay_on, &self.reverb_on, &self.flanger_on, &self.chorus_on, &self.filter_on][fx].value()
    }
    pub fn ret(&self, fx: usize) -> &FloatParam {
        [&self.delay_ret, &self.reverb_ret, &self.flanger_ret, &self.chorus_ret, &self.filter_ret][fx]
    }
}

impl Default for FxParams {
    fn default() -> Self {
        Self {
            delay_on: BoolParam::new("Delay On", true),
            delay_time: EnumParam::new("Delay Time", DelayTime::DottedEighth),
            delay_fb: pct_param("Delay Feedback".into(), 0.45),
            delay_tone: pct_param("Delay Tone".into(), 0.55),
            delay_ret: pct_param("Delay Return".into(), 0.8),
            reverb_on: BoolParam::new("Reverb On", true),
            reverb_size: pct_param("Reverb Size".into(), 0.6),
            reverb_damp: pct_param("Reverb Damping".into(), 0.45),
            reverb_ret: pct_param("Reverb Return".into(), 0.8),
            flanger_on: BoolParam::new("Flanger On", true),
            flanger_rate: pct_param("Flanger Rate".into(), 0.25),
            flanger_depth: pct_param("Flanger Depth".into(), 0.6),
            flanger_fb: pct_param("Flanger Feedback".into(), 0.5),
            flanger_ret: pct_param("Flanger Return".into(), 0.7),
            chorus_on: BoolParam::new("Chorus On", true),
            chorus_rate: pct_param("Chorus Rate".into(), 0.35),
            chorus_depth: pct_param("Chorus Depth".into(), 0.5),
            chorus_ret: pct_param("Chorus Return".into(), 0.7),
            filter_on: BoolParam::new("LFO Filter On", true),
            filter_type: EnumParam::new("LFO Filter Type", FilterType::LowPass),
            filter_cut: pct_param("LFO Filter Cutoff".into(), 0.45),
            filter_res: pct_param("LFO Filter Resonance".into(), 0.35),
            filter_lrate: EnumParam::new("LFO Filter Speed", LfoRate::OneBar),
            filter_depth: pct_param("LFO Filter Depth".into(), 0.6),
            filter_ret: pct_param("LFO Filter Return".into(), 0.8),
        }
    }
}

/// A pattern edited by hand. It applies while pulses, steps and rotate still
/// match the values it was made with; changing any of them returns the track
/// to its Euclidean pattern.
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct CustomPattern {
    pub pulses: i32,
    pub steps: i32,
    pub rotate: i32,
    pub hits: Vec<bool>,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct TrackExtra {
    pub custom: Option<CustomPattern>,
    pub sample_path: Option<String>,
    pub use_sample: bool,
    /// Velocity (0..1) per step. Empty or short means the default for the rest.
    #[serde(default)]
    pub vel: Vec<f32>,
}

/// Default velocity: accent on every 4th step.
pub fn default_vel(k: usize) -> f32 {
    if k % 4 == 0 { 1.0 } else { 0.75 }
}

impl TrackExtra {
    pub fn vel_at(&self, k: usize) -> f32 {
        self.vel.get(k).copied().unwrap_or_else(|| default_vel(k))
    }
    /// Full 32-step velocity list, for editing.
    pub fn vel_full(&self) -> Vec<f32> {
        (0..32).map(|k| self.vel_at(k)).collect()
    }
}

/// Per-track state that isn't an automatable parameter. Saved with the set.
#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct Extras {
    pub tracks: [TrackExtra; NUM_TRACKS],
}

impl Extras {
    /// The custom pattern for a track, if it still applies.
    pub fn custom_for(&self, t: usize, pulses: i32, steps: i32, rotate: i32) -> Option<&CustomPattern> {
        self.tracks[t]
            .custom
            .as_ref()
            .filter(|c| c.pulses == pulses && c.steps == steps && c.rotate == rotate && c.hits.len() == steps as usize)
    }
}

/// Is `step` a hit on track `t`, taking hand edits into account?
pub fn track_hit(p: &TrackParams, custom: Option<&CustomPattern>, step: i64) -> bool {
    let steps = p.steps.value().max(1);
    match custom {
        Some(c) => c.hits[step.rem_euclid(steps as i64) as usize],
        None => euclid::is_hit(p.pulses.value(), steps, p.rotate.value(), step),
    }
}

/// Where the beat clock comes from.
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum ClockSource {
    /// Following Live's transport (Live is playing and Live Sync is on).
    Live,
    /// The plugin's own Play button / spacebar, at the plugin's own tempo.
    Own,
    Stopped,
}

pub fn clock_source(live_playing: bool, live_sync: bool, own_play: bool) -> ClockSource {
    if live_playing && live_sync {
        ClockSource::Live
    } else if own_play {
        ClockSource::Own
    } else {
        ClockSource::Stopped
    }
}

/// State shared between the audio thread and the window.
pub struct Shared {
    /// Current step, -1 while stopped.
    pub playhead: AtomicI64,
    pub playing: AtomicBool,
    /// Tempo in use (Live's while following Live, else the plugin's own).
    pub tempo: AtomicF32,
    /// The plugin's own transport (Play button / spacebar).
    pub own_play: AtomicBool,
    /// True while the plugin is following Live's transport.
    pub following_live: AtomicBool,
    /// Bit per track: the window asks the audio thread to play it once.
    pub audition: AtomicU8,
    pub samples: Arc<SampleSlots>,
}

#[derive(Params)]
pub struct EuclidParams {
    #[persist = "editor-state"]
    pub editor_state: Arc<EguiState>,
    #[persist = "extras"]
    pub extras: Arc<RwLock<Extras>>,
    /// The plugin's own tempo, used when it isn't following Live.
    #[id = "tempo"]
    pub own_tempo: FloatParam,
    /// Follow Live's transport whenever Live is playing.
    #[id = "livesync"]
    pub live_sync: BoolParam,
    #[id = "rate"]
    pub rate: EnumParam<Rate>,
    #[id = "swing"]
    pub swing: FloatParam,
    #[id = "master"]
    pub master: FloatParam,
    #[nested(array, group = "Track")]
    pub tracks: [TrackParams; NUM_TRACKS],
    #[nested(group = "Effects")]
    pub fx: FxParams,
}

impl Default for EuclidParams {
    fn default() -> Self {
        Self {
            editor_state: editor::default_state(),
            extras: Arc::new(RwLock::new(Extras::default())),
            own_tempo: FloatParam::new("Tempo", 120.0, FloatRange::Linear { min: 40.0, max: 240.0 })
                .with_step_size(0.01)
                .with_unit(" BPM")
                .with_value_to_string(Arc::new(|v| format!("{v:.2}"))),
            live_sync: BoolParam::new("Live Sync", true),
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
            fx: FxParams::default(),
        }
    }
}

pub struct EuclidEight {
    params: Arc<EuclidParams>,
    sample_rate: f32,
    voices: [Voice; NUM_TRACKS],
    clock: euclid::StepClock,
    shared: Arc<Shared>,
    /// Fallback clock for hosts that do not report a song position.
    own_beats: f64,
    /// Was the plugin's own clock running in the previous block?
    own_was_running: bool,
    /// Samples until each track's MIDI note-off.
    note_off_in: [Option<u32>; NUM_TRACKS],
    /// Velocity of each track's current hit.
    amp: [f32; NUM_TRACKS],
    delay: fx::Delay,
    reverb: fx::Reverb,
    flanger: fx::Flanger,
    chorus: fx::Chorus,
    filter: fx::LfoFilter,
}

impl Default for EuclidEight {
    fn default() -> Self {
        Self {
            params: Arc::new(EuclidParams::default()),
            sample_rate: 44100.0,
            voices: std::array::from_fn(Voice::new),
            clock: euclid::StepClock::default(),
            shared: Arc::new(Shared {
                playhead: AtomicI64::new(-1),
                playing: AtomicBool::new(false),
                tempo: AtomicF32::new(120.0),
                own_play: AtomicBool::new(false),
                following_live: AtomicBool::new(false),
                audition: AtomicU8::new(0),
                samples: Arc::new(SampleSlots::default()),
            }),
            own_beats: 0.0,
            own_was_running: false,
            note_off_in: [None; NUM_TRACKS],
            amp: [1.0; NUM_TRACKS],
            delay: fx::Delay::default(),
            reverb: fx::Reverb::default(),
            flanger: fx::Flanger::default(),
            chorus: fx::Chorus::default(),
            filter: fx::LfoFilter::default(),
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
        editor::create(self.params.clone(), self.shared.clone())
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
        let sr = config.sample_rate;
        self.delay.prepare(sr);
        self.reverb.prepare(sr);
        self.flanger.prepare(sr);
        self.chorus.prepare(sr);
        self.filter.prepare(sr);
        // Reload samples saved with the set (on a background thread).
        let extras = self.params.extras.read().clone();
        for (t, ex) in extras.tracks.iter().enumerate() {
            if let Some(path) = &ex.sample_path {
                let loaded = self.shared.samples.get(t).map(|s| &s.path == path).unwrap_or(false);
                if !loaded {
                    self.shared.samples.start_load(t, path.into(), |_| {});
                }
            }
        }
        true
    }

    fn reset(&mut self) {
        for v in &mut self.voices {
            v.reset();
        }
        self.clock.stop();
        self.note_off_in = [None; NUM_TRACKS];
        self.delay.reset();
        self.reverb.reset();
        self.flanger.reset();
        self.chorus.reset();
        self.filter.reset();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let transport = context.transport();
        let live_playing = transport.playing;
        let live_sync = self.params.live_sync.value();
        // Live starting takes over from the plugin's own Play.
        if live_playing && live_sync && self.shared.own_play.load(Ordering::Relaxed) {
            self.shared.own_play.store(false, Ordering::Relaxed);
        }
        let source = clock_source(live_playing, live_sync, self.shared.own_play.load(Ordering::Relaxed));
        if source == ClockSource::Own && !self.own_was_running {
            // Own Play pressed: start from bar 1.
            self.own_beats = 0.0;
            self.clock.stop();
        }
        self.own_was_running = source == ClockSource::Own;
        let (playing, tempo, host_beats) = match source {
            ClockSource::Live => (true, transport.tempo.unwrap_or(120.0), transport.pos_beats()),
            ClockSource::Own => (true, self.params.own_tempo.value() as f64, None),
            ClockSource::Stopped => (false, self.params.own_tempo.value() as f64, None),
        };
        self.shared.following_live.store(source == ClockSource::Live, Ordering::Relaxed);
        let beats_per_sample = tempo / 60.0 / self.sample_rate as f64;
        let start_beats = host_beats.unwrap_or(self.own_beats);

        let spb = self.params.rate.value().steps_per_beat();
        let swing = self.params.swing.value() as f64;

        self.shared.playing.store(playing, Ordering::Relaxed);
        self.shared.tempo.store(tempo as f32, Ordering::Relaxed);
        if !playing {
            self.clock.stop();
            self.shared.playhead.store(-1, Ordering::Relaxed);
        }
        let audition = self.shared.audition.swap(0, Ordering::Relaxed);
        for t in 0..NUM_TRACKS {
            if audition & (1 << t) != 0 {
                self.trigger_track(t, 1.0);
            }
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
                        self.trigger_track(t, 1.0);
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
                    self.shared.playhead.store(step, Ordering::Relaxed);
                    self.fire(step, i as u32, context);
                }
            }

            let (mut l, mut r) = (0.0f32, 0.0f32);
            let mut bus = [0.0f32; NUM_FX];
            for (t, v) in self.voices.iter_mut().enumerate() {
                let tp = &self.params.tracks[t];
                let x = v.next() * tp.level.value() * self.amp[t];
                if x == 0.0 {
                    continue;
                }
                let a = (tp.pan.value() + 1.0) * std::f32::consts::FRAC_PI_4;
                l += x * a.cos() * std::f32::consts::SQRT_2;
                r += x * a.sin() * std::f32::consts::SQRT_2;
                for (f, b) in bus.iter_mut().enumerate() {
                    *b += x * tp.send(f).value();
                }
            }
            let fxp = &self.params.fx;
            let beat = 60.0 / tempo as f32;
            let returns = [
                self.delay.process(bus[0], beat * fx::DELAY_BEATS[fxp.delay_time.value() as usize], fxp.delay_fb.value(), fxp.delay_tone.value()),
                self.reverb.process(bus[1], fxp.reverb_size.value(), fxp.reverb_damp.value()),
                self.flanger.process(bus[2], fxp.flanger_hz(), fxp.flanger_depth.value(), fxp.flanger_fb.value()),
                self.chorus.process(bus[3], fxp.chorus_hz(), fxp.chorus_depth.value()),
                self.filter.process(
                    bus[4],
                    [fx::FilterMode::LowPass, fx::FilterMode::HighPass, fx::FilterMode::BandPass][fxp.filter_type.value() as usize],
                    fxp.cutoff_hz(),
                    fxp.filter_res.value(),
                    1.0 / (beat * fx::LFO_BEATS[fxp.filter_lrate.value() as usize]),
                    fxp.filter_depth.value(),
                ),
            ];
            for (f, (rl, rr)) in returns.iter().enumerate() {
                if fxp.on(f) {
                    let g = fxp.ret(f).value();
                    l += rl * g;
                    r += rr * g;
                }
            }
            // gentle saturation keeps summed hits from clipping hard
            let m = self.params.master.smoothed.next();
            let out = [(l * 0.9).tanh() * m, (r * 0.9).tanh() * m];
            for (ch, s) in channels.into_iter().enumerate() {
                *s = out[ch.min(1)];
            }
        }

        if playing && host_beats.is_none() {
            self.own_beats = start_beats + buffer.samples() as f64 * beats_per_sample;
        }

        ProcessStatus::KeepAlive
    }
}

impl EuclidEight {
    /// Play track `t` once: its sample if one is loaded and chosen, else the synth.
    fn trigger_track(&mut self, t: usize, vel: f32) {
        self.amp[t] = vel;
        let p = &self.params.tracks[t];
        let use_sample = self.params.extras.try_read().map(|e| e.tracks[t].use_sample).unwrap_or(false);
        let sample = if use_sample {
            self.shared.samples.slots.try_read().and_then(|s| s[t].clone())
        } else {
            None
        };
        match sample {
            Some(s) => self.voices[t].trigger_sample(s, p.tune.value(), p.decay.value()),
            None => self.voices[t].trigger(p.tune.value(), p.decay.value()),
        }
    }

    fn fire(&mut self, step: i64, timing: u32, context: &mut impl ProcessContext<Self>) {
        let gate = (self.sample_rate * 0.05) as u32;
        let params = self.params.clone();
        let any_solo = params.tracks.iter().any(|p| p.solo.value());
        for t in 0..NUM_TRACKS {
            let p = &params.tracks[t];
            if p.mute.value() || (any_solo && !p.solo.value()) {
                continue;
            }
            let k = step.rem_euclid(p.steps.value().max(1) as i64) as usize;
            let (hit, vel) = match params.extras.try_read() {
                Some(ex) => (
                    track_hit(p, ex.custom_for(t, p.pulses.value(), p.steps.value(), p.rotate.value()), step),
                    ex.tracks[t].vel_at(k),
                ),
                None => (track_hit(p, None, step), default_vel(k)),
            };
            if hit {
                self.trigger_track(t, vel);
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
                    velocity: (vel * p.level.value()).max(0.05),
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
    fn custom_pattern_applies_only_while_settings_match() {
        let params = EuclidParams::default();
        let p = &params.tracks[0]; // Kick: 4 pulses, 16 steps, rotate 0
        let mut ex = Extras::default();
        let mut hits = euclid::pattern(4, 16, 0);
        hits[1] = true; // add a hit on step 2
        ex.tracks[0].custom = Some(CustomPattern { pulses: 5, steps: 16, rotate: 0, hits });
        // pulses param still 4: the edit was made with 5, so it doesn't apply
        assert!(ex.custom_for(0, 4, 16, 0).is_none());
        let c = ex.custom_for(0, 5, 16, 0);
        assert!(c.is_some());
        assert!(track_hit(p, c, 1));
        assert!(track_hit(p, c, 17)); // wraps
        assert!(!track_hit(p, None, 1));
    }

    #[test]
    fn extras_round_trip_through_json() {
        let mut ex = Extras::default();
        ex.tracks[2].sample_path = Some("/Users/me/clap.wav".into());
        ex.tracks[2].use_sample = true;
        ex.tracks[5].custom = Some(CustomPattern { pulses: 1, steps: 3, rotate: 0, hits: vec![true, false, false] });
        let back: Extras = serde_json::from_str(&serde_json::to_string(&ex).unwrap()).unwrap();
        assert_eq!(back.tracks[2].sample_path.as_deref(), Some("/Users/me/clap.wav"));
        assert_eq!(back.tracks[5].custom, ex.tracks[5].custom);
    }

    #[test]
    fn clock_follows_live_or_runs_on_its_own() {
        use ClockSource::*;
        assert_eq!(clock_source(true, true, false), Live);
        assert_eq!(clock_source(true, true, true), Live); // Live wins
        assert_eq!(clock_source(true, false, true), Own); // sync off: own Play
        assert_eq!(clock_source(true, false, false), Stopped);
        assert_eq!(clock_source(false, true, true), Own);
        assert_eq!(clock_source(false, true, false), Stopped);
    }

    #[test]
    fn instrument_has_midi_input_for_ableton() {
        // Live rejects VST3 instruments without an event input bus:
        // "plugin has instrument category, but no valid event input bus"
        assert!(!matches!(EuclidEight::MIDI_INPUT, MidiConfig::None));
    }
}

nih_export_clap!(EuclidEight);
nih_export_vst3!(EuclidEight);
