// The sample editor: a big waveform with start/end, fades, zoom and audition.
// Nothing is cut from the file; the edits are kept with the project. Included into editor.rs.

use crate::project::SampleEdit;

const WR: (f32, f32, f32, f32) = (24.0, 152.0, 1112.0, 372.0);
const OVR: (f32, f32, f32, f32) = (24.0, 534.0, 1112.0, 26.0);

#[derive(Clone, Copy)]
enum EdDrag {
    In,
    Out,
    Fi,
    Fo,
    Wave { x0: f32 },
    Ov { v0: f32, x0: f32 },
    Cell { i: usize, v0: f32, y0: f32 },
}

pub struct Ed {
    open: bool,
    t: usize,
    v0: f32,
    v1: f32,
    looping: bool,
    drag: Option<EdDrag>,
}
impl Default for Ed {
    fn default() -> Self {
        Ed { open: false, t: 0, v0: 0.0, v1: 1.0, looping: false, drag: None }
    }
}

/// One value of the work sound (the kept window, reversed if asked) at work position `f`.
fn work_at(s: &crate::samples::Sample, e: &SampleEdit, f: f32) -> f32 {
    let i = e.src_index(f.clamp(0.0, 1.0), s.data.len()) as usize;
    *s.data.get(i).unwrap_or(&0.0)
}

/// Min/max of the work sound in `n` columns between work positions v0..v1.
fn work_cols(s: &crate::samples::Sample, e: &SampleEdit, v0: f32, v1: f32, n: usize) -> Vec<(f32, f32)> {
    let len = s.data.len();
    let span = e.work_len(len) * (v1 - v0);
    let per = span / n as f32;
    let stride = ((per / 300.0) as usize).max(1);
    (0..n)
        .map(|i| {
            let a = v0 + (v1 - v0) * i as f32 / n as f32;
            let cnt = (per.ceil() as usize).max(1);
            let (mut mn, mut mx) = (0f32, 0f32);
            let mut k = 0;
            while k < cnt {
                let v = work_at(s, e, a + (k as f32 / e.work_len(len)));
                mn = mn.min(v);
                mx = mx.max(v);
                k += stride;
            }
            (mn, mx)
        })
        .collect()
}

/// `n` peaks (0..1) of the part that plays, for the small waveform.
fn work_peaks(s: &crate::samples::Sample, e: &SampleEdit, n: usize) -> Vec<f32> {
    let cols = work_cols(s, e, e.inp, e.out, n);
    let mx = cols.iter().fold(1e-6f32, |m, &(a, b)| m.max(-a).max(b));
    cols.iter().map(|&(a, b)| (-a).max(b) / mx).collect()
}

fn work_secs(s: &crate::samples::Sample, e: &SampleEdit) -> f32 {
    e.work_len(s.data.len()) / s.rate
}

fn ed_stop(c: &C) {
    c.shared.ed_stop.store(true, Ordering::Relaxed);
}
fn ed_audition(c: &C, v: &View, from: Option<f32>) {
    c.shared.ed_from.store(from.unwrap_or(-1.0), Ordering::Relaxed);
    c.shared.ed_loop.store(v.ed.looping, Ordering::Relaxed);
    c.shared.ed_play.store(v.ed.t as i32, Ordering::Relaxed);
}
fn ed_playing(c: &C, v: &View) -> Option<f32> {
    let p = c.shared.ed_pos.load(Ordering::Relaxed);
    (p >= 0.0 && c.shared.ed_track.load(Ordering::Relaxed) == v.ed.t as i32).then_some(p)
}

