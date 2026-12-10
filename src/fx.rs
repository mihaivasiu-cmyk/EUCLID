//! The five send effects: delay, reverb, flanger, chorus and LFO filter.
//! Each takes a mono send bus and returns stereo. Buffers are allocated in
//! `prepare`, never on the audio thread.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// Delay times as fractions of a beat (quarter note).
pub const DELAY_BEATS: [f32; 4] = [0.25, 0.5, 0.75, 1.0];
/// LFO filter sweep length in beats.
pub const LFO_BEATS: [f32; 5] = [16.0, 4.0, 2.0, 1.0, 0.5];

fn one_pole_coeff(freq: f32, sr: f32) -> f32 {
    1.0 - (-TAU * freq / sr).exp()
}

/// Fractional read from a circular buffer, `delay` samples behind `write`.
#[inline]
fn read_frac(buf: &[f32], write: usize, delay: f32) -> f32 {
    let len = buf.len();
    let d = delay.clamp(1.0, (len - 2) as f32);
    let pos = write as f32 + len as f32 - d;
    let i = pos as usize;
    let f = pos - i as f32;
    let a = buf[i % len];
    let b = buf[(i + 1) % len];
    a + (b - a) * f
}

// ---------------- delay ----------------

#[derive(Default)]
pub struct Delay {
    buf: Vec<f32>,
    w: usize,
    lp: f32,
    sr: f32,
}

impl Delay {
    pub fn prepare(&mut self, sr: f32) {
        self.sr = sr;
        self.buf = vec![0.0; (sr * 2.6) as usize + 8];
        self.w = 0;
        self.lp = 0.0;
    }
    pub fn reset(&mut self) {
        self.buf.iter_mut().for_each(|x| *x = 0.0);
        self.lp = 0.0;
    }
    /// `time_s` delay time, `fb` 0..1, `tone` 0..1 (darker..brighter).
    #[inline]
    pub fn process(&mut self, x: f32, time_s: f32, fb: f32, tone: f32) -> (f32, f32) {
        if self.buf.is_empty() {
            return (0.0, 0.0);
        }
        let y = read_frac(&self.buf, self.w, (time_s * self.sr).min(self.sr * 2.5));
        self.lp += (y - self.lp) * one_pole_coeff(800.0 + tone * 9000.0, self.sr);
        self.buf[self.w] = x + self.lp * fb * 0.9;
        self.w = (self.w + 1) % self.buf.len();
        (self.lp, self.lp)
    }
}

// ---------------- reverb (Freeverb) ----------------

struct Comb {
    buf: Vec<f32>,
    i: usize,
    store: f32,
}
impl Comb {
    #[inline]
    fn run(&mut self, x: f32, fb: f32, damp: f32) -> f32 {
        let out = self.buf[self.i];
        self.store = out * (1.0 - damp) + self.store * damp;
        self.buf[self.i] = x + self.store * fb;
        self.i = (self.i + 1) % self.buf.len();
        out
    }
}
struct Allpass {
    buf: Vec<f32>,
    i: usize,
}
impl Allpass {
    #[inline]
    fn run(&mut self, x: f32) -> f32 {
        let b = self.buf[self.i];
        self.buf[self.i] = x + b * 0.5;
        self.i = (self.i + 1) % self.buf.len();
        b - x
    }
}

#[derive(Default)]
pub struct Reverb {
    combs: [Vec<Comb>; 2],
    alls: [Vec<Allpass>; 2],
}

