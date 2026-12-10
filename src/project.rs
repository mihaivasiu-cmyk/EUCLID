//! Projects and scenes: everything about a set that isn't a host parameter.
//!
//! A project holds up to 99 scenes; a scene holds a pattern for each of the
//! eight tracks plus its length in bars. Patterns are fixed-size arrays so the
//! audio thread can copy a scene without allocating.

use crate::euclid;
use crate::NUM_TRACKS;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_STEPS: usize = 32;
pub const MAX_SCENES: usize = 99;
pub const MAX_CHAIN: usize = 12;

/// Default patterns: (pulses, steps, rotate).
pub const DEFAULTS: [(i32, i32, i32); NUM_TRACKS] =
    [(4, 16, 0), (2, 16, 4), (3, 8, 2), (11, 16, 0), (3, 16, 2), (3, 7, 0), (4, 11, 1), (5, 12, 3)];

/// Default velocity: accent on every 4th step.
pub fn default_vel(k: usize) -> f32 {
    if k % 4 == 0 { 1.0 } else { 0.75 }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct TrackPat {
    pub pulses: i32,
    pub steps: i32,
    pub rotate: i32,
    /// True when the hits were edited by hand (then `hits` is the pattern).
    pub edited: bool,
    pub hits: [bool; MAX_STEPS],
    pub vel: [f32; MAX_STEPS],
    /// Chance each hit plays, 0..1.
    pub prob: [f32; MAX_STEPS],
    /// Rolls: 1..4 quick repeats per hit.
    pub rat: [u8; MAX_STEPS],
}

impl TrackPat {
    pub fn new(p: i32, s: i32, r: i32) -> Self {
        let mut t = TrackPat {
            pulses: p,
            steps: s,
            rotate: r,
            edited: false,
            hits: [false; MAX_STEPS],
            vel: std::array::from_fn(default_vel),
            prob: [1.0; MAX_STEPS],
            rat: [1; MAX_STEPS],
        };
        t.set_shape(p, s, r);
        t
    }
    pub fn n(&self) -> usize {
        self.steps.clamp(1, MAX_STEPS as i32) as usize
    }
    /// Back to a Euclidean pattern with these settings.
    pub fn set_shape(&mut self, p: i32, s: i32, r: i32) {
        let s = s.clamp(1, MAX_STEPS as i32);
        let p = p.clamp(0, s);
        let r = r.rem_euclid(s);
        self.pulses = p;
        self.steps = s;
        self.rotate = r;
        self.edited = false;
        self.hits = [false; MAX_STEPS];
        for (k, h) in euclid::pattern(p, s, r).into_iter().enumerate() {
            self.hits[k] = h;
        }
    }
    pub fn hit(&self, k: usize) -> bool {
        self.hits[k % self.n()]
    }
    pub fn toggle(&mut self, k: usize) {
        let k = k % self.n();
        self.hits[k] = !self.hits[k];
        self.edited = true;
        self.pulses = self.hits[..self.n()].iter().filter(|h| **h).count() as i32;
    }
    pub fn clear(&mut self) {
        let s = self.steps;
        *self = TrackPat::new(0, s, 0);
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Scene {
    /// Length in bars (1..16).
    pub len: u32,
    pub tracks: [TrackPat; NUM_TRACKS],
}

impl Scene {
    pub fn from_shapes(shapes: &[(i32, i32, i32); NUM_TRACKS]) -> Self {
        Scene { len: 4, tracks: std::array::from_fn(|t| TrackPat::new(shapes[t].0, shapes[t].1, shapes[t].2)) }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct ChainEntry {
    pub scene: usize,
    pub repeats: u32,
}

/// Per-track settings that are not host parameters.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TrackSetup {
    pub sample_path: Option<String>,
    pub use_sample: bool,
    /// The track's effect sends switched on (the FX button).
    #[serde(default = "yes")]
    pub fx_on: bool,
    /// Stutter grabs this track.
    #[serde(default)]
    pub stut: bool,
    /// The sample editor's settings (the file itself is never changed).
    #[serde(default)]
    pub edit: SampleEdit,
}

/// Non-destructive sample edits. The "work" sound is the original between `a` and
/// `b` (fractions of the file), played backwards if `rev`. `inp`/`out` are
/// fractions of the work sound; fades are in seconds.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub struct SampleEdit {
    pub a: f32,
    pub b: f32,
    pub rev: bool,
    pub inp: f32,
    pub out: f32,
    pub fi: f32,
    pub fo: f32,
    /// 0 linear, 1 smooth, 2 sharp
    pub shape: u8,
    pub gain_db: f32,
}
impl Default for SampleEdit {
    fn default() -> Self {
        SampleEdit { a: 0.0, b: 1.0, rev: false, inp: 0.0, out: 1.0, fi: 0.002, fo: 0.02, shape: 1, gain_db: 0.0 }
    }
}
impl SampleEdit {
    /// Index into the file of work position `f` (0..1).
    pub fn src_index(&self, f: f32, len: usize) -> f32 {
        let span = (self.b - self.a) * len as f32;
        if self.rev {
            (self.b * len as f32 - 1.0 - f * span).max(0.0)
        } else {
            self.a * len as f32 + f * span
        }
    }
    /// Length of the work sound, in samples of the file.
    pub fn work_len(&self, len: usize) -> f32 {
        ((self.b - self.a) * len as f32).max(1.0)
    }
    pub fn fade_shape(&self, x: f32) -> f32 {
        let x = x.clamp(0.0, 1.0);
        match self.shape {
            0 => x,
            1 => (x * std::f32::consts::FRAC_PI_2).sin().powi(2),
            _ => 1.0 - (1.0 - x).powi(3),
        }
    }
    pub fn gain(&self) -> f32 {
        10f32.powf(self.gain_db / 20.0)
    }
    /// Keep the values sensible after an edit.
    pub fn tidy(&mut self, work_secs: f32) {
        self.a = self.a.clamp(0.0, 0.999);
        self.b = self.b.clamp(self.a + 0.0005, 1.0);
        self.inp = self.inp.clamp(0.0, 0.998);
        self.out = self.out.clamp(self.inp + 0.002, 1.0);
        let len = (self.out - self.inp) * work_secs;
        self.fi = self.fi.clamp(0.0, len);
        self.fo = self.fo.clamp(0.0, (len - self.fi).max(0.0));
        self.gain_db = self.gain_db.clamp(-24.0, 24.0);
        self.shape = self.shape.min(2);
    }
}

fn yes() -> bool {
    true
}
impl Default for TrackSetup {
    fn default() -> Self {
        TrackSetup { sample_path: None, use_sample: false, fx_on: true, stut: false, edit: SampleEdit::default() }
    }
}

/// When a queued scene starts.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
pub enum SwitchMode {
    #[default]
    AtEnd,
    NextBar,
    AtOnce,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Project {
    pub name: String,
    pub scenes: Vec<Option<Scene>>,
    /// Scene being edited (and played when stopped).
    pub cur: usize,
    pub chain: Vec<ChainEntry>,
    pub chain_on: bool,
    #[serde(default)]
    pub song_from: usize,
    pub switch: SwitchMode,
    pub tracks: [TrackSetup; NUM_TRACKS],
    /// Assigned keys: "k:KeyQ" or "n:36" -> control id.
    #[serde(default)]
    pub keys: BTreeMap<String, String>,
    /// Alien pad fade-out in seconds.
    #[serde(default = "fade_default")]
    pub fade_out: f32,
}
fn fade_default() -> f32 {
    2.2
}

impl Default for Project {
    fn default() -> Self {
        Project::demo("First Contact")
    }
}

impl Project {
    pub fn empty(name: &str) -> Self {
        let mut scenes = vec![None; MAX_SCENES];
        scenes[0] = Some(Scene::from_shapes(&DEFAULTS));
        Project {
            name: name.into(),
            scenes,
            cur: 0,
            chain: vec![],
            chain_on: false,
            song_from: 0,
            switch: SwitchMode::AtEnd,
            tracks: Default::default(),
            keys: BTreeMap::new(),
            fade_out: 2.2,
        }
    }
    /// The demo project: four scenes and a song, as in the web test app.
    pub fn demo(name: &str) -> Self {
        let mut p = Project::empty(name);
        p.scenes[1] = Some(Scene::from_shapes(&[(4, 16, 0), (2, 16, 4), (5, 16, 2), (13, 16, 0), (4, 16, 2), (3, 8, 0), (5, 11, 1), (7, 12, 3)]));
        let mut s2 = Scene::from_shapes(&[(1, 16, 0), (0, 16, 4), (2, 8, 2), (5, 16, 2), (1, 16, 2), (0, 7, 0), (2, 11, 1), (3, 12, 3)]);
        s2.len = 2;
        p.scenes[2] = Some(s2);
        let mut s3 = Scene::from_shapes(&[(5, 16, 0), (7, 16, 1), (3, 8, 2), (16, 16, 0), (4, 16, 2), (5, 7, 0), (6, 11, 1), (5, 12, 3)]);
        s3.len = 1;
        p.scenes[3] = Some(s3);
        p.chain = vec![
            ChainEntry { scene: 0, repeats: 2 },
            ChainEntry { scene: 1, repeats: 2 },
            ChainEntry { scene: 2, repeats: 1 },
            ChainEntry { scene: 3, repeats: 1 },
        ];
        p.tracks[0].stut = true;
        p.tracks[1].stut = true;
        p
    }
    /// Make sure there are 99 slots and the current scene exists (old or hand-edited files).
    pub fn repair(&mut self) {
        self.scenes.resize(MAX_SCENES, None);
        self.cur = self.cur.min(MAX_SCENES - 1);
        if self.scenes[self.cur].is_none() {
            self.scenes[self.cur] = Some(Scene::from_shapes(&DEFAULTS));
        }
        self.chain.retain(|c| c.scene < MAX_SCENES);
        self.chain.truncate(MAX_CHAIN);
        for c in &mut self.chain {
            c.repeats = c.repeats.clamp(1, 16);
        }
        self.fade_out = self.fade_out.clamp(0.1, 12.0);
    }
    pub fn scene(&self) -> &Scene {
        self.scenes[self.cur].as_ref().expect("current scene exists")
    }
    pub fn scene_mut(&mut self) -> &mut Scene {
        self.scenes[self.cur].as_mut().expect("current scene exists")
    }
    /// An empty slot becomes a copy of the current scene. Returns true if it was made.
    pub fn ensure_scene(&mut self, i: usize) -> bool {
        if i < MAX_SCENES && self.scenes[i].is_none() {
            self.scenes[i] = Some(*self.scene());
            true
        } else {
            false
        }
    }
    /// Total song length in bars.
    pub fn song_bars(&self) -> u32 {
        self.chain.iter().map(|c| self.scenes[c.scene].map(|s| s.len * c.repeats).unwrap_or(0)).sum()
    }
}

/// A tiny random number generator (xorshift), usable on the audio thread.
#[derive(Clone, Copy, Debug)]
pub struct Rng(pub u32);
impl Rng {
    pub fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    pub fn f32(&mut self) -> f32 {
        (self.next() >> 8) as f32 / (1u32 << 24) as f32
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.f32() * n as f32) as usize % n.max(1)
    }
}

/// MUTATE: change a track a little, keeping its groove.
pub fn mutate(pat: &mut TrackPat, track: usize, rng: &mut Rng) {
    let n = pat.n();
    if n < 2 {
        return;
    }
    let flips = 1 + (rng.f32() < 0.5) as usize;
    for _ in 0..flips {
        let mut k = 1 + rng.below(n - 1);
        if track == 0 && k % 4 == 0 {
            k = ((k + 1) % n).max(1);
        }
        pat.hits[k] = !pat.hits[k];
    }
    pat.edited = true;
    pat.pulses = pat.hits[..n].iter().filter(|h| **h).count() as i32;
    for k in 0..n {
        if pat.hits[k] && rng.f32() < 0.5 {
            pat.vel[k] = (pat.vel[k] + (rng.f32() - 0.5) * 0.3).clamp(0.2, 1.0);
        }
    }
    if track >= 3 && rng.f32() < 0.35 {
        let k = rng.below(n);
        if pat.hits[k] {
            pat.rat[k] = if pat.rat[k] > 1 { 1 } else { 2 };
        }
    }
}

const TARGET: [f32; NUM_TRACKS] = [0.25, 0.13, 0.15, 0.6, 0.2, 0.2, 0.2, 0.3];

/// SUGGEST: a Euclidean pattern for `track` that fits around the other tracks.
/// Returns the chosen (pulses, rotate).
pub fn suggest(scene: &mut Scene, track: usize, rng: &mut Rng) -> (i32, i32) {
    let n = scene.tracks[track].n();
    let mut occ = vec![0f32; n];
    let mut low = vec![0f32; n];
    for (o, op) in scene.tracks.iter().enumerate() {
        if o == track {
            continue;
        }
        let on = op.n();
        for k in 0..n {
            let j = ((k * on) as f32 / n as f32).round() as usize % on;
            if op.hits[j] {
                occ[k] += 1.0;
                if o <= 1 {
                    low[k] += 1.0;
                }
            }
        }
    }
    let mut cands: Vec<(f32, i32, i32)> = vec![];
    for p in 1..n as i32 {
        for r in 0..n as i32 {
            let pat = euclid::pattern(p, n as i32, r);
            let mut sc = -(p as f32 / n as f32 - TARGET[track]).abs() * 9.0;
            for k in 0..n {
                if pat[k] {
                    sc -= low[k] * if track <= 2 { 1.2 } else { 0.6 };
                    sc -= occ[k] * 0.15;
                }
            }
            if track == 0 && pat[0] {
                sc += 2.0;
            }
            if (track == 3 || track == 4) && pat[0] {
                sc -= 0.6;
            }
            cands.push((sc + rng.f32() * 0.8, p, r));
        }
    }
    cands.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    if cands.is_empty() {
        return (0, 0);
    }
    let (_, p, r) = cands[rng.below(cands.len().min(4))];
    scene.tracks[track] = TrackPat::new(p, n as i32, r);
    (p, r)
}

/// The project library: ~/Documents/Euclid Eight/Projects/*.json
pub fn library_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join("Documents").join("Euclid Eight").join("Projects"))
}
pub fn file_name_for(name: &str) -> String {
    let clean: String = name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { ' ' }).collect();
    format!("{}.json", clean.trim())
}
/// Saved projects, sorted by name.
pub fn list_projects() -> Vec<(String, std::path::PathBuf)> {
    let Some(dir) = library_dir() else { return vec![] };
    let Ok(rd) = std::fs::read_dir(&dir) else { return vec![] };
    let mut v: Vec<(String, std::path::PathBuf)> = rd
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().map(|e| e == "json").unwrap_or(false))
        .filter_map(|p| {
            let txt = std::fs::read_to_string(&p).ok()?;
            let pr: Project = serde_json::from_str(&txt).ok()?;
            Some((pr.name, p))
        })
        .collect();
    v.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    v
}
pub fn save_project(p: &Project) -> Result<std::path::PathBuf, String> {
    let dir = library_dir().ok_or("No home folder")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(file_name_for(&p.name));
    let txt = serde_json::to_string(p).map_err(|e| e.to_string())?;
    std::fs::write(&path, txt).map_err(|e| e.to_string())?;
    Ok(path)
}
pub fn load_project(path: &std::path::Path) -> Result<Project, String> {
    let txt = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut p: Project = serde_json::from_str(&txt).map_err(|e| e.to_string())?;
    p.repair();
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_pattern_is_euclidean_and_toggle_marks_it_edited() {
        let mut t = TrackPat::new(4, 16, 0);
        assert_eq!((0..16).filter(|&k| t.hit(k)).count(), 4);
        assert!(t.hit(0) && t.hit(4) && !t.hit(1));
        t.toggle(1);
        assert!(t.edited && t.hit(1) && t.pulses == 5);
        assert!(t.hit(17)); // wraps
        t.set_shape(3, 8, 1);
        assert!(!t.edited && t.n() == 8);
    }

    #[test]
    fn project_round_trips_and_repairs() {
        let p = Project::demo("Test");
        let txt = serde_json::to_string(&p).unwrap();
        let mut back: Project = serde_json::from_str(&txt).unwrap();
        back.repair();
        assert_eq!(back, p);
        let mut broken = p.clone();
        broken.scenes.truncate(3);
        broken.cur = 50;
        broken.repair();
        assert_eq!(broken.scenes.len(), MAX_SCENES);
        assert!(broken.scenes[50].is_some());
    }

    #[test]
    fn song_length_counts_bars_times_repeats() {
        let p = Project::demo("x");
        // 4*2 + 4*2 + 2*1 + 1*1
        assert_eq!(p.song_bars(), 19);
    }

    #[test]
    fn empty_slot_becomes_copy_of_current() {
        let mut p = Project::demo("x");
        assert!(p.ensure_scene(7));
        assert_eq!(p.scenes[7], p.scenes[0]);
        assert!(!p.ensure_scene(7));
    }

    #[test]
    fn mutate_changes_but_keeps_kick_downbeats() {
        let mut rng = Rng(12345);
        for _ in 0..50 {
            let mut t = TrackPat::new(4, 16, 0);
            let before = t;
            mutate(&mut t, 0, &mut rng);
            assert_ne!(t.hits, before.hits);
            assert!(t.hits[0]);
        }
    }

    #[test]
    fn suggest_writes_a_euclidean_pattern() {
        let mut rng = Rng(99);
        let mut s = Scene::from_shapes(&DEFAULTS);
        let (p, _) = suggest(&mut s, 3, &mut rng);
        assert!(p >= 1 && !s.tracks[3].edited);
        assert_eq!(s.tracks[3].n(), 16);
    }
}
