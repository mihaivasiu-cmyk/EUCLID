// The alien pad: press a point on the picture and slide. Included into editor.rs.

const PAD_COL: [Color32; 3] = [
    Color32::from_rgb(0x7c, 0xff, 0x4f),
    Color32::from_rgb(0xff, 0xb8, 0x70),
    Color32::from_rgb(0xbf, 0xe8, 0xff),
];
const PAD_CAP_COL: [Color32; 3] = [
    Color32::from_rgb(0xa6, 0xff, 0x86),
    Color32::from_rgb(0xff, 0xc4, 0x8a),
    Color32::from_rgb(0xcf, 0xee, 0xff),
];
const PAD_NAME: [&str; 3] = ["Gun · lasers", "Cigar · smoke", "Third eye · grace"];
/// Where each point sits on the cameo (design units).
const PAD_AT: [(f32, f32); 3] = [(51.0, 294.0), (219.0, 353.0), (175.0, 287.0)];
const EYES: [(f32, f32); 2] = [(155.0, 298.0), (195.0, 297.0)];
const BROW: (f32, f32) = (175.0, 274.0);
const EMBER: (f32, f32) = (219.0, 353.0);
const PAD_REACH: f32 = 130.0;
const FADE_PURPLE: Color32 = Color32::from_rgb(0xb9, 0xa8, 0xff);

struct Beam {
    t0: f32,
    ang: f32,
    col: Color32,
    sp: f32,
    k: f32,
}
struct Puff {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    r: f32,
    age: f32,
    life: f32,
    m: usize,
    w: f32,
}
struct Crys {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    s: f32,
    age: f32,
    life: f32,
    hue: f32,
    rot: f32,
}

pub struct Pad {
    active: Option<usize>,
    origin: (f32, f32),
    fade_drag: Option<(f32, f32)>,
    t0: Instant,
    last_t: f32,
    last_beam: f32,
    beams: Vec<Beam>,
    puffs: Vec<Puff>,
    crys: Vec<Crys>,
    rng: Rng,
    pub busy: bool,
}

impl Default for Pad {
    fn default() -> Self {
        Pad {
            active: None,
            origin: (0.0, 0.0),
            fade_drag: None,
            t0: Instant::now(),
            last_t: 0.0,
            last_beam: 0.0,
            beams: vec![],
            puffs: vec![],
            crys: vec![],
            rng: Rng(0x51ED_2701),
            busy: false,
        }
    }
}

impl Pad {
    fn rnd(&mut self) -> f32 {
        self.rng.f32()
    }
}

/// Light added on top (egui adds colours whose alpha is zero).
fn glow_col(c: Color32, a: f32) -> Color32 {
    let a = a.clamp(0.0, 1.0);
    Color32::from_rgba_premultiplied((c.r() as f32 * a) as u8, (c.g() as f32 * a) as u8, (c.b() as f32 * a) as u8, 0)
}
fn hsl(h: f32, s: f32, l: f32) -> Color32 {
    let h = h.rem_euclid(360.0) / 60.0;
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    Color32::from_rgb(((r + m) * 255.0) as u8, ((g + m) * 255.0) as u8, ((b + m) * 255.0) as u8)
}

impl<'u> Gx<'u> {
    /// A soft round glow: rings of added light, brightest in the middle.
    fn glow(&self, x: f32, y: f32, r: f32, c: Color32, a: f32) {
        for i in 0..6 {
            let f = 1.0 - i as f32 / 6.0;
            self.circle(x, y, r * f, Some(glow_col(c, a * 0.22)), None);
        }
    }
    fn ellipse(&self, x: f32, y: f32, rx: f32, ry: f32, fill: Color32, stroke: Option<(Color32, f32)>) {
        let pts: Vec<Pos2> = (0..32).map(|i| {
            let a = i as f32 / 32.0 * TAU;
            self.pt(x + a.cos() * rx, y + a.sin() * ry)
        }).collect();
        let st = stroke.map(|(c, w)| Stroke::new(w * self.s.max(0.75), c)).unwrap_or(Stroke::NONE);
        self.p.add(Shape::convex_polygon(pts, fill, st));
    }
}