impl Reverb {
    pub fn prepare(&mut self, sr: f32) {
        let s = sr / 44100.0;
        const COMBS: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
        const ALLS: [usize; 4] = [556, 441, 341, 225];
        for ch in 0..2 {
            let spread = ch * 23;
            self.combs[ch] = COMBS.iter().map(|n| Comb { buf: vec![0.0; ((n + spread) as f32 * s) as usize + 1], i: 0, store: 0.0 }).collect();
            self.alls[ch] = ALLS.iter().map(|n| Allpass { buf: vec![0.0; ((n + spread) as f32 * s) as usize + 1], i: 0 }).collect();
        }
    }
    pub fn reset(&mut self) {
        for ch in 0..2 {
            self.combs[ch].iter_mut().for_each(|c| { c.buf.iter_mut().for_each(|x| *x = 0.0); c.store = 0.0; });
            self.alls[ch].iter_mut().for_each(|a| a.buf.iter_mut().for_each(|x| *x = 0.0));
        }
    }
    /// `size` and `damp` 0..1.
    #[inline]
    pub fn process(&mut self, x: f32, size: f32, damp: f32) -> (f32, f32) {
        if self.combs[0].is_empty() {
            return (0.0, 0.0);
        }
        let fb = 0.7 + size * 0.28;
        let damp = damp * 0.4;
        let input = x * 0.015;
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            let mut acc = 0.0;
            for c in self.combs[ch].iter_mut() {
                acc += c.run(input, fb, damp);
            }
            for a in self.alls[ch].iter_mut() {
                acc = a.run(acc);
            }
            out[ch] = acc * 3.0;
        }
        (out[0], out[1])
    }
}

// ---------------- flanger ----------------

#[derive(Default)]
pub struct Flanger {
    buf: [Vec<f32>; 2],
    w: usize,
    ph: f32,
    sr: f32,
}

impl Flanger {
    pub fn prepare(&mut self, sr: f32) {
        self.sr = sr;
        self.buf = [vec![0.0; (sr * 0.03) as usize + 8], vec![0.0; (sr * 0.03) as usize + 8]];
        self.w = 0;
    }
    pub fn reset(&mut self) {
        self.buf.iter_mut().for_each(|b| b.iter_mut().for_each(|x| *x = 0.0));
    }
    /// `rate` in Hz, `depth` and `fb` 0..1.
    #[inline]
    pub fn process(&mut self, x: f32, rate: f32, depth: f32, fb: f32) -> (f32, f32) {
        if self.buf[0].is_empty() {
            return (0.0, 0.0);
        }
        self.ph = (self.ph + rate / self.sr).fract();
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            let lfo = 0.5 + 0.5 * (TAU * self.ph + ch as f32 * FRAC_PI_2).sin();
            let d = (0.0008 + depth * 0.0035 * lfo) * self.sr;
            let y = read_frac(&self.buf[ch], self.w, d);
            self.buf[ch][self.w] = x + y * fb * 0.85;
            out[ch] = (x + y) * 0.5;
        }
        self.w = (self.w + 1) % self.buf[0].len();
        (out[0], out[1])
    }
}

// ---------------- chorus ----------------

#[derive(Default)]
pub struct Chorus {
    buf: Vec<f32>,
    w: usize,
    ph: f32,
    sr: f32,
}

impl Chorus {
    pub fn prepare(&mut self, sr: f32) {
        self.sr = sr;
        self.buf = vec![0.0; (sr * 0.06) as usize + 8];
        self.w = 0;
    }
    pub fn reset(&mut self) {
        self.buf.iter_mut().for_each(|x| *x = 0.0);
    }
    #[inline]
    pub fn process(&mut self, x: f32, rate: f32, depth: f32) -> (f32, f32) {
        if self.buf.is_empty() {
            return (0.0, 0.0);
        }
        self.ph = (self.ph + rate / self.sr).fract();
        self.buf[self.w] = x;
        let s = (TAU * self.ph).sin();
        let l = read_frac(&self.buf, self.w, (0.018 + depth * 0.006 * s) * self.sr);
        let r = read_frac(&self.buf, self.w, (0.026 - depth * 0.005 * s) * self.sr);
        self.w = (self.w + 1) % self.buf.len();
        (l, r)
    }
}

// ---------------- LFO filter (state-variable, TPT) ----------------

