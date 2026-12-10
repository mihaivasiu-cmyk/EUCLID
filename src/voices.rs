//! Eight synthesized drum voices. Parameters match the WebAudio prototype.

use crate::project::SampleEdit;
use crate::samples::Sample;
use std::f32::consts::PI;
use std::sync::Arc;

#[derive(Clone, Copy, Default)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    /// RBJ cookbook high-pass (Q = 0.707) or band-pass (constant 0 dB peak).
    fn new(kind: FilterKind, freq: f32, q: f32, sr: f32) -> Self {
        let w0 = 2.0 * PI * (freq / sr).min(0.49);
        let (sin, cos) = w0.sin_cos();
        let alpha = sin / (2.0 * q);
        let a0 = 1.0 + alpha;
        let (b0, b1, b2) = match kind {
            FilterKind::HighPass => ((1.0 + cos) / 2.0, -(1.0 + cos), (1.0 + cos) / 2.0),
            FilterKind::BandPass => (alpha, 0.0, -alpha),
        };
        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: -2.0 * cos / a0,
            a2: (1.0 - alpha) / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    #[inline]
    fn run(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

#[derive(Clone, Copy)]
enum FilterKind {
    HighPass,
    BandPass,
}

#[derive(Clone, Copy, PartialEq)]
enum Wave {
    Sine,
    Triangle,
    Square,
}

/// Exponential pitch sweep from f0 to f1 over `sweep` seconds, then hold.
#[derive(Clone, Copy, Default)]
struct Osc {
    phase: f32,
    f0: f32,
    f1: f32,
    sweep: f32,
}

impl Osc {
    fn freq(&self, t: f32) -> f32 {
        if t >= self.sweep {
            self.f1
        } else {
            self.f0 * (self.f1 / self.f0).powf(t / self.sweep)
        }
    }

    #[inline]
    fn next(&mut self, wave: Wave, t: f32, sr: f32) -> f32 {
        let p = self.phase;
        self.phase = (p + self.freq(t) / sr).fract();
        match wave {
            Wave::Sine => (2.0 * PI * p).sin(),
            Wave::Triangle => 1.0 - 4.0 * (p - 0.5).abs(),
            Wave::Square => {
                if p < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
        }
    }
}

/// WebAudio-style exponential ramp from `peak` to 0.0001 over `dur` seconds.
#[inline]
fn exp_env(peak: f32, dur: f32, t: f32) -> f32 {
    if t < 0.0 || t > dur {
        0.0
    } else {
        peak * (0.0001f32 / peak).powf(t / dur)
    }
}

pub const VOICE_NAMES: [&str; 8] = [
    "Kick", "Snare", "Clap", "Closed Hat", "Open Hat", "Low Tom", "High Tom", "Rim",
];

/// General MIDI drum notes sent alongside each hit.
pub const GM_NOTES: [u8; 8] = [36, 38, 39, 42, 46, 45, 50, 37];

pub struct Voice {
    kind: usize,
    sr: f32,
    rng: u32,
    active: bool,
    t: f32,
    dur: f32,
    tune: f32,
    osc: Osc,
    osc2: Osc,
    filt: Biquad,
    /// Sample playback (used instead of the synth when a sample is loaded)
    sample: Option<Arc<Sample>>,
    spos: f64,
    sstep: f64,
    stau: f32,
    /// Sample edit: start index, direction, length (in file samples), fades, gain.
    s0: f64,
    sdir: f64,
    slen: f64,
    sfrom: f64,
    sfi: f32,
    sfo: f32,
    sgain: f32,
    sloop: bool,
    edit: SampleEdit,
}

impl Voice {
    pub fn new(kind: usize) -> Self {
        Self {
            kind,
            sr: 44100.0,
            rng: 22222 + kind as u32 * 7919,
            active: false,
            t: 0.0,
            dur: 0.0,
            tune: 1.0,
            osc: Osc::default(),
            osc2: Osc::default(),
            filt: Biquad::default(),
            sample: None,
            spos: 0.0,
            sstep: 1.0,
            stau: 1.0,
            s0: 0.0,
            sdir: 1.0,
            slen: 0.0,
            sfrom: 0.0,
            sfi: 0.0,
            sfo: 0.0,
            sgain: 1.0,
            sloop: false,
            edit: SampleEdit::default(),
        }
    }

    /// Play `sample` instead of the synth. `tune_st` repitches it (semitones);
    /// `decay` 0..1 sets how long it rings: 1 plays it out in full.
    pub fn trigger_sample(&mut self, sample: Arc<Sample>, tune_st: f32, decay: f32) {
        self.trigger_edited(sample, tune_st, decay, &SampleEdit { fi: 0.0, fo: 0.0, ..SampleEdit::default() }, None, false);
    }

    /// Play the part of `sample` the editor kept. `from` (a work position) starts
    /// later than the in point; `looping` repeats in..out (fades only on the way in/out).
    pub fn trigger_edited(&mut self, sample: Arc<Sample>, tune_st: f32, decay: f32, e: &SampleEdit, from: Option<f32>, looping: bool) {
        let n = sample.data.len();
        let wl = e.work_len(n) as f64;
        self.s0 = e.src_index(e.inp, n) as f64;
        self.sdir = if e.rev { -1.0 } else { 1.0 };
        self.slen = ((e.out - e.inp).max(0.0) as f64 * wl).round().max(1.0);
        self.sfrom = from.map(|f| ((f - e.inp).max(0.0) as f64 * wl).min(self.slen - 1.0)).unwrap_or(0.0).max(0.0);
        self.sfi = e.fi * sample.rate;
        self.sfo = e.fo * sample.rate;
        self.sgain = e.gain();
        self.sloop = looping;
        self.edit = *e;
        self.sstep = (sample.rate / self.sr * 2f32.powf(tune_st / 12.0)) as f64;
        self.stau = if decay >= 0.99 { f32::INFINITY } else { 0.03 + decay * decay * 2.5 };
        self.spos = self.sfrom;
        self.t = 0.0;
        self.sample = Some(sample);
        self.active = true;
    }

    /// Where a playing sample is, as a work position (for the editor's playhead).
    pub fn sample_pos(&self) -> Option<f32> {
        if !self.active || self.sample.is_none() {
            return None;
        }
        let wl = self.edit.work_len(self.sample.as_ref().map(|s| s.data.len()).unwrap_or(1));
        Some(self.edit.inp + (self.spos as f32 % self.slen.max(1.0) as f32) / wl)
    }

    pub fn stop(&mut self) {
        self.active = false;
    }

    pub fn set_sample_rate(&mut self, sr: f32) {
        self.sr = sr;
        self.active = false;
    }

    pub fn reset(&mut self) {
        self.active = false;
    }

    #[inline]
    fn noise(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x as f32 / 4_294_967_296.0) * 2.0 - 1.0
    }

    /// `tune_st` in semitones (-12..12), `decay` 0..1.
    pub fn trigger(&mut self, tune_st: f32, decay: f32) {
        self.sample = None;
        let tune = 2f32.powf(tune_st / 12.0);
        let dk = 0.25 + decay * 1.5;
        let sr = self.sr;
        let osc = |f0: f32, f1: f32, sweep: f32| Osc { phase: 0.0, f0: f0 * tune, f1: f1 * tune, sweep };
        self.tune = tune;
        self.t = 0.0;
        self.active = true;
        match self.kind {
            0 => {
                self.dur = 0.45 * dk;
                self.osc = osc(150.0, 48.0, 0.06);
            }
            1 => {
                self.dur = 0.18 * dk;
                self.filt = Biquad::new(FilterKind::HighPass, 1200.0, 0.707, sr);
                self.osc = osc(220.0, 180.0, 0.03);
            }
            2 => {
                self.dur = 0.22 * dk;
                self.filt = Biquad::new(FilterKind::BandPass, 1500.0 * tune, 1.2, sr);
            }
            3 => {
                self.dur = 0.05 * dk;
                self.filt = Biquad::new(FilterKind::HighPass, 7000.0 * tune, 0.707, sr);
            }
            4 => {
                self.dur = 0.35 * dk;
                self.filt = Biquad::new(FilterKind::HighPass, 6000.0 * tune, 0.707, sr);
            }
            5 => {
                self.dur = 0.35 * dk;
                self.osc = osc(130.0, 85.0, 0.12);
            }
            6 => {
                self.dur = 0.28 * dk;
                self.osc = osc(210.0, 150.0, 0.1);
            }
            _ => {
                self.dur = 0.04 * dk;
                self.osc = osc(820.0, 780.0, 0.02);
            }
        }
        self.osc2 = self.osc;
    }

    #[inline]
    pub fn next(&mut self) -> f32 {
        if !self.active {
            return 0.0;
        }
        if let Some(s) = &self.sample {
            if self.spos >= self.slen {
                if self.sloop && self.slen > 2.0 {
                    self.spos %= self.slen;
                } else {
                    self.active = false;
                    return 0.0;
                }
            }
            let at = self.s0 + self.sdir * self.spos;
            let i = at.floor().max(0.0) as usize;
            if i >= s.data.len() {
                self.active = false;
                return 0.0;
            }
            let f = (at - i as f64) as f32;
            let nx = *s.data.get(i + 1).unwrap_or(&s.data[i]);
            let v = s.data[i] + (nx - s.data[i]) * f;
            let p = self.spos as f32;
            let mut fade = 1.0;
            if self.sfi > 0.0 && p < self.sfi {
                fade *= self.edit.fade_shape(p / self.sfi);
            }
            let left = self.slen as f32 - p;
            if self.sfo > 0.0 && left < self.sfo {
                fade *= self.edit.fade_shape(left / self.sfo);
            }
            let v = v * fade * self.sgain;
            let env = if self.stau.is_finite() { (-self.t / self.stau).exp() } else { 1.0 };
            self.spos += self.sstep;
            self.t += 1.0 / self.sr;
            if env < 0.0005 {
                self.active = false;
            }
            return v * env;
        }
        let t = self.t;
        let sr = self.sr;
        let d = self.dur;
        let out = match self.kind {
            0 => self.osc.next(Wave::Sine, t, sr) * exp_env(1.0, d, t),
            1 => {
                let n = self.noise();
                let n = self.filt.run(n) * exp_env(0.6, d, t);
                let body = self.osc.next(Wave::Triangle, t, sr) * exp_env(0.6, 0.1, t);
                n + body
            }
            2 => {
                let n = self.noise();
                let n = self.filt.run(n);
                // three quick bursts, then the tail
                let g = if t < 0.03 {
                    let o = (t / 0.011).floor() * 0.011;
                    let tt = t - o;
                    if tt <= 0.009 {
                        0.9 * (0.1f32 / 0.9).powf(tt / 0.009)
                    } else {
                        0.1
                    }
                } else {
                    exp_env(0.7, d, t - 0.03)
                };
                n * g
            }
            3 => {
                let n = self.noise();
                self.filt.run(n) * exp_env(0.45, d, t)
            }
            4 => {
                let n = self.noise();
                self.filt.run(n) * exp_env(0.35, d, t)
            }
            5 => self.osc.next(Wave::Sine, t, sr) * exp_env(0.9, d, t),
            6 => self.osc.next(Wave::Sine, t, sr) * exp_env(0.8, d, t),
            _ => self.osc.next(Wave::Square, t, sr) * exp_env(0.35, d, t),
        };
        self.t += 1.0 / sr;
        let end = if self.kind == 2 { d + 0.03 } else { d.max(0.1) };
        if self.t > end + 0.01 {
            self.active = false;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_voice_sounds_then_stops() {
        for k in 0..8 {
            let mut v = Voice::new(k);
            v.set_sample_rate(48000.0);
            v.trigger(0.0, 0.5);
            let buf: Vec<f32> = (0..48000).map(|_| v.next()).collect();
            let peak = buf.iter().fold(0f32, |m, x| m.max(x.abs()));
            assert!(buf.iter().all(|x| x.is_finite()), "voice {k} not finite");
            assert!(peak > 0.05 && peak < 2.0, "voice {k} peak {peak}");
            assert!(buf[47000..].iter().all(|&x| x == 0.0), "voice {k} never stops");
        }
    }

    #[test]
    fn sample_plays_then_stops_and_repitches() {
        let s = Arc::new(Sample { data: vec![0.5; 1000], rate: 48000.0, path: String::new(), name: String::new(), peaks: vec![] });
        let mut v = Voice::new(0);
        v.set_sample_rate(48000.0);
        v.trigger_sample(s.clone(), 0.0, 1.0);
        let n = (0..2000).take_while(|_| v.next() != 0.0).count();
        assert_eq!(n, 1000);
        v.trigger_sample(s, 12.0, 1.0); // an octave up plays twice as fast
        let n = (0..2000).take_while(|_| v.next() != 0.0).count();
        assert!((498..=500).contains(&n), "{n}");
    }

    #[test]
    fn edits_play_the_kept_part_with_fades_gain_and_reverse() {
        let data: Vec<f32> = (0..1000).map(|i| i as f32 / 1000.0).collect();
        let s = Arc::new(Sample { data, rate: 1000.0, path: String::new(), name: String::new(), peaks: vec![] });
        let mut v = Voice::new(0);
        v.set_sample_rate(1000.0);
        let e = SampleEdit { inp: 0.2, out: 0.6, fi: 0.0, fo: 0.0, gain_db: 0.0, ..SampleEdit::default() };
        v.trigger_edited(s.clone(), 0.0, 1.0, &e, None, false);
        let out: Vec<f32> = (0..1000).map(|_| v.next()).take_while(|&x| x != 0.0).collect();
        assert_eq!(out.len(), 400);
        assert!((out[0] - 0.2).abs() < 1e-4 && (out[399] - 0.599).abs() < 1e-3);
        // reversed: the work sound runs from the end back
        let e = SampleEdit { rev: true, fi: 0.0, fo: 0.0, ..SampleEdit::default() };
        v.trigger_edited(s.clone(), 0.0, 1.0, &e, None, false);
        let first = v.next();
        assert!(first > 0.99, "{first}");
        // trimmed window a..b, gain +6 dB, fade in
        let e = SampleEdit { a: 0.5, b: 1.0, fi: 0.1, fo: 0.0, shape: 0, gain_db: 6.0206, ..SampleEdit::default() };
        v.trigger_edited(s.clone(), 0.0, 1.0, &e, None, false);
        let out: Vec<f32> = (0..1000).map(|_| v.next()).collect();
        assert!(out[0].abs() < 1e-6, "fade starts silent");
        assert!((out[200] - 2.0 * 0.7).abs() < 1e-2, "{}", out[200]);
        // looping keeps going
        v.trigger_edited(s, 0.0, 1.0, &SampleEdit { inp: 0.0, out: 0.1, fi: 0.0, fo: 0.0, ..SampleEdit::default() }, None, true);
        assert!((0..2000).all(|_| { v.next(); v.sample_pos().is_some() }));
    }

    #[test]
    fn extreme_settings_are_stable() {
        for k in 0..8 {
            for &(tune, dec) in &[(-12.0, 0.0), (12.0, 1.0)] {
                let mut v = Voice::new(k);
                v.set_sample_rate(44100.0);
                v.trigger(tune, dec);
                for _ in 0..100_000 {
                    assert!(v.next().abs() < 4.0);
                }
            }
        }
    }
}
