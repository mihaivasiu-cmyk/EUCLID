//! The alien pad: three master effects played from the alien picture.
//!
//! - Gun: LASERS. Phaser + flanger + tempo echo + space, added on top.
//! - Cigar: SMOKE. Saturation (tape / tube / fold / crush) that takes over the mix.
//! - Third eye: GRACE. A crystallizer: pitched or reversed grains that feed back
//!   into a shimmer, with a long halo of reverb, added on top.
//!
//! Each point swells in over ~0.35 s and fades out over the FADE time; the
//! slide glides (~0.18 s), and held effects breathe slowly.

use crate::fx::Reverb;
use std::f32::consts::{PI, TAU};

/// Echo divisions for the lasers, in beats: 1/32, 1/16, 1/8, 3/16, 1/4.
pub const LASER_DIVS: [f32; 5] = [0.125, 0.25, 0.5, 0.75, 1.0];
pub const LASER_DIV_NAMES: [&str; 5] = ["1/32", "1/16", "1/8", "3/16", "1/4"];
/// Grace's pitch steps going up: +1 oct, +1 oct and a fifth, +2 oct.
pub const GRACE_RATIOS: [f32; 3] = [2.0, 3.0, 4.0];
pub const GRACE_NAMES: [&str; 3] = ["+1 oct", "+1 oct +5th", "+2 oct"];

pub fn laser_div(px: f32) -> usize {
    (((px + 1.0) / 2.0 * 5.0) as usize).min(4)
}
pub fn grace_step(py: f32) -> usize {
    if py <= 0.0 { 0 } else { ((py * 3.0) as usize).min(2) }
}
pub fn smoke_drive(py: f32) -> f32 {
    1.5 * 40f32.powf((py + 1.0) / 2.0)
}
fn shape(v: f32) -> f32 {
    v.signum() * v.abs().powf(1.35)
}