fn sample_editor(g: &mut Gx, c: &C, v: &mut View) {
    let t = v.ed.t;
    let col = COLORS[t];
    if pill(g, "ed-back", 24.0, 94.0, 70.0, 26.0, "‹ Back", false, PillOpt { tip: "Back to the disc (Esc)", ..Default::default() }).clicked() {
        ed_stop(c);
        v.ed.open = false;
        return;
    }
    g.circle(110.0, 107.0, 4.0, Some(col), None);
    let nw = g.text(VOICE_NAMES[t], 120.0, 107.0, Fnt::Bold, 15.0, T_, L, 0.0);
    let slot = c.shared.samples.get(t);
    let Some(smp) = slot else {
        g.text("No sample on this track yet.", W / 2.0, 330.0, Fnt::Sans, 15.0, T_, CT, 0.0);
        g.text("Load a WAV, AIFF or MP3 to trim it, fade it and set its start and end.", W / 2.0, 356.0, Fnt::Sans, 12.0, M_, CT, 0.0);
        let picking = c.shared.samples.picking[t].load(Ordering::Relaxed);
        if pill(g, "ed-load", W / 2.0 - 70.0, 380.0, 140.0, 30.0, "Load a sample", false, PillOpt { solid: true, dis: picking, tip: "Choose a sound from your drive", ..Default::default() }).clicked() {
            pick_sample(c, v, t);
        }
        g.rule(24.0, 524.0, 1136.0, LINE);
        return;
    };
    let mut e = v.proj.tracks[t].edit;
    let dur = work_secs(&smp, &e);
    let mut name = smp.name.clone();
    if name.chars().count() > 34 {
        name = format!("{}…", name.chars().take(33).collect::<String>());
    }
    g.text(&format!("{name} · {:.1} kHz · {dur:.2} s{}", smp.rate / 1000.0, if e.rev { " · reversed" } else { "" }), 134.0 + nw, 107.0, Fnt::Sans, 12.0, M_, L, 0.0);

    let pos = ed_playing(c, v);
    if pill(g, "ed-aud", 796.0, 94.0, 98.0, 26.0, if pos.is_some() { "■ Stop" } else { "▶ Audition" }, pos.is_some(), PillOpt { tip: "Play the part between start and end", ..Default::default() }).clicked() {
        if pos.is_some() {
            ed_stop(c);
        } else {
            ed_audition(c, v, None);
        }
    }
    if pill(g, "ed-loop", 900.0, 94.0, 56.0, 26.0, "Loop", v.ed.looping, PillOpt { tip: "Repeat the part between start and end while auditioning", ..Default::default() }).clicked() {
        v.ed.looping = !v.ed.looping;
        if pos.is_some() {
            ed_audition(c, v, None);
        }
    }
    g.fill_rr(964.0, 98.0, 1.0, 18.0, 0.0, LINE);
    let zoom = |v: &mut View, k: f32| {
        let mid = (v.ed.v0 + v.ed.v1) / 2.0;
        let w = ((v.ed.v1 - v.ed.v0) * k).clamp(0.002, 1.0);
        v.ed.v0 = (mid - w / 2.0).clamp(0.0, 1.0 - w);
        v.ed.v1 = v.ed.v0 + w;
    };
    if pill(g, "ed-zo", 972.0, 94.0, 58.0, 26.0, "Zoom −", false, PillOpt { dis: v.ed.v1 - v.ed.v0 >= 0.999, tip: "Zoom out (or scroll on the waveform)", ..Default::default() }).clicked() {
        zoom(v, 2.0);
    }
    if pill(g, "ed-zi", 1036.0, 94.0, 58.0, 26.0, "Zoom +", false, PillOpt { tip: "Zoom in (or scroll on the waveform)", ..Default::default() }).clicked() {
        zoom(v, 0.5);
    }
    if pill(g, "ed-fit", 1100.0, 94.0, 36.0, 26.0, "Fit", false, PillOpt { tip: "Show the whole sample", ..Default::default() }).clicked() {
        v.ed.v0 = 0.0;
        v.ed.v1 = 1.0;
    }

    let (wx, wy, ww, wh) = WR;
    let (vv0, vv1) = (v.ed.v0, v.ed.v1);
    let f2x = |f: f32| wx + 12.0 + (f - vv0) / (vv1 - vv0) * (ww - 24.0);
    let x2f = |x: f32| vv0 + (x - wx - 12.0) / (ww - 24.0) * (vv1 - vv0);

    // ruler
    let span = (vv1 - vv0) * dur;
    let step = [0.001, 0.002, 0.005, 0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0].into_iter().find(|s| span / s <= 11.0).unwrap_or(10.0);
    let mut tt = (vv0 * dur / step).ceil() * step;
    while tt <= vv1 * dur + 1e-6 {
        let label = if tt < 1.0 { format!("{:.0} ms", tt * 1000.0) } else { format!("{tt:.2} s") };
        g.text(&label, f2x(tt / dur), 141.0, Fnt::Mono, 9.5, M_, CT, 0.0);
        tt += step;
    }

    // waveform
    g.fill_rr(wx, wy, ww, wh, 0.0, Color32::from_rgba_unmultiplied(5, 7, 20, 128));
    g.rule(wx, wy, wx + ww, LINE);
    g.rule(wx, wy + wh, wx + ww, LINE);
    let mid = wy + wh / 2.0;
    let amp = wh / 2.0 - 22.0;
    g.rule(wx + 12.0, mid, wx + ww - 12.0, ga(46));
    let n = ((ww - 24.0) * g.s).round().max(64.0) as usize;
    let cols = work_cols(&smp, &e, vv0, vv1, n);
    let gl = e.gain();
    let wave_col = alpha(col, 0.9);
    for (i, &(mn, mx)) in cols.iter().enumerate() {
        let x = wx + 12.0 + i as f32 / n as f32 * (ww - 24.0);
        let (y1, y2) = (mid - (mx * gl).min(1.0) * amp, mid - (mn * gl).max(-1.0) * amp);
        g.p.rect_filled(Rect::from_min_max(g.pt(x, y1), g.pt(x, y2) + vec2(1.0, 1.0)), CornerRadius::ZERO, wave_col);
    }
    let (xin, xout) = (f2x(e.inp), f2x(e.out));
    let (xfi, xfo) = (f2x(e.inp + e.fi / dur), f2x(e.out - e.fo / dur));
    let shade = Color32::from_rgba_unmultiplied(5, 6, 20, 184);
    if xin > wx {
        g.fill_rr(wx, wy + 1.0, (xin - wx).min(ww), wh - 1.0, 0.0, shade);
    }
    if xout < wx + ww {
        let x0 = xout.max(wx);
        g.fill_rr(x0, wy + 1.0, wx + ww - x0, wh - 1.0, 0.0, shade);
    }
    let old = g.p.clip_rect();
    g.p.set_clip_rect(g.rc(wx, wy, ww, wh).intersect(old));
    let (top, bot) = (wy + 18.0, wy + wh - 14.0);
    let curve_in: Vec<(f32, f32)> = (0..=24).map(|i| {
        let f = i as f32 / 24.0;
        (xin + (xfi - xin) * f, bot - (bot - top) * e.fade_shape(f))
    }).collect();
    let curve_out: Vec<(f32, f32)> = (0..=24).map(|i| {
        let f = i as f32 / 24.0;
        (xfo + (xout - xfo) * f, bot - (bot - top) * e.fade_shape(1.0 - f))
    }).collect();
    g.poly(&curve_in, G_, 1.5, false);
    g.poly(&curve_out, G_, 1.5, false);
    g.fill_rr(xin - 0.75, wy, 1.5, wh, 0.0, T_);
    g.fill_rr(xout - 0.75, wy, 1.5, wh, 0.0, T_);
    g.circle(xfi, top, 6.0, Some(DARK), Some((G_, 1.5)));
    g.circle(xfo, top, 6.0, Some(DARK), Some((G_, 1.5)));
    if let Some(p) = pos {
        let px = f2x(p);
        let pts = [g.pt(px, wy), g.pt(px, wy + wh)];
        g.p.extend(Shape::dashed_line(&pts, Stroke::new(1.0_f32, CREAMY), 2.0 * g.s, 4.0 * g.s));
    }
    g.p.set_clip_rect(old);
    let tag = |g: &mut Gx, x: f32, label: &str, right: bool| {
        let w = label.len() as f32 * 7.0 + 16.0;
        let bx = if right { x - w } else { x };
        g.fill_rr(bx, wy + wh - 18.0, w, 18.0, 0.0, DARK);
        g.stroke_rr(bx, wy + wh - 18.0, w, 18.0, 0.0, T_, 1.0);
        g.cap(label, bx + w / 2.0, wy + wh - 8.5, T_, CT, 9.0);
    };
    if (wx..=wx + ww).contains(&xin) {
        tag(g, xin, "In", false);
    }
    if (wx..=wx + ww).contains(&xout) {
        tag(g, xout, "Out", true);
    }
    if xfi < wx + ww - 60.0 {
        g.cap("Fade in", xfi + 12.0, top, G_, L, 9.0);
    }
    if xfo > wx + 70.0 {
        g.cap("Fade out", xfo - 12.0, top, G_, R, 9.0);
    }

    // dragging on the waveform
    let (pressed, down, dbl) = g.ui.ctx().input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down() && !i.pointer.primary_released(), i.pointer.button_double_clicked(egui::PointerButton::Primary)));
    let ptr = g.pointer();
    let near = |px: f32, py: f32| -> Option<EdDrag> {
        if ((px - xfi).powi(2) + (py - top).powi(2)).sqrt() < 10.0 {
            Some(EdDrag::Fi)
        } else if ((px - xfo).powi(2) + (py - top).powi(2)).sqrt() < 10.0 {
            Some(EdDrag::Fo)
        } else if (px - xin).abs() < 7.0 {
            Some(EdDrag::In)
        } else if (px - xout).abs() < 7.0 {
            Some(EdDrag::Out)
        } else {
            None
        }
    };
    let wresp = g.hit("ed-wave", wx, wy, ww, wh);
    if let Some((px, py)) = ptr.filter(|_| wresp.hovered()) {
        let tip = match near(px, py) {
            Some(EdDrag::Fi) => "Drag: fade-in length",
            Some(EdDrag::Fo) => "Drag: fade-out length",
            Some(EdDrag::In) => "Drag: where the sample starts",
            Some(EdDrag::Out) => "Drag: where the sample ends",
            _ => "Click to audition from here · scroll to zoom",
        };
        wresp.clone().on_hover_text(tip);
        let scroll = g.ui.ctx().input(|i| i.smooth_scroll_delta.y + i.smooth_scroll_delta.x);
        if scroll.abs() > 0.5 {
            let f = x2f(px).clamp(0.0, 1.0);
            let k = if scroll < 0.0 { 1.15 } else { 1.0 / 1.15 };
            let w = ((vv1 - vv0) * k).clamp(0.002, 1.0);
            let rel = (f - vv0) / (vv1 - vv0);
            v.ed.v0 = (f - rel * w).clamp(0.0, 1.0 - w);
            v.ed.v1 = v.ed.v0 + w;
        }
        if pressed {
            v.ed.drag = Some(near(px, py).unwrap_or(EdDrag::Wave { x0: px }));
        }
    }
    // the overview, with the zoom window
    let (ox, oy, ow, oh) = OVR;
    let oresp = g.hit("ed-ov", ox, oy, ow, oh).on_hover_text("The whole sample: drag the gold window to move around");
    g.stroke_rr(ox, oy, ow, oh, 13.0, HAIR, 1.0);
    {
        let pk = work_cols(&smp, &SampleEdit { inp: 0.0, out: 1.0, ..e }, 0.0, 1.0, 96);
        let mx = pk.iter().fold(1e-6f32, |m, &(a, b)| m.max(-a).max(b));
        let m = pk.len();
        let mut top_pts = vec![];
        let mut bot_pts = vec![];
        for (i, &(a, b)) in pk.iter().enumerate() {
            let xo = ox + 10.0 + i as f32 / (m - 1) as f32 * (ow - 20.0);
            let p = (-a).max(b) / mx;
            top_pts.push(g.pt(xo, oy + 13.0 - p * 10.0));
            bot_pts.push(g.pt(xo, oy + 13.0 + p * 10.0));
        }
        bot_pts.reverse();
        top_pts.extend(bot_pts);
        g.p.add(Shape::Path(egui::epaint::PathShape { points: top_pts, closed: true, fill: Color32::from_rgba_unmultiplied(169, 164, 143, 115), stroke: egui::epaint::PathStroke::NONE }));
    }
    let (wx0, wx1) = (ox + vv0 * ow, ox + vv1 * ow);
    g.stroke_rr(wx0, oy, (wx1 - wx0).max(14.0), oh, 13.0, G_, 1.2);
    if pressed && oresp.hovered() {
        if let Some((px, _)) = ptr {
            if px < wx0 || px > wx1 {
                let w = vv1 - vv0;
                v.ed.v0 = ((px - ox) / ow - w / 2.0).clamp(0.0, 1.0 - w);
                v.ed.v1 = v.ed.v0 + w;
            }
            v.ed.drag = Some(EdDrag::Ov { v0: v.ed.v0, x0: px });
        }
    }
    if vv1 - vv0 >= 0.999 {
        g.cap("Whole sample · scroll on the waveform to zoom", ox + ow - 14.0, oy + 13.5, M_, R, 9.0);
    }

    // readouts: drag a value up/down, double-click to reset
    let tune_p = &c.params.tracks[t].tune;
    let tune = tune_p.value();
    let cells: [(&str, String, Color32, Option<(f32, f32, f32, f32, f32)>); 7] = [
        // (value, per pixel, min, max, default)
        ("Start", format!("{:.3} s", e.inp * dur), T_, Some((e.inp, 0.0015, 0.0, e.out - 0.002, 0.0))),
        ("End", format!("{:.3} s", e.out * dur), T_, Some((e.out, 0.0015, e.inp + 0.002, 1.0, 1.0))),
        ("Length", format!("{:.3} s", (e.out - e.inp) * dur), M_, None),
        ("Fade in", format!("{:.0} ms", e.fi * 1000.0), G_, Some((e.fi, 0.001, 0.0, ((e.out - e.inp) * dur - e.fo).max(0.0), 0.002))),
        ("Fade out", format!("{:.0} ms", e.fo * 1000.0), G_, Some((e.fo, 0.002, 0.0, ((e.out - e.inp) * dur - e.fi).max(0.0), 0.02))),
        ("Gain", format!("{}{:.1} dB", if e.gain_db > 0.0 { "+" } else { "" }, e.gain_db), T_, Some((e.gain_db, 0.1, -24.0, 24.0, 0.0))),
        ("Pitch", format!("{}{:.0} st", if tune > 0.0 { "+" } else { "" }, tune), T_, Some((tune, 0.08, -12.0, 12.0, 0.0))),
    ];
    g.rule(24.0, 570.0, 1136.0, HAIR);
    g.rule(24.0, 628.0, 1136.0, HAIR);
    let cw = 1112.0 / 7.0;
    let set_cell = |i: usize, val: f32, e: &mut SampleEdit| match i {
        0 => e.inp = val,
        1 => e.out = val,
        3 => e.fi = val,
        4 => e.fo = val,
        5 => e.gain_db = (val * 10.0).round() / 10.0,
        6 => {
            c.setter.begin_set_parameter(tune_p);
            c.setter.set_parameter(tune_p, val.round());
            c.setter.end_set_parameter(tune_p);
        }
        _ => {}
    };
    for (i, (k, val, colr, drag)) in cells.iter().enumerate() {
        let (rx, ry, rw, rh) = (24.0 + i as f32 * cw + 4.0, 576.0, cw - 8.0, 48.0);
        if i > 0 {
            g.fill_rr(rx - 8.0, 578.0, 1.0, 42.0, 0.0, HAIR);
        }
        if let Some((cur, _, lo, hi, def)) = *drag {
            let resp = g.hit(("ed-cell", i), rx, ry, rw, rh).on_hover_text(format!("{k}: drag up/down to change, double-click to reset"));
            if resp.hovered() {
                g.fill_rr(rx - 4.0, ry, rw, rh, 8.0, ga(15));
                if dbl {
                    set_cell(i, def.clamp(lo, hi.max(lo)), &mut e);
                    v.ed.drag = None;
                } else if pressed {
                    if let Some((_, py)) = ptr {
                        v.ed.drag = Some(EdDrag::Cell { i, v0: cur, y0: py });
                    }
                }
            }
        }
        g.cap(k, rx + 8.0, 588.0, M_, L, 10.0);
        g.text(val, rx + 8.0, 610.0, Fnt::Mono, 17.0, *colr, L, 0.0);
    }

    // carry on a drag
    if let (Some(d), Some((px, py))) = (v.ed.drag, ptr) {
        let f = x2f(px).clamp(0.0, 1.0);
        let len_s = (e.out - e.inp) * dur;
        match d {
            EdDrag::In => e.inp = f.min(e.out - 0.002),
            EdDrag::Out => e.out = f.max(e.inp + 0.002),
            EdDrag::Fi => e.fi = ((f - e.inp) * dur).clamp(0.0, (len_s - e.fo).max(0.0)),
            EdDrag::Fo => e.fo = ((e.out - f) * dur).clamp(0.0, (len_s - e.fi).max(0.0)),
            EdDrag::Wave { x0 } => {
                if !down && (px - x0).abs() < 4.0 {
                    ed_audition(c, v, Some(f));
                }
            }
            EdDrag::Ov { v0, x0 } => {
                let w = v.ed.v1 - v.ed.v0;
                v.ed.v0 = (v0 + (px - x0) / ow).clamp(0.0, 1.0 - w);
                v.ed.v1 = v.ed.v0 + w;
            }
            EdDrag::Cell { i, v0, y0 } => {
                if let Some((_, per, lo, hi, _)) = cells[i].3 {
                    set_cell(i, (v0 + (y0 - py) * per).clamp(lo, hi.max(lo)), &mut e);
                }
            }
        }
        if !down {
            v.ed.drag = None;
        }
    }

    // bottom row
    g.cap("Fade shape", 24.0, 665.0, M_, L, 10.0);
    for (i, (l, tip)) in [("Linear", "Straight fades"), ("Smooth", "Soft, natural fades"), ("Sharp", "Quick fades that bite")].iter().enumerate() {
        if pill(g, ("ed-sh", i), 122.0 + i as f32 * 66.0, 652.0, 60.0, 26.0, l, e.shape == i as u8, PillOpt { tip, ..Default::default() }).clicked() {
            e.shape = i as u8;
        }
    }
    g.fill_rr(328.0, 656.0, 1.0, 18.0, 0.0, LINE);
    if pill(g, "ed-norm", 338.0, 652.0, 86.0, 26.0, "Normalize", false, PillOpt { tip: "Set the gain so the loudest point between start and end reaches full level", ..Default::default() }).clicked() {
        let n = smp.data.len();
        let (i0, i1) = (e.src_index(e.inp, n), e.src_index(e.out, n));
        let (lo, hi) = (i0.min(i1) as usize, (i0.max(i1) as usize).min(n));
        let pk = smp.data[lo.min(hi)..hi].iter().fold(1e-6f32, |m, x| m.max(x.abs()));
        e.gain_db = ((-20.0 * pk.log10() - 0.3).clamp(-24.0, 24.0) * 10.0).round() / 10.0;
        v.flash = Some((format!("Gain set to {}{:.1} dB", if e.gain_db > 0.0 { "+" } else { "" }, e.gain_db), Instant::now()));
    }
    if pill(g, "ed-rev", 430.0, 652.0, 74.0, 26.0, "Reverse", e.rev, PillOpt { tip: "Play the sample backwards", ..Default::default() }).clicked() {
        ed_stop(c);
        let a = e.inp;
        e.inp = 1.0 - e.out;
        e.out = 1.0 - a;
        e.rev = !e.rev;
    }
    if pill(g, "ed-reset", 510.0, 652.0, 62.0, 26.0, "Reset", false, PillOpt { tip: "Back to the original file: undo trims, fades, gain and reverse", ..Default::default() }).clicked() {
        ed_stop(c);
        e = SampleEdit::default();
        v.ed.v0 = 0.0;
        v.ed.v1 = 1.0;
        v.flash = Some(("Back to the original file".into(), Instant::now()));
    }
    g.text("Nothing is cut from the file: Trim keeps the part between start and end, Reset brings it all back.", 24.0, 700.0, Fnt::Sans, 11.0, M_, L, 0.0);
    if pill(g, "ed-trim", 832.0, 652.0, 128.0, 28.0, "Trim to in / out", false, PillOpt { solid: true, tip: "Keep only the part between start and end", ..Default::default() }).clicked() {
        ed_stop(c);
        let span = e.b - e.a;
        let (na, nb) = if e.rev { (e.b - e.out * span, e.b - e.inp * span) } else { (e.a + e.inp * span, e.a + e.out * span) };
        e.a = na;
        e.b = nb;
        e.inp = 0.0;
        e.out = 1.0;
        v.ed.v0 = 0.0;
        v.ed.v1 = 1.0;
        v.flash = Some((format!("Trimmed to {:.3} s", work_secs(&smp, &e)), Instant::now()));
    }
    if pill(g, "ed-done", 966.0, 652.0, 170.0, 28.0, "Done · back to the disc", false, PillOpt { tip: "Your edits are kept and play in the pattern", ..Default::default() }).clicked() {
        ed_stop(c);
        v.ed.open = false;
    }
    e.tidy(work_secs(&smp, &e));
    v.proj.tracks[t].edit = e;
}
