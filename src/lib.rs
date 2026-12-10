//! Euclid Eight: an eight-track Euclidean drum machine for jamming and arranging.
//!
//! Patterns live in scenes (up to 99 per project); scenes switch on the beat,
//! can be chained into a song, and the "Scene" parameter lets Live record the
//! changes. Each track plays a built-in drum voice or a sample, has per-step
//! velocity, chance and rolls, and sends to six effects. Hits are also sent out
//! as General MIDI drum notes.

use nih_plug::prelude::*;
use nih_plug_egui::EguiState;
use parking_lot::{Mutex, RwLock};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicU16, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::Arc;

pub mod alien;
mod editor;
pub mod euclid;
pub mod fx;
pub mod patterns;
pub mod project;
pub mod samples;
pub mod voices;

use project::{ChainEntry, Project, Rng, Scene, SwitchMode, MAX_CHAIN, MAX_SCENES};
use samples::SampleSlots;
use voices::{Voice, GM_NOTES, VOICE_NAMES};

pub const NUM_TRACKS: usize = 8;
pub const NUM_FX: usize = 6;
pub const FX_NAMES: [&str; NUM_FX] = ["Delay", "Reverb", "Flanger", "Chorus", "LFO Filter", "Granulizer"];
/// Stutter slice lengths in beats: 1/4, 1/8, 1/16, 1/32 notes.
pub const STUTTER_BEATS: [f64; 4] = [1.0, 0.5, 0.25, 0.125];

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
pub enum Rate {
    #[name = "1/16"]
    Sixteenth,
    #[name = "1/8"]
    Eighth,
    #[name = "1/32"]
    ThirtySecond,
    #[name = "1/8T"]
    EighthTriplet,
    #[name = "1/16T"]
    SixteenthTriplet,
}

impl Rate {
    pub fn steps_per_beat(self) -> f64 {
        match self {
            Rate::Sixteenth => 4.0,
            Rate::Eighth => 2.0,
            Rate::ThirtySecond => 8.0,
            Rate::EighthTriplet => 3.0,
            Rate::SixteenthTriplet => 6.0,
        }
    }
}

#[derive(Params)]
pub struct TrackParams {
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
    #[id = "snd_grn"]
    pub send_grain: FloatParam,
}