#[derive(Default)]
pub struct LfoFilter {
    ic1: f32,
    ic2: f32,
    ph: f32,
    sr: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FilterMode {
    LowPass,
    HighPass,
    BandPass,
}

impl LfoFilter {
    pub fn prepare(&mut self, sr: f32) {
        self.sr = sr;
        self.reset();
    }
    pub fn reset(&mut self) {
        self.ic1 = 0.0;
        self.ic2 = 0.0;
    }
    /// `cutoff` Hz, `res` 0..1, `lfo_hz` sweep speed, `depth` 0..1.
    #[inline]
    pub fn process(&mut self, x: f32, mode: FilterMode, cutoff: f32, res: f32, lfo_hz: f32, depth: f32) -> (f32, f32) {
        if self.sr <= 0.0 {
            return (0.0, 0.0);
        }
        self.ph = (self.ph + lfo_hz / self.sr).fract();
        let fc = (cutoff * (1.0 + 0.9 * depth * (TAU * self.ph).sin())).clamp(20.0, self.sr * 0.45);
        let g = (PI * fc / self.sr).tan();
        let k = 1.0 / (0.7 + res * 14.0);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        let y = match mode {
            FilterMode::LowPass => v2,
            FilterMode::BandPass => v1,
            FilterMode::HighPass => x - k * v1 - v2,
        };
        (y, y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48000.0;

    #[test]
    fn delay_echo_arrives_on_time() {
        let mut d = Delay::default();
        d.prepare(SR);
        let t = 0.25; // seconds
        let mut first = None;
        for i in 0..(SR as usize) {
            let (l, _) = d.process(if i == 0 { 1.0 } else { 0.0 }, t, 0.5, 1.0);
            if first.is_none() && l.abs() > 0.05 {
                first = Some(i);
            }
        }
        let at = first.expect("no echo");
        assert!((at as i64 - (t * SR) as i64).abs() < 30, "{at}");
    }

    #[test]
    fn reverb_has_a_tail_that_decays() {
        let mut r = Reverb::default();
        r.prepare(SR);
        let mut energy = [0.0f32; 4];
        for i in 0..(SR as usize * 4) {
            let (l, rr) = r.process(if i < 100 { 1.0 } else { 0.0 }, 0.5, 0.5);
            assert!(l.is_finite() && rr.is_finite());
            energy[i / SR as usize] += l * l + rr * rr;
        }
        assert!(energy[0] > 1e-3, "{energy:?}");
        assert!(energy[3] < energy[0] * 0.05, "{energy:?}");
    }

    #[test]
    fn all_effects_stay_stable_at_extremes() {
        let mut fl = Flanger::default();
        let mut ch = Chorus::default();
        let mut lf = LfoFilter::default();
        let mut d = Delay::default();
        fl.prepare(SR);
        ch.prepare(SR);
        lf.prepare(SR);
        d.prepare(SR);
        let mut seed = 1u32;
        for i in 0..(SR as usize * 3) {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let x = (seed >> 8) as f32 / 8_388_608.0 - 1.0;
            for (a, b) in [
                fl.process(x, 3.0, 1.0, 1.0),
                ch.process(x, 3.0, 1.0),
                lf.process(x, [FilterMode::LowPass, FilterMode::HighPass, FilterMode::BandPass][i % 3], 20000.0, 1.0, 8.0, 1.0),
                d.process(x, 0.01, 1.0, 1.0),
            ] {
                assert!(a.is_finite() && b.is_finite() && a.abs() < 50.0 && b.abs() < 50.0, "blew up at {i}");
            }
        }
    }

    #[test]
    fn lowpass_removes_highs() {
        let mut lf = LfoFilter::default();
        lf.prepare(SR);
        let mut e = 0.0;
        for i in 0..(SR as usize / 2) {
            let x = (TAU * 8000.0 * i as f32 / SR).sin();
            let (y, _) = lf.process(x, FilterMode::LowPass, 300.0, 0.0, 0.1, 0.0);
            if i > 1000 {
                e += y * y;
            }
        }
        assert!(e / (SR / 2.0) < 0.01, "{e}");
    }
}

/// Granulizer: a few seconds of what's sent in, read back as many short,
/// overlapping, scattered grains. Freeze stops recording so the cloud holds.
pub struct Granulizer {
    buf: Vec<f32>,
    w: usize,
    next_grain: i32,
    grains: [Grain; 16],
    rng: u32,
    sr: f32,
}
#[derive(Clone, Copy, Default)]
struct Grain {
    on: bool,
    pos: f32,
    rate: f32,
    age: u32,
    len: u32,
    l: f32,
    r: f32,
}
impl Default for Granulizer {
    fn default() -> Self {
        Granulizer { buf: vec![], w: 0, next_grain: 0, grains: [Grain::default(); 16], rng: 0x1234_5678, sr: 44100.0 }
    }
}
impl Granulizer {
    pub fn prepare(&mut self, sr: f32) {
        self.sr = sr;
        self.buf = vec![0.0; (sr * 3.0) as usize];
        self.reset();
    }
    pub fn reset(&mut self) {
        self.buf.iter_mut().for_each(|x| *x = 0.0);
        self.grains = [Grain::default(); 16];
        self.w = 0;
    }
    fn rnd(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }
    /// `size` and `spread` 0..1; `pitch` 0 same, 1 octave up, 2 octave down, 3 a mix.
    /// `active` false (nothing sent, not frozen) skips the work.
    pub fn process(&mut self, x: f32, size: f32, spread: f32, pitch: usize, freeze: bool, active: bool) -> (f32, f32) {
        let n = self.buf.len();
        if n == 0 {
            return (0.0, 0.0);
        }
        if !freeze {
            self.buf[self.w] = x;
        }
        self.w = (self.w + 1) % n;
        if !active && self.grains.iter().all(|g| !g.on) {
            return (0.0, 0.0);
        }
        let gl = ((0.02 + size * 0.25) * self.sr) as u32;
        self.next_grain -= 1;
        if self.next_grain <= 0 && active {
            self.next_grain = (self.sr / (14.0 + spread * 22.0) * (0.6 + self.rnd() * 0.8)) as i32;
            if let Some(slot) = self.grains.iter().position(|g| !g.on) {
                let mut rate = [1.0, 2.0, 0.5, 1.0][pitch.min(3)];
                if pitch == 3 {
                    rate = [1.0, 2.0, 0.5, 1.5][(self.rnd() * 4.0) as usize % 4];
                }
                rate *= 1.0 + (self.rnd() - 0.5) * 0.03 * spread;
                let back = gl as f32 * rate.max(1.0) + 64.0 + self.rnd() * spread * self.sr * 1.4;
                let pan = (self.rnd() * 2.0 - 1.0) * spread;
                let a = (pan + 1.0) * std::f32::consts::FRAC_PI_4;
                let pos = (self.w as f32 - back).rem_euclid(n as f32);
                self.grains[slot] = Grain { on: true, pos, rate, age: 0, len: gl.max(1), l: a.cos(), r: a.sin() };
            }
        }
        let (mut l, mut r) = (0.0, 0.0);
        for gi in 0..self.grains.len() {
            let g = &mut self.grains[gi];
            if !g.on {
                continue;
            }
            let p = g.pos as usize % n;
            let fr = g.pos - g.pos.floor();
            let s = self.buf[p] * (1.0 - fr) + self.buf[(p + 1) % n] * fr;
            let en = (std::f32::consts::PI * g.age as f32 / g.len as f32).sin();
            let v = s * en * en;
            l += v * g.l;
            r += v * g.r;
            g.pos = (g.pos + g.rate).rem_euclid(n as f32);
            g.age += 1;
            if g.age >= g.len {
                g.on = false;
            }
        }
        (l * 0.55, r * 0.55)
    }
}

#[cfg(test)]
mod grain_tests {
    use super::*;
    #[test]
    fn granulizer_makes_sound_from_input_and_stays_finite() {
        let mut g = Granulizer::default();
        g.prepare(44100.0);
        let mut energy = 0.0;
        for i in 0..44100 * 2 {
            let x = if i % 11025 < 2000 { (i as f32 * 0.05).sin() } else { 0.0 };
            let (l, r) = g.process(x, 0.4, 0.6, 3, false, true);
            assert!(l.is_finite() && r.is_finite());
            energy += l * l + r * r;
        }
        assert!(energy > 1.0);
        // silent and idle when nothing is sent
        let mut h = Granulizer::default();
        h.prepare(44100.0);
        for _ in 0..1000 {
            assert_eq!(h.process(0.0, 0.4, 0.6, 0, false, false), (0.0, 0.0));
        }
    }
}