fn pad_readout(i: usize, c: &C) -> (String, String) {
    let ap = &c.params.alien;
    let (px, py) = (ap.x(i).value(), ap.y(i).value());
    let d = (px * px + py * py).sqrt().min(1.0);
    match i {
        0 => (
            format!("Lasers · echo {}", crate::alien::LASER_DIV_NAMES[crate::alien::laser_div(px)]),
            format!("feedback {:.0}% · space {:.0}%", (0.25 + 0.62 * py.max(0.0)) * 100.0, d * 100.0),
        ),
        1 => (
            format!("Smoke {} · drive {:.0}×", smoke_name(c).to_lowercase(), crate::alien::smoke_drive(py)),
            format!("bias {}{:.0} · haze {:.0}%", if px > 0.0 { "+" } else { "" }, px * 100.0, d * 100.0),
        ),
        _ => (
            if py < -0.05 {
                format!("Grace · reverse {:.0}%", -py * 100.0)
            } else {
                format!("Grace · {}", crate::alien::GRACE_NAMES[crate::alien::grace_step(py)])
            },
            format!("crystals {:.0} ms · shimmer {:.0}%", (0.025 + (0.5 - px * 0.5).clamp(0.0, 1.0).powi(2) * 0.4) * 1000.0, d * 100.0),
        ),
    }
}

fn set_pad_xy(c: &C, i: usize, x: f32, y: f32) {
    let ap = &c.params.alien;
    c.setter.set_parameter(ap.x(i), x);
    c.setter.set_parameter(ap.y(i), y);
}