/// The smoke curve for one sample: mode 0 tape, 1 tube, 2 fold, 3 crush.
pub fn smoke_curve(mode: usize, drive: f32, bias: f32, x: f32) -> f32 {
    let v = x * drive + bias * 1.5;
    match mode {
        0 => v.tanh() - (bias * 1.5).tanh(),
        1 => {
            if v > 0.0 {
                1.0 - (-v).exp()
            } else {
                -(1.0 - (v * 0.55).exp()) * 0.7
            }
        }
        2 => (v * 1.4 + bias).sin(),
        _ => {
            let lv = (24.0 / drive.sqrt()).round().max(2.0);
            (v.tanh() * lv).round() / lv
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct Point {
    pub ramp: f32,
    pub env: f32,
    pub px: f32,
    pub py: f32,
    pub d: f32,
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

/// What the plugin passes in each block.
#[derive(Clone, Copy, Default)]
pub struct Targets {
    pub on: [bool; 3],
    pub x: [f32; 3],
    pub y: [f32; 3],
    pub smoke_mode: usize,
    pub fade: f32,
    pub beat_s: f32,
}

pub struct Alien {
    sr: f32,
    pub pts: [Point; 3],
    t: f32,
    // lasers
    ap_z: [f32; 4],
    ph_phase: f32,
    fl_buf: Vec<f32>,
    fl_w: usize,
    fl_phase: f32,
    fl_last: f32,
    dl_buf: Vec<f32>,
    dl_w: usize,
    dl_hp: f32,
    dl_time: f32,
    rv1: Reverb,
    // smoke
    haze: [f32; 2],
    dc: [f32; 2],
    smoke_norm: f32,
    smoke_key: (usize, i32, i32),
    // grace
    cr_buf: Vec<f32>,
    cr_w: usize,
    cr_next: i32,
    grains: [Grain; 14],
    fb: (f32, f32),
    cr_hp: [f32; 2],
    rv2: Reverb,
    rng: u32,
}

impl Default for Alien {
    fn default() -> Self {
        Alien {
            sr: 44100.0,
            pts: [Point::default(); 3],
            t: 0.0,
            ap_z: [0.0; 4],
            ph_phase: 0.0,
            fl_buf: vec![],
            fl_w: 0,
            fl_phase: 0.0,
            fl_last: 0.0,
            dl_buf: vec![],
            dl_w: 0,
            dl_hp: 0.0,
            dl_time: 0.25,
            rv1: Reverb::default(),
            haze: [0.0; 2],
            dc: [0.0; 2],
            smoke_norm: 1.0,
            smoke_key: (99, 0, 0),
            cr_buf: vec![],
            cr_w: 0,
            cr_next: 0,
            grains: [Grain::default(); 14],
            fb: (0.0, 0.0),
            cr_hp: [0.0; 2],
            rv2: Reverb::default(),
            rng: 0x2468_ACE1,
        }
    }
}

fn one_pole(fc: f32, sr: f32) -> f32 {
    1.0 - (-TAU * fc / sr).exp()
}

impl Alien {
    pub fn prepare(&mut self, sr: f32) {
        self.sr = sr;
        self.fl_buf = vec![0.0; (sr * 0.05) as usize + 4];
        self.dl_buf = vec![0.0; (sr * 2.0) as usize + 4];
        self.cr_buf = vec![0.0; (sr * 4.0) as usize];
        self.rv1.prepare(sr);
        self.rv2.prepare(sr);
        self.reset();
    }
    pub fn reset(&mut self) {
        self.pts = [Point::default(); 3];
        self.ap_z = [0.0; 4];
        self.fl_buf.iter_mut().for_each(|x| *x = 0.0);
        self.dl_buf.iter_mut().for_each(|x| *x = 0.0);
        self.cr_buf.iter_mut().for_each(|x| *x = 0.0);
        self.grains = [Grain::default(); 14];
        self.fb = (0.0, 0.0);
        self.haze = [0.0; 2];
        self.dc = [0.0; 2];
        self.rv1.reset();
        self.rv2.reset();
    }
    fn rnd(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }
    /// Once per block: glide the slides toward the targets.
    pub fn block(&mut self, tg: &Targets, block_s: f32) {
        let gl = 1.0 - (-block_s / 0.18).exp();
        for i in 0..3 {
            let p = &mut self.pts[i];
            if tg.on[i] {
                p.px += (shape(tg.x[i]) - p.px) * gl;
                p.py += (shape(tg.y[i]) - p.py) * gl;
                let d = (tg.x[i] * tg.x[i] + tg.y[i] * tg.y[i]).sqrt().min(1.0);
                p.d += (d - p.d) * gl;
            }
        }
        self.dl_time += (tg.beat_s * LASER_DIVS[laser_div(self.pts[0].px)] - self.dl_time) * (1.0 - (-block_s / 0.25).exp());
        let sm = &self.pts[1];
        let drive = smoke_drive(sm.py);
        let key = (tg.smoke_mode, (drive * 10.0) as i32, (sm.px * 100.0) as i32);
        if key != self.smoke_key {
            self.smoke_key = key;
            let mut mx = 1e-6f32;
            for i in 0..=32 {
                let x = i as f32 / 16.0 - 1.0;
                mx = mx.max(smoke_curve(tg.smoke_mode, drive, sm.px * 0.8, x).abs());
            }
            self.smoke_norm = 1.0 / mx;
        }
    }
    /// One stereo sample through lasers -> smoke -> grace.
    #[inline]
    pub fn process(&mut self, l: f32, r: f32, tg: &Targets) -> (f32, f32) {
        let sr = self.sr;
        self.t += 1.0 / sr;
        let fade = tg.fade.clamp(0.1, 12.0);
        for i in 0..3 {
            let p = &mut self.pts[i];
            p.ramp = (p.ramp + if tg.on[i] { 1.0 / (0.35 * sr) } else { -1.0 / (fade * sr) }).clamp(0.0, 1.0);
            p.env = p.ramp * p.ramp * (3.0 - 2.0 * p.ramp);
        }
        let [la, sm, gr] = self.pts;
        if la.env == 0.0 && sm.env == 0.0 && gr.env == 0.0 && self.fl_last == 0.0 {
            // nothing touched: keep the grace buffer fed so it can start straight away
            if !self.cr_buf.is_empty() {
                self.cr_buf[self.cr_w] = (l + r) * 0.5;
                self.cr_w = (self.cr_w + 1) % self.cr_buf.len();
            }
            return (l, r);
        }
        let breathe = |rate: f32, amt: f32, t: f32| 1.0 + amt * (t * rate).sin();
        let (mut ol, mut or) = (l, r);
        // ---- lasers ----
        if la.env > 0.0 || self.fl_last.abs() > 1e-7 {
            let send = la.env * la.env;
            let x = (l + r) * 0.5 * send;
            let rate = 0.3 * 2f32.powf((la.px + 1.0) * 2.5) * breathe(0.7, 0.08, self.t);
            self.ph_phase = (self.ph_phase + rate / sr) % 1.0;
            let depth = (300.0 + (la.py + 1.0) * 900.0) * breathe(0.45, 0.12, self.t);
            let lfo = (self.ph_phase * TAU).sin();
            let mut y = x;
            for k in 0..4 {
                let f = (600.0 + k as f32 * 500.0 + depth * lfo).clamp(40.0, sr * 0.45);
                let tn = (PI * f / sr).tan();
                let a = (tn - 1.0) / (tn + 1.0);
                let out = a * y + self.ap_z[k];
                self.ap_z[k] = y - a * out;
                y = out;
            }
            let ph = x + y;
            self.fl_phase = (self.fl_phase + rate / 3.0 / sr) % 1.0;
            let fd = (0.004 + 0.0015 * (1.3 + la.py) * (self.fl_phase * TAU).sin()).clamp(0.0005, 0.045) * sr;
            let n = self.fl_buf.len();
            let rp = (self.fl_w as f32 - fd).rem_euclid(n as f32);
            let i0 = rp as usize % n;
            let fr = rp - rp.floor();
            let fl = self.fl_buf[i0] * (1.0 - fr) + self.fl_buf[(i0 + 1) % n] * fr;
            let ffb = 0.3 + 0.55 * la.py.max(0.0);
            self.fl_buf[self.fl_w] = ph + fl * ffb;
            self.fl_w = (self.fl_w + 1) % n;
            let mix = (fl + ph) * 0.5;
            let n2 = self.dl_buf.len();
            let dd = (self.dl_time * sr).clamp(1.0, n2 as f32 - 2.0);
            let rp = (self.dl_w as f32 - dd).rem_euclid(n2 as f32);
            let i0 = rp as usize % n2;
            let fr = rp - rp.floor();
            let echo = self.dl_buf[i0] * (1.0 - fr) + self.dl_buf[(i0 + 1) % n2] * fr;
            self.dl_hp += (echo - self.dl_hp) * one_pole(300.0, sr);
            let hp = echo - self.dl_hp;
            let dfb = 0.25 + 0.62 * la.py.max(0.0);
            self.dl_buf[self.dl_w] = mix + hp * dfb;
            self.dl_w = (self.dl_w + 1) % n2;
            let (rl, rr) = self.rv1.process(mix + hp, 0.85, 0.3);
            let rg = 0.1 + 0.45 * la.d;
            let wet = 0.45 * la.env.sqrt();
            ol += (mix + hp * 0.8 + rl * rg) * wet;
            or += (mix + hp * 0.8 + rr * rg) * wet;
            self.fl_last = if la.env == 0.0 { fl * 0.999 } else { 1.0 };
            if la.env == 0.0 && fl.abs() < 1e-6 && echo.abs() < 1e-6 {
                self.fl_last = 0.0;
            }
        }
        // ---- smoke ----
        if sm.env > 0.0 {
            let drive = smoke_drive(sm.py) * breathe(0.9, 0.06, self.t);
            let bias = sm.px * 0.8 + 0.05 * (self.t * 0.6).sin();
            let k = one_pole(18000.0 * 0.11f32.powf(sm.d), sr);
            let kdc = one_pole(12.0, sr);
            let wet = (sm.env * PI / 2.0).sin();
            let dry = (sm.env * PI / 2.0).cos();
            let mut s = [ol, or];
            for (ch, v) in s.iter_mut().enumerate() {
                let y = smoke_curve(tg.smoke_mode, drive, bias, v.clamp(-1.5, 1.5)) * self.smoke_norm;
                self.haze[ch] += (y - self.haze[ch]) * k;
                // the bias leaves an offset: take it out so nothing after builds on it
                self.dc[ch] += (self.haze[ch] - self.dc[ch]) * kdc;
                *v = *v * dry + (self.haze[ch] - self.dc[ch]) * 0.75 * wet;
            }
            ol = s[0];
            or = s[1];
        }
        // ---- grace ----
        let n = self.cr_buf.len();
        if n > 0 {
            let send = gr.env * gr.env;
            let fbk = (0.15 + 0.65 * gr.d) * gr.env.sqrt();
            self.cr_buf[self.cr_w] = ((ol + or) * 0.5).clamp(-1.5, 1.5) * send.max(if gr.env > 0.0 { 0.0 } else { 1.0 }) + (self.fb.0 + self.fb.1) * 0.5 * fbk;
            self.cr_w = (self.cr_w + 1) % n;
            if gr.env > 0.0 || self.grains.iter().any(|g| g.on) {
                let size = (0.5 - gr.px * 0.5).clamp(0.0, 1.0);
                let gl = ((0.025 + size * size * 0.4) * sr) as u32;
                let rev = (-gr.py).max(0.0);
                let ratio = GRACE_RATIOS[grace_step(gr.py)];
                self.cr_next -= 1;
                if self.cr_next <= 0 && gr.env > 0.0 {
                    self.cr_next = (gl as f32 / (2.2 + (1.0 - size) * 3.0)) as i32;
                    if let Some(slot) = self.grains.iter().position(|g| !g.on) {
                        let reverse = self.rnd() < rev;
                        let rate = if reverse { -1.0 } else { 1.0 } * ratio * (1.0 + (self.rnd() - 0.5) * 0.004);
                        let back = if reverse { gl as f32 * 1.2 + self.rnd() * sr * 0.3 } else { gl as f32 * ratio + 256.0 + self.rnd() * sr * 0.2 };
                        let a = self.rnd() * PI / 2.0;
                        let pos = (self.cr_w as f32 - back).rem_euclid(n as f32);
                        self.grains[slot] = Grain { on: true, pos, rate, age: 0, len: gl.max(1), l: a.cos(), r: a.sin() };
                    }
                }
                let (mut sl, mut sr2) = (0.0, 0.0);
                for gi in 0..self.grains.len() {
                    let g = &mut self.grains[gi];
                    if !g.on {
                        continue;
                    }
                    let p = g.pos as usize % n;
                    let fr = g.pos - g.pos.floor();
                    let s = self.cr_buf[p] * (1.0 - fr) + self.cr_buf[(p + 1) % n] * fr;
                    let en = (PI * g.age as f32 / g.len as f32).sin();
                    let v = s * en * en;
                    sl += v * g.l;
                    sr2 += v * g.r;
                    g.pos = (g.pos + g.rate).rem_euclid(n as f32);
                    g.age += 1;
                    if g.age >= g.len {
                        g.on = false;
                    }
                }
                let norm = 1.0 / (2.2 + (1.0 - size) * 3.0).sqrt();
                let (sl, sr2) = (sl * norm, sr2 * norm);
                self.fb = ((sl * 0.6).tanh(), (sr2 * 0.6).tanh());
                let k = one_pole(250.0, sr);
                self.cr_hp[0] += (self.fb.0 - self.cr_hp[0]) * k;
                self.cr_hp[1] += (self.fb.1 - self.cr_hp[1]) * k;
                let (cl, crr) = (self.fb.0 - self.cr_hp[0], self.fb.1 - self.cr_hp[1]);
                let (rl, rr) = self.rv2.process(((cl + crr) * 0.5 + (ol + or) * 0.5 * send) * 0.6, 0.9, 0.1);
                let wet = 0.6 * gr.env.sqrt();
                let rg = (0.2 + 0.5 * gr.d) * gr.env.sqrt();
                ol += cl * wet + rl * rg;
                or += crr * wet + rr * rg;
            } else {
                self.fb = (0.0, 0.0);
            }
        }
        (ol, or)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(on: [bool; 3], x: f32, y: f32, secs: f32) -> (Alien, f32, bool) {
        let mut a = Alien::default();
        a.prepare(44100.0);
        let tg = Targets { on, x: [x; 3], y: [y; 3], smoke_mode: 1, fade: 2.2, beat_s: 0.5 };
        let mut peak = 0.0f32;
        let mut finite = true;
        let n = (44100.0 * secs) as usize;
        for i in 0..n {
            if i % 256 == 0 {
                a.block(&tg, 256.0 / 44100.0);
            }
            let x = if i % 11025 < 300 { ((i as f32) * 0.07).sin() * 0.8 } else { 0.0 };
            let (l, r) = a.process(x, x, &tg);
            finite &= l.is_finite() && r.is_finite();
            peak = peak.max(l.abs()).max(r.abs());
        }
        (a, peak, finite)
    }

    #[test]
    fn untouched_pad_passes_sound_straight_through() {
        let mut a = Alien::default();
        a.prepare(44100.0);
        let tg = Targets { fade: 2.2, beat_s: 0.5, ..Default::default() };
        a.block(&tg, 0.01);
        assert_eq!(a.process(0.3, -0.2, &tg), (0.3, -0.2));
    }

    #[test]
    fn every_point_stays_finite_and_bounded() {
        for on in [[true, false, false], [false, true, false], [false, false, true], [true, true, true]] {
            for (x, y) in [(0.0, 0.0), (1.0, 1.0), (-1.0, -1.0), (0.7, -0.4)] {
                let (_, peak, finite) = run(on, x, y, 3.0);
                assert!(finite, "{on:?} {x} {y}");
                assert!(peak < 8.0, "{on:?} {x} {y} peak {peak}");
            }
        }
    }

    #[test]
    fn swells_in_and_fades_out_over_the_fade_time() {
        let (mut a, _, _) = run([false, false, true], 0.3, 0.3, 1.0);
        assert!(a.pts[2].env > 0.99);
        let tg = Targets { on: [false; 3], fade: 2.0, beat_s: 0.5, smoke_mode: 1, ..Default::default() };
        for _ in 0..44100 {
            a.process(0.0, 0.0, &tg);
        }
        let mid = a.pts[2].env;
        assert!(mid > 0.2 && mid < 0.8, "half-way through the fade: {mid}");
        for _ in 0..44100 * 2 {
            a.process(0.0, 0.0, &tg);
        }
        assert_eq!(a.pts[2].env, 0.0);
    }

    #[test]
    fn smoke_curves_are_bounded() {
        for mode in 0..4 {
            for i in 0..=40 {
                let x = i as f32 / 20.0 - 1.0;
                assert!(smoke_curve(mode, 60.0, 0.8, x).abs() <= 2.0);
            }
        }
    }
}