/// Default sends, so the effects can be heard straight away.
const DEFAULT_SENDS: [[f32; NUM_FX]; NUM_TRACKS] = [
    [0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    [0.0, 0.35, 0.0, 0.0, 0.0, 0.0],
    [0.0, 0.25, 0.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 0.0, 0.0, 0.2],
    [0.3, 0.0, 0.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 0.3, 0.0, 0.0],
    [0.25, 0.0, 0.0, 0.0, 0.0, 0.0],
];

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
            4 => &self.send_filter,
            _ => &self.send_grain,
        }
    }
    fn new(i: usize) -> Self {
        let n = format!("{} {}", i + 1, VOICE_NAMES[i]);
        Self {
            level: pct_param(format!("{n} Level"), 0.8),
            tune: FloatParam::new(format!("{n} Pitch"), 0.0, FloatRange::Linear { min: -12.0, max: 12.0 })
                .with_step_size(1.0)
                .with_unit(" st"),
            decay: pct_param(format!("{n} Length"), 0.5),
            mute: BoolParam::new(format!("{n} Mute"), false),
            solo: BoolParam::new(format!("{n} Solo"), false),
            pan: FloatParam::new(format!("{n} Pan"), 0.0, FloatRange::Linear { min: -1.0, max: 1.0 }).with_value_to_string(Arc::new(|v| {
                if v.abs() < 0.01 {
                    "C".into()
                } else if v < 0.0 {
                    format!("{:.0}L", -v * 100.0)
                } else {
                    format!("{:.0}R", v * 100.0)
                }
            })),
            send_delay: pct_param(format!("{n} Send Delay"), DEFAULT_SENDS[i][0]),
            send_reverb: pct_param(format!("{n} Send Reverb"), DEFAULT_SENDS[i][1]),
            send_flanger: pct_param(format!("{n} Send Flanger"), DEFAULT_SENDS[i][2]),
            send_chorus: pct_param(format!("{n} Send Chorus"), DEFAULT_SENDS[i][3]),
            send_filter: pct_param(format!("{n} Send LFO Filter"), DEFAULT_SENDS[i][4]),
            send_grain: pct_param(format!("{n} Send Granulizer"), DEFAULT_SENDS[i][5]),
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

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
pub enum GrainPitch {
    #[name = "Same"]
    Same,
    #[name = "+1 oct"]
    Up,
    #[name = "-1 oct"]
    Down,
    #[name = "Random"]
    Random,
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
pub enum SmokeMode {
    #[name = "Tape"]
    Tape,
    #[name = "Tube"]
    Tube,
    #[name = "Fold"]
    Fold,
    #[name = "Crush"]
    Crush,
}

/// The alien pad: three master effects (0 lasers, 1 smoke, 2 grace).
#[derive(Params)]
pub struct AlienParams {
    #[id = "las_on"]
    pub las_on: BoolParam,
    #[id = "las_x"]
    pub las_x: FloatParam,
    #[id = "las_y"]
    pub las_y: FloatParam,
    #[id = "smk_on"]
    pub smk_on: BoolParam,
    #[id = "smk_x"]
    pub smk_x: FloatParam,
    #[id = "smk_y"]
    pub smk_y: FloatParam,
    #[id = "grc_on"]
    pub grc_on: BoolParam,
    #[id = "grc_x"]
    pub grc_x: FloatParam,
    #[id = "grc_y"]
    pub grc_y: FloatParam,
    #[id = "smk_mode"]
    pub smoke_mode: EnumParam<SmokeMode>,
    #[id = "latch"]
    pub latch: BoolParam,
    #[id = "fade"]
    pub fade: FloatParam,
}

fn pad_axis(name: &str) -> FloatParam {
    FloatParam::new(name, 0.0, FloatRange::Linear { min: -1.0, max: 1.0 }).with_value_to_string(formatters::v2s_f32_rounded(2))
}

impl AlienParams {
    pub fn on(&self, i: usize) -> &BoolParam {
        [&self.las_on, &self.smk_on, &self.grc_on][i]
    }
    pub fn x(&self, i: usize) -> &FloatParam {
        [&self.las_x, &self.smk_x, &self.grc_x][i]
    }
    pub fn y(&self, i: usize) -> &FloatParam {
        [&self.las_y, &self.smk_y, &self.grc_y][i]
    }
}

impl Default for AlienParams {
    fn default() -> Self {
        Self {
            las_on: BoolParam::new("Lasers On", false),
            las_x: pad_axis("Lasers X"),
            las_y: pad_axis("Lasers Y"),
            smk_on: BoolParam::new("Smoke On", false),
            smk_x: pad_axis("Smoke X"),
            smk_y: pad_axis("Smoke Y"),
            grc_on: BoolParam::new("Grace On", false),
            grc_x: pad_axis("Grace X"),
            grc_y: pad_axis("Grace Y"),
            smoke_mode: EnumParam::new("Smoke Mode", SmokeMode::Tube),
            latch: BoolParam::new("Latch", false),
            fade: FloatParam::new("Fade", 2.2, FloatRange::Skewed { min: 0.1, max: 12.0, factor: 0.4 })
                .with_unit(" s")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
        }
    }
}

/// The six effect returns. "On" off = KILL.
#[derive(Params)]
pub struct FxParams {
    #[id = "dly_on"]
    pub delay_on: BoolParam,
    #[id = "dly_frz"]
    pub delay_freeze: BoolParam,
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
    #[id = "grn_on"]
    pub grain_on: BoolParam,
    #[id = "grn_frz"]
    pub grain_freeze: BoolParam,
    #[id = "grn_size"]
    pub grain_size: FloatParam,
    #[id = "grn_spread"]
    pub grain_spread: FloatParam,
    #[id = "grn_pitch"]
    pub grain_pitch: EnumParam<GrainPitch>,
    #[id = "grn_ret"]
    pub grain_ret: FloatParam,
}

impl FxParams {
    pub fn flanger_hz(&self) -> f32 {
        0.05 + self.flanger_rate.value() * 3.0
    }
    pub fn chorus_hz(&self) -> f32 {
        0.1 + self.chorus_rate.value() * 3.0
    }
    pub fn cutoff_hz(&self) -> f32 {
        80.0 * 2f32.powf(self.filter_cut.value() * 7.5)
    }
    pub fn on_param(&self, fx: usize) -> &BoolParam {
        [&self.delay_on, &self.reverb_on, &self.flanger_on, &self.chorus_on, &self.filter_on, &self.grain_on][fx]
    }
    pub fn on(&self, fx: usize) -> bool {
        self.on_param(fx).value()
    }
    pub fn ret(&self, fx: usize) -> &FloatParam {
        [&self.delay_ret, &self.reverb_ret, &self.flanger_ret, &self.chorus_ret, &self.filter_ret, &self.grain_ret][fx]
    }
    pub fn freeze_param(&self, fx: usize) -> Option<&BoolParam> {
        match fx {
            0 => Some(&self.delay_freeze),
            5 => Some(&self.grain_freeze),
            _ => None,
        }
    }
}

impl Default for FxParams {
    fn default() -> Self {
        Self {
            delay_on: BoolParam::new("Delay On", true),
            delay_freeze: BoolParam::new("Delay Freeze", false),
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
            grain_on: BoolParam::new("Granulizer On", true),
            grain_freeze: BoolParam::new("Granulizer Freeze", false),
            grain_size: pct_param("Granulizer Size".into(), 0.35),
            grain_spread: pct_param("Granulizer Spread".into(), 0.55),
            grain_pitch: EnumParam::new("Granulizer Pitch", GrainPitch::Same),
            grain_ret: pct_param("Granulizer Return".into(), 0.7),
        }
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

// ---------- controls that keys / MIDI notes can play ----------
// Hold controls are bits in `Shared::holds_*`; the rest are action codes.
pub const HOLD_FILL: u64 = 1;
pub const HOLD_STUTTER: u64 = 2;
pub fn hold_throw(t: usize, fx: usize) -> u64 {
    1 << (4 + t * NUM_FX + fx)
}

/// Action codes (u16) for assigned keys and MIDI notes.
pub mod act {
    pub const PLAY: u16 = 1;
    pub const FILL: u16 = 2;
    pub const STUTTER: u16 = 3;
    pub const MUTATE: u16 = 4;
    pub const SUGGEST: u16 = 5;
    pub const UNDO: u16 = 6;
    pub const SONG: u16 = 7;
    pub const MUTE_ALL: u16 = 8;
    pub const SRATE: u16 = 10; // + 0..3
    pub const MUTE: u16 = 20; // + track
    pub const SOLO: u16 = 30;
    pub const FX: u16 = 40;
    pub const KILL: u16 = 50; // + fx
    pub const FREEZE: u16 = 60;
    pub const THROW: u16 = 100; // + t*6 + fx
    pub const SCENE: u16 = 200; // + scene
}

/// The control id used in saved key maps ("fill", "scene3", "throw1-2"…) to an action code.
pub fn action_code(id: &str) -> u16 {
    let num = |p: &str| id.strip_prefix(p).and_then(|r| r.parse::<u16>().ok());
    match id {
        "play" => act::PLAY,
        "fill" => act::FILL,
        "stutter" => act::STUTTER,
        "mutate" => act::MUTATE,
        "suggest" => act::SUGGEST,
        "undo" => act::UNDO,
        "song" => act::SONG,
        "muteall" => act::MUTE_ALL,
        _ => {
            if let Some(rest) = id.strip_prefix("throw") {
                let mut it = rest.split('-');
                if let (Some(Ok(t)), Some(Ok(f))) = (it.next().map(str::parse::<u16>), it.next().map(str::parse::<u16>)) {
                    return act::THROW + t * NUM_FX as u16 + f;
                }
                return 0;
            }
            for (p, base) in [("scene", act::SCENE), ("srate", act::SRATE), ("mute", act::MUTE), ("solo", act::SOLO), ("fx", act::FX), ("kill", act::KILL), ("freeze", act::FREEZE)] {
                if let Some(n) = num(p) {
                    return base + n;
                }
            }
            0
        }
    }
}

/// State shared between the audio thread and the window.
pub struct Shared {
    pub playing: AtomicBool,
    pub tempo: AtomicF32,
    pub own_play: AtomicBool,
    pub following_live: AtomicBool,
    pub audition: AtomicU8,
    pub samples: Arc<SampleSlots>,
    /// Scene being edited / playing, and the queued one (-1: none).
    pub cur_scene: AtomicUsize,
    pub pending: AtomicI32,
    /// Ask for a scene (-1: none). Stopped: switches at once; playing: queues it.
    pub request: AtomicI32,
    /// Steps since the scene started (-1 while stopped).
    pub scene_tick: AtomicI64,
    pub chain_pos: AtomicUsize,
    /// Jump the song to this entry (-1: none).
    pub chain_jump: AtomicI32,
    /// Held controls from the window and from MIDI notes.
    pub holds_gui: AtomicU64,
    pub holds_midi: AtomicU64,
    pub stutter_rate: AtomicU8,
    pub stutter_active: AtomicBool,
    /// MIDI note -> action code, built by the window from the project's key map.
    pub note_map: [AtomicU16; 128],
    /// Actions from MIDI notes that the window carries out (mute, mutate…).
    pub actions: Mutex<Vec<u16>>,
    /// How much of each alien effect is sounding (0..1), and the output level, for the animations.
    pub alien_env: [AtomicF32; 3],
    pub out_level: AtomicF32,
    /// Sample editor audition: play track (-1 none) from a work position (<0: from the in point),
    /// looping or not; stop; and where it's playing (<0: not playing).
    pub ed_play: AtomicI32,
    pub ed_from: AtomicF32,
    pub ed_loop: AtomicBool,
    pub ed_stop: AtomicBool,
    pub ed_track: AtomicI32,
    pub ed_pos: AtomicF32,
}

impl Default for Shared {
    fn default() -> Self {
        Shared {
            playing: AtomicBool::new(false),
            tempo: AtomicF32::new(120.0),
            own_play: AtomicBool::new(false),
            following_live: AtomicBool::new(false),
            audition: AtomicU8::new(0),
            samples: Arc::new(SampleSlots::default()),
            cur_scene: AtomicUsize::new(0),
            pending: AtomicI32::new(-1),
            request: AtomicI32::new(-1),
            scene_tick: AtomicI64::new(-1),
            chain_pos: AtomicUsize::new(0),
            chain_jump: AtomicI32::new(-1),
            holds_gui: AtomicU64::new(0),
            holds_midi: AtomicU64::new(0),
            stutter_rate: AtomicU8::new(1),
            stutter_active: AtomicBool::new(false),
            note_map: std::array::from_fn(|_| AtomicU16::new(0)),
            actions: Mutex::new(Vec::with_capacity(64)),
            alien_env: std::array::from_fn(|_| AtomicF32::new(0.0)),
            out_level: AtomicF32::new(0.0),
            ed_play: AtomicI32::new(-1),
            ed_from: AtomicF32::new(-1.0),
            ed_loop: AtomicBool::new(false),
            ed_stop: AtomicBool::new(false),
            ed_track: AtomicI32::new(-1),
            ed_pos: AtomicF32::new(-1.0),
        }
    }
}

impl Shared {
    pub fn holds(&self) -> u64 {
        self.holds_gui.load(Ordering::Relaxed) | self.holds_midi.load(Ordering::Relaxed)
    }
}

#[derive(Params)]
pub struct EuclidParams {
    #[persist = "editor-state"]
    pub editor_state: Arc<EguiState>,
    #[persist = "project"]
    pub project: Arc<RwLock<Project>>,
    /// The scene to play. Live records changes as automation.
    #[id = "scene"]
    pub scene: IntParam,
    #[id = "tempo"]
    pub own_tempo: FloatParam,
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
    #[nested(group = "Alien")]
    pub alien: AlienParams,
}

impl Default for EuclidParams {
    fn default() -> Self {
        Self {
            editor_state: editor::default_state(),
            project: Arc::new(RwLock::new(Project::default())),
            scene: IntParam::new("Scene", 1, IntRange::Linear { min: 1, max: MAX_SCENES as i32 }),
            own_tempo: FloatParam::new("Tempo", 120.0, FloatRange::Linear { min: 40.0, max: 240.0 })
                .with_step_size(0.01)
                .with_unit(" BPM")
                .with_value_to_string(Arc::new(|v| format!("{v:.2}"))),
            live_sync: BoolParam::new("Live Sync", true),
            rate: EnumParam::new("Step Length", Rate::Sixteenth),
            swing: FloatParam::new("Swing", 0.0, FloatRange::Linear { min: 0.0, max: 0.75 })
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            master: FloatParam::new(
                "Master",
                util::db_to_gain(-2.0),
                FloatRange::Skewed { min: util::db_to_gain(-36.0), max: util::db_to_gain(6.0), factor: FloatRange::gain_skew_factor(-36.0, 6.0) },
            )
            .with_smoother(SmoothingStyle::Logarithmic(30.0))
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_gain_to_db(1))
            .with_string_to_value(formatters::s2v_f32_gain_to_db()),
            tracks: std::array::from_fn(TrackParams::new),
            fx: FxParams::default(),
            alien: AlienParams::default(),
        }
    }
}

/// What the audio thread copies from the project each block (no allocation).
#[derive(Clone, Copy)]
struct Snap {
    cur: Option<Scene>,
    pending: Option<Scene>,
    chain: [ChainEntry; MAX_CHAIN],
    chain_scenes: [Option<Scene>; MAX_CHAIN],
    chain_len: usize,
    chain_on: bool,
    song_from: usize,
    switch: SwitchMode,
    use_sample: [bool; NUM_TRACKS],
    fx_on: [bool; NUM_TRACKS],
    stut: [bool; NUM_TRACKS],
    edit: [project::SampleEdit; NUM_TRACKS],
}

/// One logged hit, for stutter: where it fell (in beats), which track, how hard.
#[derive(Clone, Copy, Default)]
struct Logged {
    beat: f64,
    track: u8,
    vel: f32,
}

#[derive(Default)]
struct Stutter {
    on: bool,
    /// Where repeats begin (beats) and where the current repeat starts.
    b: f64,
    r: f64,
    slice: f64,
    evs: [(f64, u8, f32); 16],
    n: usize,
    idx: usize,
    captured: bool,
}

pub struct EuclidEight {
    params: Arc<EuclidParams>,
    sample_rate: f32,
    voices: [Voice; NUM_TRACKS],
    clock: euclid::StepClock,
    shared: Arc<Shared>,
    own_beats: f64,
    own_was_running: bool,
    was_playing: bool,
    note_off_in: [Option<u32>; NUM_TRACKS],
    amp: [f32; NUM_TRACKS],
    delay: fx::Delay,
    reverb: fx::Reverb,
    flanger: fx::Flanger,
    chorus: fx::Chorus,
    filter: fx::LfoFilter,
    grain: fx::Granulizer,
    alien: alien::Alien,
    snap: Option<Box<Snap>>,
    cur: usize,
    pending: Option<usize>,
    scene_tick: i64,
    chain_pos: usize,
    chain_rep: u32,
    last_scene_param: i32,
    rng: Rng,
    /// Rolls still to play: (samples to wait, track, velocity).
    rolls: [(u32, u8, f32); 32],
    log: [Logged; 256],
    log_w: usize,
    st: Stutter,
}

impl Default for EuclidEight {
    fn default() -> Self {
        Self {
            params: Arc::new(EuclidParams::default()),
            sample_rate: 44100.0,
            voices: std::array::from_fn(Voice::new),
            clock: euclid::StepClock::default(),
            shared: Arc::new(Shared::default()),
            own_beats: 0.0,
            own_was_running: false,
            was_playing: false,
            note_off_in: [None; NUM_TRACKS],
            amp: [1.0; NUM_TRACKS],
            delay: fx::Delay::default(),
            reverb: fx::Reverb::default(),
            flanger: fx::Flanger::default(),
            chorus: fx::Chorus::default(),
            filter: fx::LfoFilter::default(),
            grain: fx::Granulizer::default(),
            alien: alien::Alien::default(),
            snap: None,
            cur: 0,
            pending: None,
            scene_tick: -1,
            chain_pos: 0,
            chain_rep: 0,
            last_scene_param: 1,
            rng: Rng(0x9E37_79B9),
            rolls: [(0, 255, 0.0); 32],
            log: [Logged::default(); 256],
            log_w: 0,
            st: Stutter::default(),
        }
    }
}

impl Plugin for EuclidEight {
    const NAME: &'static str = "Euclid Eight";
    const VENDOR: &'static str = "Euclid";
    const URL: &'static str = "https://github.com/mihaivasiu-cmyk/EUCLID";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] =
        &[AudioIOLayout { main_input_channels: None, main_output_channels: NonZeroU32::new(2), ..AudioIOLayout::const_default() }];

    // Live only loads instruments that have a MIDI (event) input bus. Incoming
    // notes play assigned controls, or the drums (GM drum note numbers).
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

    fn initialize(&mut self, _layout: &AudioIOLayout, config: &BufferConfig, _ctx: &mut impl InitContext<Self>) -> bool {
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
        self.grain.prepare(sr);
        self.alien.prepare(sr);
        // The project saved with the set: repair it, start on its scene, reload its samples.
        let proj = {
            let mut p = self.params.project.write();
            p.repair();
            p.clone()
        };
        self.cur = proj.cur;
        self.shared.cur_scene.store(proj.cur, Ordering::Relaxed);
        self.last_scene_param = self.params.scene.value();
        self.snap = Some(Box::new(take_snap(&proj, self.cur, None)));
        for (t, ts) in proj.tracks.iter().enumerate() {
            if let Some(path) = &ts.sample_path {
                let loaded = self.shared.samples.get(t).map(|s| &s.path == path).unwrap_or(false);
                if !loaded {
                    self.shared.samples.start_load(t, path.into(), |_| {});
                }
            }
        }
        rebuild_note_map(&proj, &self.shared);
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
        self.grain.reset();
        self.alien.reset();
        self.rolls = [(0, 255, 0.0); 32];
        self.st = Stutter::default();
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let transport = context.transport();
        let live_playing = transport.playing;
        let live_sync = self.params.live_sync.value();
        if live_playing && live_sync && self.shared.own_play.load(Ordering::Relaxed) {
            self.shared.own_play.store(false, Ordering::Relaxed);
        }
        let source = clock_source(live_playing, live_sync, self.shared.own_play.load(Ordering::Relaxed));
        if source == ClockSource::Own && !self.own_was_running {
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

        // Scene requests: from the window, or from Live moving the Scene parameter.
        let sp = self.params.scene.value();
        if sp != self.last_scene_param {
            self.last_scene_param = sp;
            self.shared.request.store(sp - 1, Ordering::Relaxed);
        }
        let req = self.shared.request.swap(-1, Ordering::Relaxed);
        let jump = self.shared.chain_jump.swap(-1, Ordering::Relaxed);
        if jump >= 0 && playing {
            self.chain_pos = jump as usize;
            self.chain_rep = 0;
        }
        // Copy what's needed from the project (never blocks the audio thread).
        if let Some(p) = self.params.project.try_read() {
            if req >= 0 && (req as usize) < MAX_SCENES && p.scenes[req as usize].is_some() {
                let r = req as usize;
                if !playing {
                    self.cur = r;
                    self.pending = None;
                } else if r == self.cur {
                    self.pending = None;
                } else {
                    self.pending = Some(r);
                }
            }
            if p.scenes[self.cur].is_none() {
                self.cur = p.cur;
            }
            let snap = take_snap(&p, self.cur, self.pending);
            match &mut self.snap {
                Some(b) => **b = snap,
                None => self.snap = Some(Box::new(snap)),
            }
        }

        // Starting: from the top of the scene (or the song's chosen entry).
        if playing && !self.was_playing {
            self.scene_tick = 0;
            self.chain_rep = 0;
            self.clock.stop();
            if let Some(s) = &self.snap {
                if s.chain_on && s.chain_len > 0 {
                    self.chain_pos = s.song_from.min(s.chain_len - 1);
                    if s.chain_scenes[self.chain_pos].is_some() {
                        self.cur = s.chain[self.chain_pos].scene;
                        self.pending = None;
                    }
                }
            }
            if let Some(p) = self.pending.take() {
                self.cur = p;
            }
            self.refresh_snap_cur();
            self.st = Stutter::default();
        }
        if !playing {
            self.clock.stop();
            self.scene_tick = -1;
            self.st.on = false;
        }
        self.was_playing = playing;

        let audition = self.shared.audition.swap(0, Ordering::Relaxed);
        for t in 0..NUM_TRACKS {
            if audition & (1 << t) != 0 {
                self.trigger_track(t, 1.0);
            }
        }

        // the sample editor's audition: plays the kept part in full, through the track
        let ep = self.shared.ed_play.swap(-1, Ordering::Relaxed);
        if self.shared.ed_stop.swap(false, Ordering::Relaxed) {
            if let Ok(t) = usize::try_from(self.shared.ed_track.swap(-1, Ordering::Relaxed)) {
                if t < NUM_TRACKS {
                    self.voices[t].stop();
                }
            }
        }
        if let Ok(t) = usize::try_from(ep) {
            if t < NUM_TRACKS {
                if let Some(s) = self.shared.samples.slots.try_read().and_then(|s| s[t].clone()) {
                    let e = self.snap.as_ref().map(|s| s.edit[t]).unwrap_or_default();
                    let from = self.shared.ed_from.load(Ordering::Relaxed);
                    let looping = self.shared.ed_loop.load(Ordering::Relaxed);
                    self.amp[t] = 1.0;
                    self.voices[t].trigger_edited(s, self.params.tracks[t].tune.value(), 1.0, &e, (from >= 0.0).then_some(from), looping);
                    self.shared.ed_track.store(t as i32, Ordering::Relaxed);
                }
            }
        }

        let holds = self.shared.holds();
        // the granulizer sleeps unless something is sent to it (or it's frozen)
        let grain_active = self.params.fx.grain_on.value()
            && (self.params.fx.grain_freeze.value()
                || (0..NUM_TRACKS).any(|t| {
                    holds & hold_throw(t, 5) != 0
                        || (self.snap.as_ref().map(|s| s.fx_on[t]).unwrap_or(true) && self.params.tracks[t].send_grain.value() > 0.0)
                }));
        let ap = &self.params.alien;
        let al_tg = alien::Targets {
            on: std::array::from_fn(|i| ap.on(i).value()),
            x: std::array::from_fn(|i| ap.x(i).value()),
            y: std::array::from_fn(|i| ap.y(i).value()),
            smoke_mode: ap.smoke_mode.value() as usize,
            fade: ap.fade.value(),
            beat_s: (60.0 / tempo) as f32,
        };
        self.alien.block(&al_tg, buffer.samples() as f32 / self.sample_rate);
        let mut peak = 0.0f32;
        let st_rate = self.shared.stutter_rate.load(Ordering::Relaxed).min(3) as usize;
        let mut next_event = context.next_event();
        for (i, channels) in buffer.iter_samples().enumerate() {
            while let Some(event) = next_event {
                if event.timing() > i as u32 {
                    break;
                }
                match event {
                    NoteEvent::NoteOn { note, velocity, .. } if velocity > 0.0 => self.note(note, true, playing),
                    NoteEvent::NoteOn { note, .. } | NoteEvent::NoteOff { note, .. } => self.note(note, false, playing),
                    _ => {}
                }
                next_event = context.next_event();
            }

            for t in 0..NUM_TRACKS {
                if let Some(n) = self.note_off_in[t] {
                    if n == 0 {
                        context.send_event(NoteEvent::NoteOff { timing: i as u32, voice_id: None, channel: 9, note: GM_NOTES[t], velocity: 0.0 });
                        self.note_off_in[t] = None;
                    } else {
                        self.note_off_in[t] = Some(n - 1);
                    }
                }
            }

            // rolls waiting to play
            for r in 0..self.rolls.len() {
                let (wait, t, v) = self.rolls[r];
                if t == 255 {
                    continue;
                }
                if wait == 0 {
                    self.trigger_track(t as usize, v);
                    self.rolls[r].1 = 255;
                } else {
                    self.rolls[r].0 = wait - 1;
                }
            }

            if playing {
                let beats = start_beats + i as f64 * beats_per_sample;
                self.run_stutter(beats, holds & HOLD_STUTTER != 0, st_rate);
                if self.clock.tick(beats, spb, swing).is_some() {
                    let step_samples = ((1.0 / spb) / beats_per_sample) as u32;
                    self.step(beats, step_samples, holds & HOLD_FILL != 0, spb, i as u32, context);
                }
            }

            // mix: pan, sends (FX switch, throws), six returns
            let fx_on = self.snap.as_ref().map(|s| s.fx_on).unwrap_or([true; NUM_TRACKS]);
            let (mut l, mut r) = (0.0f32, 0.0f32);
            let mut bus = [0.0f32; NUM_FX];
            let any_solo = self.params.tracks.iter().any(|p| p.solo.value());
            for (t, v) in self.voices.iter_mut().enumerate() {
                let tp = &self.params.tracks[t];
                let quiet = tp.mute.value() || (any_solo && !tp.solo.value());
                let x = v.next() * tp.level.value() * self.amp[t] * if quiet { 0.0 } else { 1.0 };
                if x == 0.0 {
                    continue;
                }
                let a = (tp.pan.value() + 1.0) * std::f32::consts::FRAC_PI_4;
                l += x * a.cos() * std::f32::consts::SQRT_2;
                r += x * a.sin() * std::f32::consts::SQRT_2;
                for (f, b) in bus.iter_mut().enumerate() {
                    let send = if holds & hold_throw(t, f) != 0 {
                        1.0
                    } else if fx_on[t] {
                        tp.send(f).value()
                    } else {
                        0.0
                    };
                    *b += x * send;
                }
            }
            let fxp = &self.params.fx;
            let beat = 60.0 / tempo as f32;
            let dfrz = fxp.delay_freeze.value();
            let gfrz = fxp.grain_freeze.value();
            let returns = [
                self.delay.process(
                    if dfrz { 0.0 } else { bus[0] },
                    beat * fx::DELAY_BEATS[fxp.delay_time.value() as usize],
                    if dfrz { 1.105 } else { fxp.delay_fb.value() },
                    if dfrz { 1.0 } else { fxp.delay_tone.value() },
                ),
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
                self.grain.process(bus[5], fxp.grain_size.value(), fxp.grain_spread.value(), fxp.grain_pitch.value() as usize, gfrz, grain_active),
            ];
            for (f, (rl, rr)) in returns.iter().enumerate() {
                if fxp.on(f) {
                    let g = fxp.ret(f).value();
                    l += rl * g;
                    r += rr * g;
                }
            }
            let (l, r) = self.alien.process(l, r, &al_tg);
            let m = self.params.master.smoothed.next();
            let out = [(l * 0.9).tanh() * m, (r * 0.9).tanh() * m];
            peak = peak.max(out[0].abs()).max(out[1].abs());
            for (ch, s) in channels.into_iter().enumerate() {
                *s = out[ch.min(1)];
            }
        }

        if playing && host_beats.is_none() {
            self.own_beats = start_beats + buffer.samples() as f64 * beats_per_sample;
        }
        self.shared.cur_scene.store(self.cur, Ordering::Relaxed);
        self.shared.pending.store(self.pending.map(|p| p as i32).unwrap_or(-1), Ordering::Relaxed);
        self.shared.scene_tick.store(if playing { self.scene_tick - 1 } else { -1 }, Ordering::Relaxed);
        self.shared.chain_pos.store(self.chain_pos, Ordering::Relaxed);
        self.shared.stutter_active.store(self.st.on, Ordering::Relaxed);
        let et = self.shared.ed_track.load(Ordering::Relaxed);
        let pos = usize::try_from(et).ok().filter(|&t| t < NUM_TRACKS).and_then(|t| self.voices[t].sample_pos());
        self.shared.ed_pos.store(pos.unwrap_or(-1.0), Ordering::Relaxed);
        if pos.is_none() && et >= 0 {
            self.shared.ed_track.store(-1, Ordering::Relaxed);
        }
        for i in 0..3 {
            self.shared.alien_env[i].store(self.alien.pts[i].env, Ordering::Relaxed);
        }
        let lv = self.shared.out_level.load(Ordering::Relaxed);
        self.shared.out_level.store(if peak > lv { peak } else { lv * 0.9 }, Ordering::Relaxed);
        ProcessStatus::KeepAlive
    }
}

/// Copy what the audio thread needs from the project.
fn take_snap(p: &Project, cur: usize, pending: Option<usize>) -> Snap {
    let mut chain = [ChainEntry { scene: 0, repeats: 1 }; MAX_CHAIN];
    let mut chain_scenes = [None; MAX_CHAIN];
    let n = p.chain.len().min(MAX_CHAIN);
    for i in 0..n {
        chain[i] = p.chain[i];
        chain_scenes[i] = p.scenes.get(p.chain[i].scene).copied().flatten();
    }
    Snap {
        cur: p.scenes.get(cur).copied().flatten(),
        pending: pending.and_then(|i| p.scenes.get(i).copied().flatten()),
        chain,
        chain_scenes,
        chain_len: n,
        chain_on: p.chain_on,
        song_from: p.song_from,
        switch: p.switch,
        use_sample: std::array::from_fn(|t| p.tracks[t].use_sample),
        fx_on: std::array::from_fn(|t| p.tracks[t].fx_on),
        stut: std::array::from_fn(|t| p.tracks[t].stut),
        edit: std::array::from_fn(|t| p.tracks[t].edit),
    }
}

/// Fill the note -> action table from the project's key map ("n:36" -> "fill").
pub fn rebuild_note_map(p: &Project, shared: &Shared) {
    for a in shared.note_map.iter() {
        a.store(0, Ordering::Relaxed);
    }
    for (k, id) in &p.keys {
        if let Some(n) = k.strip_prefix("n:").and_then(|n| n.parse::<usize>().ok()) {
            if n < 128 {
                shared.note_map[n].store(action_code(id), Ordering::Relaxed);
            }
        }
    }
}

impl EuclidEight {
    /// After `cur` changed: use the pending or chain copy if the snapshot doesn't hold it.
    fn refresh_snap_cur(&mut self) {
        let cur = self.cur;
        if let Some(p) = self.params.project.try_read() {
            if let Some(s) = &mut self.snap {
                s.cur = p.scenes.get(cur).copied().flatten();
            }
        }
    }

    /// An incoming MIDI note: an assigned control, or play the matching drum.
    fn note(&mut self, note: u8, down: bool, playing: bool) {
        let code = self.shared.note_map[note as usize & 127].load(Ordering::Relaxed);
        if code == 0 {
            if down {
                if let Some(t) = GM_NOTES.iter().position(|&n| n == note) {
                    self.trigger_track(t, 1.0);
                }
            }
            return;
        }
        let set_hold = |bit: u64| {
            if down {
                self.shared.holds_midi.fetch_or(bit, Ordering::Relaxed);
            } else {
                self.shared.holds_midi.fetch_and(!bit, Ordering::Relaxed);
            }
        };
        match code {
            act::FILL => set_hold(HOLD_FILL),
            act::STUTTER => set_hold(HOLD_STUTTER),
            c if (act::THROW..act::THROW + (NUM_TRACKS * NUM_FX) as u16).contains(&c) => {
                let i = (c - act::THROW) as usize;
                set_hold(hold_throw(i / NUM_FX, i % NUM_FX));
            }
            _ if !down => {}
            act::PLAY => {
                let v = self.shared.own_play.load(Ordering::Relaxed);
                self.shared.own_play.store(!v, Ordering::Relaxed);
            }
            c if (act::SRATE..act::SRATE + 4).contains(&c) => self.shared.stutter_rate.store((c - act::SRATE) as u8, Ordering::Relaxed),
            c if (act::SCENE..act::SCENE + MAX_SCENES as u16).contains(&c) => {
                let _ = playing;
                self.shared.request.store((c - act::SCENE) as i32, Ordering::Relaxed);
            }
            c => {
                if let Some(mut q) = self.shared.actions.try_lock() {
                    if q.len() < q.capacity() {
                        q.push(c);
                    }
                }
            }
        }
    }

    /// Play track `t` once: its sample if one is loaded and chosen, else the synth.
    fn trigger_track(&mut self, t: usize, vel: f32) {
        self.amp[t] = vel;
        let p = &self.params.tracks[t];
        let use_sample = self.snap.as_ref().map(|s| s.use_sample[t]).unwrap_or(false);
        let sample = if use_sample { self.shared.samples.slots.try_read().and_then(|s| s[t].clone()) } else { None };
        match sample {
            Some(s) => {
                let e = self.snap.as_ref().map(|s| s.edit[t]).unwrap_or_default();
                self.voices[t].trigger_edited(s, p.tune.value(), p.decay.value(), &e, None, false)
            }
            None => self.voices[t].trigger(p.tune.value(), p.decay.value()),
        }
    }

    fn log_hit(&mut self, beat: f64, t: usize, vel: f32) {
        self.log[self.log_w] = Logged { beat, track: t as u8, vel };
        self.log_w = (self.log_w + 1) % self.log.len();
    }

    /// Stutter: from the next slice boundary, the grabbed tracks repeat the slice just
    /// played. If they didn't hit in it (common at 1/16, 1/32), the slice starting at
    /// their last hit is rolled instead.
    fn run_stutter(&mut self, beats: f64, want: bool, rate: usize) {
        let slice = STUTTER_BEATS[rate];
        if want && !self.st.on {
            let b = (beats / slice).ceil() * slice;
            self.st = Stutter { on: true, b, r: b, slice, ..Stutter::default() };
        }
        if !want {
            self.st.on = false;
            return;
        }
        if (slice - self.st.slice).abs() > 1e-9 {
            self.st.slice = slice;
            self.st.captured = false;
            self.st.r = self.st.b + ((beats - self.st.b).max(0.0) / slice).ceil() * slice;
        }
        if beats < self.st.r {
            return;
        }
        let stut = self.snap.as_ref().map(|s| s.stut).unwrap_or([false; NUM_TRACKS]);
        if !self.st.captured {
            let b = self.st.b;
            let mut w0 = b - slice;
            let grab = |l: &Logged| stut[l.track as usize] && l.vel > 0.0;
            let mut n = 0;
            for l in self.log.iter() {
                if grab(l) && l.beat >= w0 - 1e-9 && l.beat < b - 1e-9 && n < 16 {
                    n += 1;
                }
            }
            if n == 0 {
                let mut last = -1.0f64;
                for l in self.log.iter() {
                    if grab(l) && l.beat < b - 1e-9 && l.beat > last {
                        last = l.beat;
                    }
                }
                if last >= 0.0 && b - last < 4.0 {
                    w0 = last;
                }
            }
            let mut evs = [(0.0, 0u8, 0.0f32); 16];
            let mut n = 0;
            for l in self.log.iter() {
                if grab(l) && l.beat >= w0 - 1e-9 && l.beat < w0 + slice - 1e-9 && n < 16 {
                    evs[n] = (l.beat - w0, l.track, l.vel);
                    n += 1;
                }
            }
            evs[..n].sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            self.st.evs = evs;
            self.st.n = n;
            self.st.idx = 0;
            self.st.captured = true;
        }
        if beats >= self.st.r + self.st.slice {
            self.st.r += self.st.slice;
            self.st.idx = 0;
        }
        while self.st.idx < self.st.n && beats >= self.st.r + self.st.evs[self.st.idx].0 {
            let (_, t, v) = self.st.evs[self.st.idx];
            self.trigger_track(t as usize, v);
            self.st.idx += 1;
        }
    }

    /// One step of the sequencer: scene switching, song order, then each track.
    fn step(&mut self, beats: f64, step_samples: u32, fill: bool, spb: f64, timing: u32, context: &mut impl ProcessContext<Self>) {
        let Some(snap) = self.snap.as_ref().map(|b| **b) else { return };
        let bar = (spb * 4.0).round().max(1.0) as i64;
        let Some(mut scene) = snap.cur else { return };
        let len = scene.len.max(1) as i64 * bar;
        if self.scene_tick > 0 && self.scene_tick % len == 0 && snap.chain_on && snap.chain_len > 0 && self.pending.is_none() {
            self.chain_rep += 1;
            let c = snap.chain[self.chain_pos % snap.chain_len];
            if self.chain_rep >= c.repeats {
                self.chain_rep = 0;
                self.chain_pos = (self.chain_pos + 1) % snap.chain_len;
                let nx = snap.chain[self.chain_pos].scene;
                if snap.chain_scenes[self.chain_pos].is_some() && nx != self.cur {
                    self.pending = Some(nx);
                }
            }
        }
        if let Some(p) = self.pending {
            let due = match snap.switch {
                SwitchMode::AtOnce => true,
                SwitchMode::NextBar => self.scene_tick % bar == 0,
                SwitchMode::AtEnd => self.scene_tick % len == 0,
            };
            if due {
                // the new scene's data: the pending copy, or one from the song
                let next = if Some(p) == self.pending && snap.pending.is_some() {
                    snap.pending
                } else {
                    (0..snap.chain_len).find(|&i| snap.chain[i].scene == p).and_then(|i| snap.chain_scenes[i])
                };
                if let Some(ns) = next {
                    scene = ns;
                    self.cur = p;
                    self.scene_tick = 0;
                    if let Some(s) = &mut self.snap {
                        s.cur = Some(ns);
                    }
                }
                self.pending = None;
            }
        }
        let st_tick = self.scene_tick.max(0);
        let in_bar = st_tick % bar;
        let gate = (self.sample_rate * 0.05) as u32;
        let params = self.params.clone();
        let any_solo = params.tracks.iter().any(|p| p.solo.value());
        for t in 0..NUM_TRACKS {
            if self.st.on && beats >= self.st.b - 1e-9 && snap.stut[t] {
                continue;
            }
            let tr = &scene.tracks[t];
            let n = tr.n();
            let k = (st_tick as usize) % n;
            let mut on = tr.hits[k];
            let mut vel = tr.vel[k];
            let mut rat = tr.rat[k].clamp(1, 4);
            let mut chance = tr.prob[k];
            if fill {
                if !on && t > 0 && euclid::is_hit((tr.pulses * 2).max(3).min(n as i32), n as i32, tr.rotate, k as i64) {
                    on = true;
                    vel = 0.6;
                }
                chance = 1.0;
                if (t == 1 || t == 5 || t == 6) && in_bar >= bar - 4 && on {
                    rat = rat.max(2);
                }
            }
            if !on || self.rng.f32() >= chance {
                continue;
            }
            let p = &params.tracks[t];
            let quiet = p.mute.value() || (any_solo && !p.solo.value());
            self.log_hit(beats, t, if quiet { 0.0 } else { vel });
            if quiet {
                continue;
            }
            self.trigger_track(t, vel);
            for j in 1..rat as u32 {
                if let Some(slot) = self.rolls.iter_mut().find(|r| r.1 == 255) {
                    *slot = (step_samples * j / rat as u32, t as u8, vel * (1.0 - j as f32 * 0.12));
                }
            }
            if self.note_off_in[t].take().is_some() {
                context.send_event(NoteEvent::NoteOff { timing, voice_id: None, channel: 9, note: GM_NOTES[t], velocity: 0.0 });
            }
            context.send_event(NoteEvent::NoteOn { timing, voice_id: None, channel: 9, note: GM_NOTES[t], velocity: (vel * p.level.value()).max(0.05) });
            self.note_off_in[t] = Some(gate);
        }
        self.scene_tick += 1;
    }
}

impl ClapPlugin for EuclidEight {
    const CLAP_ID: &'static str = "com.euclid.euclid-eight";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Eight-track Euclidean drum machine");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::Instrument, ClapFeature::DrumMachine, ClapFeature::Stereo];
}

impl Vst3Plugin for EuclidEight {
    // Kept from the original stub so existing Live sets still find the plugin.
    const VST3_CLASS_ID: [u8; 16] = *b"EuclidEight00001";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Instrument, Vst3SubCategory::Drum];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_follows_live_or_runs_on_its_own() {
        use ClockSource::*;
        assert_eq!(clock_source(true, true, false), Live);
        assert_eq!(clock_source(true, true, true), Live);
        assert_eq!(clock_source(true, false, true), Own);
        assert_eq!(clock_source(true, false, false), Stopped);
        assert_eq!(clock_source(false, true, true), Own);
        assert_eq!(clock_source(false, true, false), Stopped);
    }

    #[test]
    fn instrument_has_midi_input_for_ableton() {
        assert!(!matches!(EuclidEight::MIDI_INPUT, MidiConfig::None));
    }

    #[test]
    fn control_ids_map_to_action_codes() {
        assert_eq!(action_code("fill"), act::FILL);
        assert_eq!(action_code("scene12"), act::SCENE + 12);
        assert_eq!(action_code("mute3"), act::MUTE + 3);
        assert_eq!(action_code("srate2"), act::SRATE + 2);
        assert_eq!(action_code("throw2-5"), act::THROW + 2 * NUM_FX as u16 + 5);
        assert_eq!(action_code("kill4"), act::KILL + 4);
        assert_eq!(action_code("nonsense"), 0);
    }

    #[test]
    fn note_map_follows_the_project_keys() {
        let shared = Shared::default();
        let mut p = Project::demo("x");
        p.keys.insert("n:36".into(), "fill".into());
        p.keys.insert("k:KeyQ".into(), "mutate".into());
        rebuild_note_map(&p, &shared);
        assert_eq!(shared.note_map[36].load(Ordering::Relaxed), act::FILL);
        assert_eq!(shared.note_map[37].load(Ordering::Relaxed), 0);
    }

    #[test]
    fn snapshot_copies_the_scenes_the_song_needs() {
        let p = Project::demo("x");
        let s = take_snap(&p, 0, Some(2));
        assert!(s.cur.is_some() && s.pending.is_some());
        assert_eq!(s.chain_len, 4);
        assert!(s.chain_scenes[..4].iter().all(|c| c.is_some()));
        assert!(s.stut[0] && s.stut[1] && !s.stut[2]);
    }
}

nih_export_clap!(EuclidEight);
nih_export_vst3!(EuclidEight);