/// The points, the pills under the picture, and the captions.
fn alien_pad(g: &mut Gx, c: &C, v: &mut View) {
    let ap = &c.params.alien;
    let latch = ap.latch.value();
    let (cx, cy, r) = (144.0, 282.0, 116.0);
    let ptr = g.pointer();
    let in_cam = ptr.map(|(x, y)| ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() < r + 10.0).unwrap_or(false);
    let (pressed, down) = g.ui.ctx().input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down() && !i.pointer.primary_released()));
    let now = v.pad.t0.elapsed().as_secs_f32();
    let env: [f32; 3] = std::array::from_fn(|i| c.shared.alien_env[i].load(Ordering::Relaxed));

    for i in 0..3 {
        let (sx, sy) = PAD_AT[i];
        let on = ap.on(i).value();
        let tip = if on && latch && v.pad.active != Some(i) {
            format!("{}: held on. Click to stop", PAD_NAME[i])
        } else {
            format!("{}: press and slide in any direction", PAD_NAME[i])
        };
        let resp = g.hit(("pad", i), sx - 18.0, sy - 18.0, 36.0, 36.0).on_hover_text(tip);
        if pressed && resp.hovered() && v.pad.active.is_none() {
            if on && latch {
                set_bool(c, ap.on(i), false);
            } else if let Some(p) = ptr {
                c.setter.begin_set_parameter(ap.on(i));
                c.setter.begin_set_parameter(ap.x(i));
                c.setter.begin_set_parameter(ap.y(i));
                c.setter.set_parameter(ap.on(i), true);
                set_pad_xy(c, i, 0.0, 0.0);
                v.pad.active = Some(i);
                v.pad.origin = p;
            }
        }
        if v.pad.active == Some(i) {
            if let Some((px, py)) = ptr {
                let (x0, y0) = v.pad.origin;
                set_pad_xy(c, i, ((px - x0) / PAD_REACH).clamp(-1.0, 1.0), ((y0 - py) / PAD_REACH).clamp(-1.0, 1.0));
                if down {
                    // a dashed line from where you pressed to the pointer
                    let pts = [g.pt(x0, y0), g.pt(px, py)];
                    g.p.extend(Shape::dashed_line(&pts, Stroke::new(1.5 * g.s.max(0.75), alpha(PAD_COL[i], 0.8)), 4.0 * g.s, 3.0 * g.s));
                    g.circle(px, py, 5.0, Some(PAD_COL[i]), None);
                }
            }
            if !down {
                if !latch {
                    c.setter.set_parameter(ap.on(i), false);
                }
                c.setter.end_set_parameter(ap.x(i));
                c.setter.end_set_parameter(ap.y(i));
                c.setter.end_set_parameter(ap.on(i));
                v.pad.active = None;
            }
        }
        if in_cam || on || env[i] > 0.0 {
            let pul = 1.0 + 0.12 * (now * 4.0 + sx).sin();
            g.circle(sx, sy, if on { 12.0 } else { 8.0 } * pul, None, Some((if on { PAD_COL[i] } else { Color32::from_rgba_unmultiplied(255, 240, 200, 180) }, if on { 2.0 } else { 1.2 })));
            if resp.hovered() {
                g.circle(sx, sy, 15.0, None, Some((T_, 1.0)));
            }
        }
    }

    // captions, or what the touched effect is doing
    let showing = v.pad.active.or_else(|| (0..3).rev().find(|&i| ap.on(i).value()));
    if let Some(i) = showing {
        let (l1, l2) = pad_readout(i, c);
        g.cap(&l1, 144.0, 416.0, PAD_COL[i], CT, 10.0);
        g.text(&l2, 144.0, 434.0, Fnt::Mono, 11.0, T_, CT, 0.0);
    } else if v.pad.fade_drag.is_some() {
        let f = ap.fade.value();
        g.cap("Fade-out after you let go", 144.0, 416.0, FADE_PURPLE, CT, 10.0);
        let note = if f < 0.4 { " · almost a cut" } else if f > 6.0 { " · long dissolve" } else { "" };
        g.text(&format!("{f:.1} s{note}"), 144.0, 434.0, Fnt::Mono, 11.0, T_, CT, 0.0);
    } else {
        g.cap(PAD_NAME[0], 82.0, 416.0, PAD_CAP_COL[0], CT, 10.0);
        g.cap(PAD_NAME[1], 208.0, 416.0, PAD_CAP_COL[1], CT, 10.0);
        g.cap(PAD_NAME[2], 144.0, 434.0, PAD_CAP_COL[2], CT, 10.0);
    }

    // latch, smoke flavour, fade
    let ltip = if latch { "Effects keep going after you let go. Click a glowing point to stop it" } else { "Keep an effect going after you let go" };
    if pill(g, "kp-latch", 28.0, 448.0, 62.0, 24.0, "Latch", latch, PillOpt { tip: ltip, ..Default::default() }).clicked() {
        set_bool(c, &ap.latch, !latch);
        if latch {
            for i in 0..3 {
                if v.pad.active != Some(i) && ap.on(i).value() {
                    set_bool(c, ap.on(i), false);
                }
            }
        }
    }
    let sm = format!("{} ›", smoke_name(c));
    if pill(g, "kp-smoke", 96.0, 448.0, 80.0, 24.0, &sm, false, PillOpt { tip: "Cigar flavour: Tape warm, Tube fat, Fold metallic, Crush broken digital", ..Default::default() }).clicked() {
        cycle_enum(c, &ap.smoke_mode);
    }
    let fade = ap.fade.value();
    let fresp = g.hit("kp-fade", 182.0, 448.0, 82.0, 24.0).on_hover_text(format!("Fade-out {fade:.1} s: drag up or down (0.1–12 s), double-click for 2.2 s"));
    if fresp.double_clicked() {
        v.pad.fade_drag = None;
        c.setter.begin_set_parameter(&ap.fade);
        c.setter.set_parameter(&ap.fade, 2.2);
        c.setter.end_set_parameter(&ap.fade);
    } else if pressed && fresp.hovered() {
        if let Some((_, y)) = ptr {
            c.setter.begin_set_parameter(&ap.fade);
            v.pad.fade_drag = Some((ap.fade.unmodulated_normalized_value(), y));
        }
    }
    if let Some((f0, y0)) = v.pad.fade_drag {
        if let Some((_, y)) = ptr {
            c.setter.set_parameter_normalized(&ap.fade, (f0 + (y0 - y) / 120.0).clamp(0.0, 1.0));
        }
        if !down {
            c.setter.end_set_parameter(&ap.fade);
            v.pad.fade_drag = None;
        }
    }
    let fon = v.pad.fade_drag.is_some();
    if fon {
        g.fill_rr(182.0, 448.0, 82.0, 24.0, 12.0, alpha(FADE_PURPLE, 0.16));
    }
    g.stroke_rr(182.0, 448.0, 82.0, 24.0, 12.0, if fon { FADE_PURPLE } else { LINE }, 1.0);
    g.text(&format!("Fade {fade:.1} s"), 223.0, 460.5, Fnt::Sans, 11.0, if fon { FADE_PURPLE } else { T_ }, CT, 0.3);
}

/// The animations, drawn over the picture: eyes, third eye, ember, beams, crystals, smoke.
fn alien_fx(g: &mut Gx, c: &C, v: &mut View) {
    let ap = &c.params.alien;
    let now = v.pad.t0.elapsed().as_secs_f32();
    let dt = (now - v.pad.last_t).clamp(0.0, 0.1);
    v.pad.last_t = now;
    let k = dt * 60.0; // the web version stepped once per 60 Hz frame
    let env: [f32; 3] = std::array::from_fn(|i| c.shared.alien_env[i].load(Ordering::Relaxed));
    let pxy = |i: usize| (ap.x(i).value(), ap.y(i).value());
    let lvl = c.shared.out_level.load(Ordering::Relaxed).min(1.0);
    let old = g.p.clip_rect();
    g.p.set_clip_rect(g.rc(144.0 - 123.0, 282.0 - 123.0, 246.0, 246.0).intersect(old));

    // ---- grace: the eyes turn white-gold and a third eye opens ----
    let (gx_, gy_) = pxy(2);
    let gd = (gx_ * gx_ + gy_ * gy_).sqrt().min(1.0);
    let a = env[2] * (0.6 + 0.4 * lvl);
    if env[2] > 0.02 {
        let h = (0.35 + 0.65 * gd) * env[2];
        g.ellipse(175.0, 305.0, 52.0, 70.0, glow_col(Color32::from_rgb(120, 170, 255), a * (0.12 + h * 0.18)), None);
        for (ex, ey) in EYES {
            g.glow(ex, ey, 8.0 + h * 8.0, Color32::from_rgb(255, 225, 140), a);
            g.circle(ex, ey, 2.5 + h * 2.0, Some(glow_col(Color32::WHITE, a)), None);
        }
        let (fx, fy) = BROW;
        g.glow(fx, fy, 22.0 + h * 14.0, Color32::from_rgb(255, 240, 190), a * 0.55);
        let open = env[2] * (0.55 + 0.45 * h);
        g.ellipse(fx, fy, 5.0 * open + 1.0, 12.0, Color32::from_rgba_unmultiplied(255, 250, 230, (env[2] * 255.0) as u8), Some((Color32::from_rgba_unmultiplied(60, 30, 10, (env[2] * 255.0) as u8), 1.5)));
        if open > 0.25 {
            let iy = fy + (now * 2.0).sin() * 2.0;
            let ir = (4.5f32).min(5.0 * open);
            g.circle(fx, iy, ir, Some(hsl(now * 60.0, 0.9, 0.7)), None);
            g.circle(fx, iy, ir * 0.4, Some(Color32::from_rgb(0x12, 0x0a, 0x30)), None);
        }
    }

    // ---- the cigar ember: always smoulders, glows hard while smoking ----
    let (sx_, sy_) = pxy(1);
    let glow = (0.35 + 0.25 * (now * 7.0).sin() * (now * 3.1).sin() + env[1] * (0.5 + 0.5 * (sy_ + 1.0) / 2.0)).clamp(0.0, 1.4);
    g.glow(EMBER.0, EMBER.1, 5.0 + glow * 9.0, Color32::from_rgb(255, 90, 20), glow.min(1.0));
    g.circle(EMBER.0, EMBER.1, 1.5 + glow * 1.5, Some(glow_col(Color32::from_rgb(255, 240, 180), glow.min(1.0))), None);

    // ---- laser beams on the echo rhythm, fanned by left/right ----
    let (lx, ly) = pxy(0);
    let ld = (lx * lx + ly * ly).sqrt().min(1.0);
    let (gun_x, gun_y) = PAD_AT[0];
    if env[0] > 0.05 {
        let beat = 60.0 / c.shared.tempo.load(Ordering::Relaxed).max(30.0);
        let every = beat * crate::alien::LASER_DIVS[crate::alien::laser_div(lx)];
        if now - v.pad.last_beam > every {
            v.pad.last_beam = now;
            if v.pad.rnd() < env[0] {
                let cols = [Color32::from_rgb(0x7c, 0xff, 0x4f), Color32::from_rgb(0xff, 0x3f, 0xd0), Color32::from_rgb(0x3f, 0xe0, 0xff), Color32::from_rgb(0xff, 0xf3, 0x6a)];
                for j in 0..1 + (ly.max(0.0) * 3.0).round() as usize {
                    let ci = (v.pad.rnd() * 4.0) as usize % 4;
                    let spread = (v.pad.rnd() - 0.5) * (0.15 + ld * 0.6);
                    v.pad.beams.push(Beam { t0: now + j as f32 * 0.06, ang: -PI / 2.0 + lx + spread, col: cols[ci], sp: 380.0 + ld * 420.0, k: env[0] });
                }
            }
        }
    }
    v.pad.beams.retain(|b| now - b.t0 < 0.9);
    for b in &v.pad.beams {
        let age = now - b.t0;
        if age < 0.0 {
            continue;
        }
        let hd = age * b.sp;
        let tl = (hd - 150.0).max(0.0);
        let (ca, sa) = (b.ang.cos(), b.ang.sin());
        let a = (1.0 - age / 0.9) * b.k;
        let (x1, y1, x2, y2) = (gun_x + ca * tl, gun_y + sa * tl, gun_x + ca * hd, gun_y + sa * hd);
        g.line(x1, y1, x2, y2, glow_col(b.col, a * 0.35), 9.0);
        g.line(x1, y1, x2, y2, glow_col(b.col, a), 2.5);
    }
    if env[0] > 0.02 {
        let f = 0.5 + 0.5 * (now * 40.0).sin();
        g.circle(gun_x, gun_y, (6.0 + f * 6.0) * env[0], Some(glow_col(Color32::from_rgb(0xd8, 0xff, 0xb0), (0.5 + f * 0.4) * env[0])), None);
    }

    // ---- crystals rising from the third eye ----
    if env[2] > 0.03 {
        let n = (1.0 + gd * 3.0) * k;
        let mut i = 0.0;
        while i < n {
            if v.pad.rnd() < 0.6 * env[2] * (n - i).min(1.0) && v.pad.crys.len() < 160 {
                let (r1, r2, r3, r4, r5, r6, r7) = (v.pad.rnd(), v.pad.rnd(), v.pad.rnd(), v.pad.rnd(), v.pad.rnd(), v.pad.rnd(), v.pad.rnd());
                v.pad.crys.push(Crys {
                    x: BROW.0 + (r1 - 0.5) * 30.0,
                    y: BROW.1,
                    vx: (r2 - 0.5) * (0.6 + gx_.max(0.0) * 2.5),
                    vy: if gy_ < -0.05 { -(0.3 + r3 * 0.4) } else { -(1.0 + r3 * 1.6) * (1.0 + gy_.max(0.0)) },
                    s: 2.0 + r4 * if gx_ < 0.0 { 6.0 } else { 3.0 },
                    age: 0.0,
                    life: 70.0 + r5 * 90.0,
                    hue: 180.0 + r6 * 80.0,
                    rot: r7 * 3.0,
                });
            }
            i += 1.0;
        }
    }
    v.pad.crys.retain(|c| c.age < c.life);
    for cr in v.pad.crys.iter_mut() {
        cr.age += k;
        cr.x += (cr.vx + (cr.age * 0.05 + cr.rot).sin() * 0.3) * k;
        cr.y += cr.vy * k;
        cr.rot += 0.05 * k;
        let a = (PI * cr.age / cr.life).sin().max(0.0) * 0.9;
        let (s, ca, sa) = (cr.s, cr.rot.cos(), cr.rot.sin());
        let pts: Vec<Pos2> = [(0.0, -s * 1.6), (s * 0.7, 0.0), (0.0, s * 1.6), (-s * 0.7, 0.0)]
            .iter()
            .map(|&(x, y)| g.pt(cr.x + x * ca - y * sa, cr.y + x * sa + y * ca))
            .collect();
        g.p.add(Shape::convex_polygon(pts, glow_col(hsl(cr.hue, 0.9, 0.8), a), Stroke::NONE));
    }

    // ---- smoke from the cigar: lazy when idle, thick when you play it ----
    let mode = ap.smoke_mode.value() as usize;
    let s_on = ap.smk_on.value();
    let rate = if env[1] > 0.03 { (1.5 + (sy_ + 1.0) / 2.0 * 4.0) * env[1] } else if v.pad.rnd() < 0.04 * k { 0.5 } else { 0.0 };
    let n = rate * if env[1] > 0.03 { k } else { 1.0 };
    let mut i = 0.0;
    while i < n {
        if (n - i >= 1.0 || v.pad.rnd() < n - i) && v.pad.puffs.len() < 150 {
            let (r1, r2, r3, r4, r5, r6) = (v.pad.rnd(), v.pad.rnd(), v.pad.rnd(), v.pad.rnd(), v.pad.rnd(), v.pad.rnd());
            v.pad.puffs.push(Puff {
                x: EMBER.0 + (r1 - 0.5) * 4.0,
                y: EMBER.1 - 3.0,
                vx: (r2 - 0.5) * 0.6 + if s_on { sx_ * 0.8 } else { 0.0 },
                vy: -(0.5 + r3 * 0.9) * if s_on { 1.6 } else { 1.0 },
                r: 2.0 + r4 * 3.0,
                age: 0.0,
                life: 60.0 + r5 * 80.0,
                m: mode,
                w: r6 * 6.0,
            });
        }
        i += 1.0;
    }
    let pcols = [Color32::from_rgb(0xd8, 0xd0, 0xc0), Color32::from_rgb(0xff, 0xc8, 0x90), Color32::from_rgb(0xd0, 0xa0, 0xff), Color32::from_rgb(0x80, 0xff, 0x90)];
    v.pad.puffs.retain(|p| p.age < p.life);
    for p in v.pad.puffs.iter_mut() {
        p.age += k;
        p.x += (p.vx + (p.age * 0.07 + p.w).sin() * 0.45) * k;
        p.y += p.vy * k;
        p.vy *= 0.995f32.powf(k);
        p.r += 0.12 * k;
        let a = (1.0 - p.age / p.life).powf(1.5) * 0.15;
        if p.m == 3 {
            let (qx, qy) = ((p.x / 4.0).round() * 4.0, (p.y / 4.0).round() * 4.0);
            g.fill_rr(qx, qy, 4.0 + (p.r as i32 % 4) as f32, 4.0, 0.0, alpha(pcols[3], a));
        } else {
            g.circle(p.x, p.y, p.r, Some(alpha(pcols[p.m], a)), None);
        }
    }

    g.p.set_clip_rect(old);
    v.pad.busy = v.pad.active.is_some()
        || v.pad.fade_drag.is_some()
        || env.iter().any(|&e| e > 0.0)
        || !v.pad.beams.is_empty()
        || !v.pad.crys.is_empty()
        || v.pad.puffs.len() > 0;
}

fn smoke_name(c: &C) -> &'static str {
    ["Tape", "Tube", "Fold", "Crush"][c.params.alien.smoke_mode.value() as usize]
}
