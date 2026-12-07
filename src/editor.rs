//! Plugin window, following the "alien codex" mockup: parchment, ink outlines,
//! an indigo instrument plate, the alien in an arch, a clickable orrery of the
//! eight patterns, clickable pads, plainly labelled controls and a sound panel
//! for loading samples from disk.

use crate::euclid::is_hit;
use crate::voices::VOICE_NAMES;
use crate::{CustomPattern, EuclidParams, Rate, Shared, TrackParams, NUM_TRACKS};
use nih_plug::prelude::*;
use nih_plug_egui::egui::{
    self, pos2, vec2, Align2, Color32, ColorImage, CornerRadius, FontData, FontDefinitions, FontFamily,
    FontId, Id, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, TextureHandle,
    TextureOptions, Ui,
};
use nih_plug_egui::{create_egui_editor, EguiState};
use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::atomic::Ordering;
use std::sync::Arc;

/// Sized to fit a 13-inch laptop screen alongside Live's own window chrome.
pub const WIDTH: u32 = 1160;
pub const HEIGHT: u32 = 700;

const INK: Color32 = Color32::from_rgb(0x1c, 0x17, 0x12);
const PARCH: Color32 = Color32::from_rgb(0xe8, 0xda, 0xb6);
const CARD: Color32 = Color32::from_rgb(0xe6, 0xd6, 0xb2);
const CARD_SEL: Color32 = Color32::from_rgb(0xf3, 0xe6, 0xc4);
const CREAM: Color32 = Color32::from_rgb(0xef, 0xe3, 0xc6);
const PAD_OFF: Color32 = Color32::from_rgb(0xd8, 0xc6, 0x9e);
const OXBLOOD: Color32 = Color32::from_rgb(0x8e, 0x2a, 0x1f);
const OCHRE: Color32 = Color32::from_rgb(0xe0, 0xa5, 0x2e);
const AMBER: Color32 = Color32::from_rgb(0xff, 0xb0, 0x00);
const INDIGO: Color32 = Color32::from_rgb(0x1e, 0x25, 0x50);
const BRASS: Color32 = Color32::from_rgb(0xe0, 0xb8, 0x64);
const BROWN: Color32 = Color32::from_rgb(0x5a, 0x4a, 0x32);
const GREEN: Color32 = Color32::from_rgb(0x5e, 0x9e, 0x3f);
const OLIVE: Color32 = Color32::from_rgb(0x46, 0x55, 0x3a);
const LCD: Color32 = Color32::from_rgb(0x14, 0x0f, 0x08);

pub const COLORS: [Color32; NUM_TRACKS] = [
    Color32::from_rgb(0xe0, 0xa5, 0x2e),
    Color32::from_rgb(0xd4, 0x51, 0x2f),
    Color32::from_rgb(0xb8, 0x33, 0x6a),
    Color32::from_rgb(0x5e, 0x9e, 0x3f),
    Color32::from_rgb(0x2f, 0x9c, 0x96),
    Color32::from_rgb(0x4a, 0x63, 0xc4),
    Color32::from_rgb(0x8a, 0x55, 0xb8),
    Color32::from_rgb(0xe0, 0x7a, 0x2b),
];

const RATES: [Rate; 5] = [Rate::Sixteenth, Rate::Eighth, Rate::ThirtySecond, Rate::EighthTriplet, Rate::SixteenthTriplet];

pub fn default_state() -> Arc<EguiState> {
    EguiState::from_size(WIDTH, HEIGHT)
}

#[derive(Default)]
struct View {
    sel: usize,
    alien: Option<TextureHandle>,
}

fn arcturia(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("arcturia".into()))
}
fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}
fn sans(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn create(params: Arc<EuclidParams>, shared: Arc<Shared>) -> Option<Box<dyn Editor>> {
    create_egui_editor(
        params.editor_state.clone(),
        View::default(),
        |ctx, view| {
            let mut fonts = FontDefinitions::default();
            fonts.font_data.insert(
                "arcturia".into(),
                Arc::new(FontData::from_static(include_bytes!("../assets/ArcturiaHyperspace.ttf"))),
            );
            fonts.families.insert(FontFamily::Name("arcturia".into()), vec!["arcturia".into()]);
            ctx.set_fonts(fonts);
            if let Ok(img) = image::load_from_memory(include_bytes!("../assets/alien.png")) {
                let img = img.to_rgba8();
                let size = [img.width() as usize, img.height() as usize];
                let ci = ColorImage::from_rgba_unmultiplied(size, img.as_raw());
                view.alien = Some(ctx.load_texture("alien", ci, TextureOptions::LINEAR));
            }
        },
        move |ctx, setter, view| {
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(PARCH))
                .show(ctx, |ui| draw(ui, &params, &shared, setter, view));
            if shared.playing.load(Ordering::Relaxed) {
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(150));
            }
        },
    )
}

// ---------- small drawing helpers ----------

/// A hand-cut card: hard shadow, fill, ink outline.
fn card(p: &Painter, r: Rect, fill: Color32, radius: CornerRadius, shadow: Color32) {
    p.rect_filled(r.translate(vec2(3.0, 3.0)), radius, shadow);
    p.rect_filled(r, radius, fill);
    p.rect_stroke(r, radius, Stroke::new(2.0_f32, INK), StrokeKind::Inside);
}

/// Indigo instrument plate with brass rivets.
fn plate(p: &Painter, r: Rect) {
    let rad = CornerRadius { nw: 6, ne: 14, sw: 14, se: 6 };
    p.rect_filled(r.translate(vec2(3.0, 3.0)), rad, INK);
    p.rect_filled(r, rad, INDIGO);
    p.rect_filled(Rect::from_min_max(r.min + vec2(2.0, 2.0), pos2(r.max.x - 2.0, r.center().y)), CornerRadius { nw: 5, ne: 12, sw: 0, se: 0 }, Color32::from_rgba_unmultiplied(0x2c, 0x36, 0x78, 120));
    p.rect_stroke(r, rad, Stroke::new(2.0_f32, INK), StrokeKind::Inside);
    for c in [r.left_top() + vec2(8.0, 8.0), r.right_top() + vec2(-8.0, 8.0), r.left_bottom() + vec2(8.0, -8.0), r.right_bottom() + vec2(-8.0, -8.0)] {
        p.circle_filled(c, 3.5, BRASS);
        p.circle_filled(c, 1.6, Color32::from_rgb(0x3a, 0x2a, 0x10));
    }
}

fn button(ui: &mut Ui, id: impl std::hash::Hash, r: Rect, label: &str, fill: Color32, text: Color32, font: FontId) -> Response {
    let resp = ui.interact(r, Id::new(id), Sense::click());
    let p = ui.painter();
    let rad = CornerRadius { nw: 4, ne: 9, sw: 9, se: 4 };
    let fill = if resp.hovered() { fill.gamma_multiply(0.9) } else { fill };
    p.rect_filled(r, rad, fill);
    p.rect_stroke(r, rad, Stroke::new(2.0_f32, INK), StrokeKind::Inside);
    p.text(r.center(), Align2::CENTER_CENTER, label, font, text);
    resp
}

/// Sacred symbol for each track, drawn in `col` on a disc of colour `bg`.
fn glyph(p: &Painter, c: Pos2, s: f32, idx: usize, col: Color32, bg: Color32) {
    let st = Stroke::new(1.6_f32, col);
    match idx {
        0 => {
            // sun
            p.circle_stroke(c, s * 0.26, st);
            for i in 0..8 {
                let a = i as f32 / 8.0 * TAU;
                let d = vec2(a.cos(), a.sin());
                p.line_segment([c + d * s * 0.4, c + d * s * 0.58], st);
            }
        }
        1 => {
            // eye
            let pts: Vec<Pos2> = (0..24).map(|i| {
                let a = i as f32 / 24.0 * TAU;
                c + vec2(a.cos() * s * 0.55, a.sin() * s * 0.28)
            }).collect();
            p.add(Shape::closed_line(pts, st));
            p.circle_filled(c, s * 0.15, col);
        }
        2 => {
            // open hand / pillars
            for (i, h) in [0.45f32, 0.75, 0.65, 0.4].iter().enumerate() {
                let x = c.x - s * 0.33 + i as f32 * s * 0.22;
                p.line_segment([pos2(x, c.y + s * 0.42), pos2(x, c.y + s * 0.42 - h * s)], st);
            }
            p.line_segment([pos2(c.x - s * 0.45, c.y + s * 0.42), pos2(c.x + s * 0.45, c.y + s * 0.42)], st);
        }
        3 => {
            // spiral
            let pts: Vec<Pos2> = (0..56).map(|i| {
                let a = i as f32 * 0.22;
                c + vec2(a.cos(), a.sin()) * (s * 0.03 + a * s * 0.043)
            }).collect();
            p.add(Shape::line(pts, st));
        }
        4 => {
            // star
            let pts: Vec<Pos2> = (0..10).map(|i| {
                let a = i as f32 / 10.0 * TAU - FRAC_PI_2;
                let r = if i % 2 == 0 { s * 0.55 } else { s * 0.22 };
                c + vec2(a.cos(), a.sin()) * r
            }).collect();
            p.add(Shape::closed_line(pts, st));
        }
        5 => {
            // crescent moon
            p.circle_filled(c, s * 0.48, col);
            p.circle_filled(c + vec2(s * 0.22, -s * 0.12), s * 0.4, bg);
        }
        6 => {
            // eye in a pyramid
            let tri = vec![c + vec2(0.0, -s * 0.5), c + vec2(s * 0.52, s * 0.42), c + vec2(-s * 0.52, s * 0.42)];
            p.add(Shape::closed_line(tri, st));
            p.circle_filled(c + vec2(0.0, s * 0.12), s * 0.11, col);
        }
        _ => {
            // wave
            let pts: Vec<Pos2> = (0..30).map(|i| {
                let x = i as f32 / 29.0;
                pos2(c.x - s * 0.55 + x * s * 1.1, c.y + (x * TAU * 1.3).sin() * s * 0.25)
            }).collect();
            p.add(Shape::line(pts, st));
        }
    }
}

// ---------- params ----------

fn set_int(setter: &ParamSetter, p: &IntParam, v: i32) {
    setter.begin_set_parameter(p);
    setter.set_parameter(p, v);
    setter.end_set_parameter(p);
}
fn set_bool(setter: &ParamSetter, p: &BoolParam, v: bool) {
    setter.begin_set_parameter(p);
    setter.set_parameter(p, v);
    setter.end_set_parameter(p);
}

/// Current pattern of track `t`, hand edits included, and whether it is edited.
fn pattern(params: &EuclidParams, t: usize) -> (Vec<bool>, bool) {
    let p = &params.tracks[t];
    let (pu, st, ro) = (p.pulses.value(), p.steps.value().max(1), p.rotate.value());
    if let Some(c) = params.extras.read().custom_for(t, pu, st, ro) {
        return (c.hits.clone(), true);
    }
    ((0..st as i64).map(|i| is_hit(pu, st, ro, i)).collect(), false)
}

/// Add or delete one hit by hand.
fn toggle_step(params: &EuclidParams, setter: &ParamSetter, t: usize, k: usize) {
    let (mut hits, _) = pattern(params, t);
    if k >= hits.len() {
        return;
    }
    hits[k] = !hits[k];
    let p = &params.tracks[t];
    let count = hits.iter().filter(|h| **h).count() as i32;
    let (st, ro) = (p.steps.value().max(1), p.rotate.value());
    params.extras.write().tracks[t].custom = Some(CustomPattern { pulses: count, steps: st, rotate: ro, hits });
    if p.pulses.value() != count {
        set_int(setter, &p.pulses, count);
    }
}

/// Change hits/steps/rotate: the track goes back to a Euclidean pattern.
fn set_shape(params: &EuclidParams, setter: &ParamSetter, t: usize, pulses: i32, steps: i32, rotate: i32) {
    let p = &params.tracks[t];
    let steps = steps.clamp(1, 32);
    let pulses = pulses.clamp(0, steps);
    let rotate = rotate.rem_euclid(steps);
    params.extras.write().tracks[t].custom = None;
    if p.steps.value() != steps {
        set_int(setter, &p.steps, steps);
    }
    if p.pulses.value() != pulses {
        set_int(setter, &p.pulses, pulses);
    }
    if p.rotate.value() != rotate {
        set_int(setter, &p.rotate, rotate);
    }
}

// ---------- slider ----------

struct Gesture {
    new: Option<f32>,
    began: bool,
    ended: bool,
    reset: bool,
}

/// A labelled slider: name and value above, hint below.
fn slider(ui: &mut Ui, id: impl std::hash::Hash, r: Rect, label: &str, value_text: &str, hint: &str, frac: f32, on_dark: bool) -> Gesture {
    let p = ui.painter().clone();
    let (txt, sub, val) = if on_dark { (CREAM, Color32::from_rgb(0xc8, 0xbf, 0xa0), OCHRE) } else { (INK, BROWN, OXBLOOD) };
    p.text(r.left_top(), Align2::LEFT_TOP, label, mono(11.0), txt);
    p.text(r.right_top(), Align2::RIGHT_TOP, value_text, mono(11.0), val);
    let track = Rect::from_min_size(pos2(r.left(), r.top() + 16.0), vec2(r.width(), 14.0));
    let resp = ui.interact(track.expand2(vec2(5.0, 3.0)), Id::new(id), Sense::click_and_drag());
    let line = Rect::from_center_size(track.center(), vec2(track.width() - 12.0, 4.0));
    p.rect_filled(line, CornerRadius::same(2), if on_dark { Color32::from_rgb(0x0f, 0x13, 0x2e) } else { PAD_OFF });
    let x = line.left() + line.width() * frac.clamp(0.0, 1.0);
    p.rect_filled(Rect::from_min_max(line.min, pos2(x, line.max.y)), CornerRadius::same(2), val);
    p.circle_filled(pos2(x, line.center().y), 6.5, val);
    p.circle_stroke(pos2(x, line.center().y), 6.5, Stroke::new(2.0_f32, INK));
    if !hint.is_empty() {
        p.text(pos2(r.left(), r.top() + 32.0), Align2::LEFT_TOP, hint, sans(11.0), sub);
    }
    let mut new = None;
    if resp.clicked() || resp.dragged() {
        if let Some(pos) = resp.interact_pointer_pos() {
            new = Some(((pos.x - line.left()) / line.width()).clamp(0.0, 1.0));
        }
    }
    Gesture { new, began: resp.drag_started() || resp.clicked(), ended: resp.drag_stopped() || resp.clicked(), reset: resp.double_clicked() }
}

/// Slider bound to a parameter through its normalized value. Double-click resets.
#[allow(clippy::too_many_arguments)]
fn param_slider<P: Param>(ui: &mut Ui, setter: &ParamSetter, param: &P, id: impl std::hash::Hash, r: Rect, label: &str, value_text: &str, hint: &str, on_dark: bool) {
    let g = slider(ui, id, r, label, value_text, hint, param.unmodulated_normalized_value(), on_dark);
    if g.began {
        setter.begin_set_parameter(param);
    }
    if let Some(f) = g.new {
        setter.set_parameter_normalized(param, f);
    }
    if g.ended {
        setter.end_set_parameter(param);
    }
    if g.reset {
        setter.begin_set_parameter(param);
        setter.set_parameter(param, param.default_plain_value());
        setter.end_set_parameter(param);
    }
}

// ---------- the window ----------

fn draw(ui: &mut Ui, params: &EuclidParams, shared: &Arc<Shared>, setter: &ParamSetter, view: &mut View) {
    let full = ui.max_rect();
    let o = full.min;
    let at = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(o + vec2(x, y), vec2(w, h));
    let p = ui.painter().clone();

    // parchment speckles
    let mut seed = 7u32;
    for _ in 0..260 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let x = (seed >> 8) as f32 / 16_777_216.0 * full.width();
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let y = (seed >> 8) as f32 / 16_777_216.0 * full.height();
        p.circle_filled(o + vec2(x, y), 1.2 + (seed & 3) as f32 * 0.4, Color32::from_rgba_unmultiplied(0x7a, 0x5a, 0x3a, 40));
    }

    let step = shared.playhead.load(Ordering::Relaxed);
    let playing = shared.playing.load(Ordering::Relaxed);
    let rate = params.rate.value();
    let spb: i64 = match rate {
        Rate::Eighth => 2,
        Rate::EighthTriplet => 3,
        Rate::Sixteenth => 4,
        Rate::SixteenthTriplet => 6,
        Rate::ThirtySecond => 8,
    };
    let sel = view.sel.min(NUM_TRACKS - 1);
    let any_solo = params.tracks.iter().any(|t| t.solo.value());

    // ===== top plate =====
    let bar = at(14.0, 12.0, 830.0, 52.0);
    plate(&p, bar);
    let lcd = |r: Rect, label: &str, value: &str| {
        p.rect_filled(r, CornerRadius::same(4), LCD);
        p.rect_stroke(r, CornerRadius::same(4), Stroke::new(2.0_f32, Color32::from_rgb(0x3a, 0x2a, 0x10)), StrokeKind::Inside);
        p.text(r.left_top() + vec2(8.0, 5.0), Align2::LEFT_TOP, label, mono(8.5), Color32::from_rgb(0xc8, 0xa0, 0x50));
        p.text(r.left_bottom() + vec2(8.0, -4.0), Align2::LEFT_BOTTOM, value, mono(17.0), AMBER);
    };
    let pos_text = if step >= 0 {
        let per_bar = spb * 4;
        format!("{:03}.{}.{}", step / per_bar + 1, (step % per_bar) / spb + 1, step % spb + 1)
    } else {
        "---.-.-".into()
    };
    lcd(at(30.0, 18.0, 104.0, 40.0), "POSITION", &pos_text);
    lcd(at(144.0, 18.0, 136.0, 40.0), "TEMPO · SET IN LIVE", &format!("{:.2} BPM", shared.tempo.load(Ordering::Relaxed)));

    p.text(o + vec2(298.0, 19.0), Align2::LEFT_TOP, "STEP LENGTH", mono(10.0), CREAM);
    let rate_name = match rate {
        Rate::Sixteenth => "1/16 note",
        Rate::Eighth => "1/8 note",
        Rate::ThirtySecond => "1/32 note",
        Rate::EighthTriplet => "1/8 triplet",
        Rate::SixteenthTriplet => "1/16 triplet",
    };
    let resp = button(ui, "rate", at(298.0, 34.0, 112.0, 22.0), &format!("{rate_name} ▸"), CREAM, INK, mono(11.0))
        .on_hover_text("Click for the next length, right-click for the previous");
    if resp.clicked() || resp.secondary_clicked() {
        let i = RATES.iter().position(|r| *r == rate).unwrap_or(0);
        let n = if resp.clicked() { (i + 1) % RATES.len() } else { (i + RATES.len() - 1) % RATES.len() };
        setter.begin_set_parameter(&params.rate);
        setter.set_parameter(&params.rate, RATES[n]);
        setter.end_set_parameter(&params.rate);
    }
    param_slider(ui, setter, &params.swing, "swing", at(428.0, 19.0, 180.0, 34.0), "SWING (SHUFFLE)",
        &format!("{:.0}%", params.swing.value() * 100.0), "", true);
    let badge = at(632.0, 25.0, 196.0, 26.0);
    p.rect_filled(badge, CornerRadius::same(13), CREAM);
    p.rect_stroke(badge, CornerRadius::same(13), Stroke::new(2.0_f32, INK), StrokeKind::Inside);
    let dot = badge.left_center() + vec2(15.0, 0.0);
    p.circle_filled(dot, 5.0, if playing { GREEN } else { Color32::from_rgb(0x8a, 0x7a, 0x5a) });
    p.circle_stroke(dot, 5.0, Stroke::new(1.5_f32, INK));
    p.text(dot + vec2(13.0, 0.0), Align2::LEFT_CENTER, if playing { "LOCKED TO LIVE" } else { "WAITING FOR LIVE" }, mono(11.0), INK);

    plate(&p, at(858.0, 12.0, 288.0, 52.0));
    param_slider(ui, setter, &params.master, "master", at(878.0, 19.0, 248.0, 34.0), "MASTER VOLUME",
        &format!("{:.1} dB", util::gain_to_db(params.master.value())), "", true);

    // ===== left: title, alien, sound =====
    let title = at(14.0, 76.0, 250.0, 56.0);
    p.rect_filled(title.translate(vec2(4.0, 4.0)), CornerRadius::same(8), OXBLOOD);
    p.rect_filled(title, CornerRadius::same(8), INK);
    p.text(title.center() - vec2(0.0, 7.0), Align2::CENTER_CENTER, "EUCLID EIGHT", arcturia(23.0), OCHRE);
    p.text(title.center() + vec2(0.0, 16.0), Align2::CENTER_CENTER, "ORACLE OF THE EIGHTFOLD PULSE", mono(8.5), CREAM);

    let arch = at(14.0, 144.0, 250.0, 230.0);
    let arch_rad = CornerRadius { nw: 120, ne: 120, sw: 8, se: 8 };
    let top_rad = CornerRadius { nw: 120, ne: 120, sw: 0, se: 0 };
    p.rect_filled(arch.translate(vec2(4.0, 4.0)), arch_rad, INK);
    let img_r = Rect::from_min_max(arch.min, pos2(arch.max.x, arch.max.y - 40.0));
    p.rect_filled(img_r, top_rad, OLIVE);
    if let Some(tex) = &view.alien {
        // fill the arch, keeping the face in view
        let [tw, th] = tex.size();
        let (tw, th) = (tw as f32, th as f32);
        let ar = img_r.width() / img_r.height();
        let (uw, uh) = if tw / th > ar { (ar * th / tw, 1.0) } else { (1.0, tw / ar / th) };
        let u0 = (1.0 - uw) / 2.0;
        let v0 = ((1.0 - uh) * 0.15).max(0.0);
        let uv = Rect::from_min_max(pos2(u0, v0), pos2(u0 + uw, v0 + uh));
        ui.put(img_r, egui::Image::new(tex).uv(uv).corner_radius(top_rad).fit_to_exact_size(img_r.size()));
    }
    let zig = Rect::from_min_max(pos2(arch.left() + 1.0, arch.bottom() - 40.0), pos2(arch.right() - 1.0, arch.bottom() - 28.0));
    p.rect_filled(zig, CornerRadius::ZERO, OCHRE);
    let mut x = zig.left();
    while x + 12.0 <= zig.right() + 0.5 {
        p.add(Shape::convex_polygon(vec![pos2(x, zig.bottom()), pos2(x + 6.0, zig.top()), pos2(x + 12.0, zig.bottom())], INK, Stroke::NONE));
        x += 12.0;
    }
    let banner = Rect::from_min_max(pos2(arch.left(), arch.bottom() - 28.0), arch.max);
    p.rect_filled(banner, CornerRadius { nw: 0, ne: 0, sw: 8, se: 8 }, OXBLOOD);
    p.text(banner.center(), Align2::CENTER_CENTER, "GROOVE MACHINE · ARCTURUS", mono(10.0), CREAM);
    p.rect_stroke(arch, arch_rad, Stroke::new(2.5_f32, INK), StrokeKind::Inside);

    sound_panel(ui, &p, params, shared, sel, at(14.0, 386.0, 250.0, 300.0));

    // ===== middle: orrery + selected track's controls =====
    orrery(ui, &p, params, setter, view, step, any_solo, at(278.0, 76.0, 420.0, 420.0));
    let sel = view.sel;
    let pp = at(278.0, 508.0, 420.0, 178.0);
    card(&p, pp, CARD, CornerRadius { nw: 14, ne: 5, sw: 5, se: 14 }, INK);
    let tp = &params.tracks[sel];
    let (pu, st, ro) = (tp.pulses.value(), tp.steps.value().max(1), tp.rotate.value());
    let cw = (pp.width() - 28.0 - 18.0) / 2.0;
    let cell = |col: usize, row: usize| Rect::from_min_size(pp.min + vec2(14.0 + col as f32 * (cw + 18.0), 10.0 + row as f32 * 55.0), vec2(cw, 48.0));
    let mut int_slider = |key: &str, r: Rect, label: &str, text: String, hint: &str, v: i32, lo: i32, hi: i32| -> Option<i32> {
        let frac = if hi > lo { (v - lo) as f32 / (hi - lo) as f32 } else { 0.0 };
        let g = slider(ui, (key, sel), r, label, &text, hint, frac, false);
        g.new.map(|f| lo + (f * (hi - lo) as f32).round() as i32).filter(|n| *n != v)
    };
    if let Some(n) = int_slider("hits", cell(0, 0), "HITS", format!("{pu} of {st}"), "How many drum hits per cycle", pu, 0, st) {
        set_shape(params, setter, sel, n, st, ro);
    }
    if let Some(n) = int_slider("steps", cell(1, 0), "STEPS", format!("{st}"), "Cycle length; uneven lengths drift", st, 1, 32) {
        set_shape(params, setter, sel, pu.min(n), n, ro.min(n - 1));
    }
    if let Some(n) = int_slider("rot", cell(0, 1), "ROTATE", format!("{ro} steps"), "Shifts the pattern later in time", ro, 0, st - 1) {
        set_shape(params, setter, sel, pu, st, n);
    }
    param_slider(ui, setter, &tp.level, ("lvl", sel), cell(1, 1), "VOLUME", &format!("{:.0}%", tp.level.value() * 100.0), "Loudness of this track", false);
    param_slider(ui, setter, &tp.tune, ("tune", sel), cell(0, 2), "PITCH", &format!("{:+.0} semitones", tp.tune.value()), "Tune up or down", false);
    param_slider(ui, setter, &tp.decay, ("dec", sel), cell(1, 2), "LENGTH", &format!("{:.0}%", tp.decay.value() * 100.0), "How long each hit rings out", false);

    // ===== right: the eight voices =====
    p.text(o + vec2(712.0, 80.0), Align2::LEFT_TOP, "THE EIGHT VOICES", arcturia(17.0), OXBLOOD);
    p.text(o + vec2(1146.0, 82.0), Align2::RIGHT_TOP, "Click a pad to add or delete a hit", sans(11.5), BROWN);
    for t in 0..NUM_TRACKS {
        track_row(ui, &p, params, shared, setter, view, t, step, any_solo, at(712.0, 104.0 + t as f32 * 72.0, 434.0, 64.0));
    }
}

fn sound_panel(ui: &mut Ui, p: &Painter, params: &EuclidParams, shared: &Arc<Shared>, t: usize, r: Rect) {
    card(p, r, CARD, CornerRadius { nw: 5, ne: 14, sw: 14, se: 5 }, INK);
    let col = COLORS[t];
    let x0 = r.left() + 12.0;
    let w = r.width() - 24.0;
    let gc = pos2(x0 + 10.0, r.top() + 18.0);
    p.circle_filled(gc, 10.0, col);
    p.circle_stroke(gc, 10.0, Stroke::new(1.5_f32, INK));
    glyph(p, gc, 11.0, t, INK, col);
    p.text(gc + vec2(16.0, 0.0), Align2::LEFT_CENTER, format!("SOUND · {}", VOICE_NAMES[t].to_uppercase()), mono(12.0), INK);
    p.text(pos2(r.right() - 12.0, r.top() + 18.0), Align2::RIGHT_CENTER, format!("track {}", t + 1), sans(11.0), BROWN);

    let use_sample = params.extras.read().tracks[t].use_sample;
    let sample = shared.samples.get(t);
    let half = (w - 6.0) / 2.0;
    let b1 = Rect::from_min_size(pos2(x0, r.top() + 36.0), vec2(half, 28.0));
    let b2 = Rect::from_min_size(pos2(x0 + half + 6.0, r.top() + 36.0), vec2(half, 28.0));
    if button(ui, ("synth", t), b1, "BUILT-IN", if use_sample { CREAM } else { OCHRE }, INK, mono(11.0)).on_hover_text("Use the built-in drum synth").clicked() {
        params.extras.write().tracks[t].use_sample = false;
    }
    if button(ui, ("samp", t), b2, "SAMPLE", if use_sample { OCHRE } else { CREAM }, INK, mono(11.0)).on_hover_text("Play a sample from your hard drive").clicked() {
        if sample.is_some() {
            params.extras.write().tracks[t].use_sample = true;
        } else {
            pick_sample(params, shared, t);
        }
    }

    // drop zone: click to browse
    let dz = Rect::from_min_size(pos2(x0, r.top() + 72.0), vec2(w, 72.0));
    let dresp = ui.interact(dz, Id::new(("drop", t)), Sense::click());
    p.rect_filled(dz, CornerRadius::same(8), if dresp.hovered() { CARD_SEL } else { CREAM });
    let dash = |a: Pos2, b: Pos2| {
        let n = ((b - a).length() / 6.0) as usize;
        for i in (0..n).step_by(2) {
            p.line_segment([a + (b - a) * (i as f32 / n as f32), a + (b - a) * ((i + 1) as f32 / n as f32)], Stroke::new(2.0_f32, INK));
        }
    };
    dash(dz.left_top(), dz.right_top());
    dash(dz.right_top(), dz.right_bottom());
    dash(dz.right_bottom(), dz.left_bottom());
    dash(dz.left_bottom(), dz.left_top());
    let ac = pos2(dz.center().x, dz.top() + 16.0);
    for seg in [[ac + vec2(0.0, 7.0), ac - vec2(0.0, 7.0)], [ac - vec2(5.0, 2.0), ac - vec2(0.0, 7.0)], [ac + vec2(5.0, -2.0), ac - vec2(0.0, 7.0)]] {
        p.line_segment(seg, Stroke::new(2.2_f32, OXBLOOD));
    }
    let loading = shared.samples.loading[t].load(Ordering::Relaxed);
    let err = shared.samples.errors.lock()[t].clone();
    let (line1, line2, c2) = if loading {
        ("Loading…".to_string(), String::new(), BROWN)
    } else if let Some(e) = err {
        ("Click to choose another sample".to_string(), e, OXBLOOD)
    } else if let Some(s) = &sample {
        (s.name.clone(), "Click to choose another sample".to_string(), BROWN)
    } else {
        ("Click to choose a sample".to_string(), "WAV, AIFF or MP3 from your hard drive".to_string(), BROWN)
    };
    let line1 = if line1.chars().count() > 30 { format!("{}…", line1.chars().take(29).collect::<String>()) } else { line1 };
    p.text(pos2(dz.center().x, dz.top() + 38.0), Align2::CENTER_CENTER, line1, sans(13.5), INK);
    p.text(pos2(dz.center().x, dz.top() + 56.0), Align2::CENTER_CENTER, line2, sans(11.0), c2);
    if dresp.clicked() {
        pick_sample(params, shared, t);
    }

    // waveform
    let wv = Rect::from_min_size(pos2(x0, r.top() + 152.0), vec2(w, 42.0));
    p.rect_filled(wv, CornerRadius::same(6), INDIGO);
    p.rect_stroke(wv, CornerRadius::same(6), Stroke::new(2.0_f32, INK), StrokeKind::Inside);
    let bars = 54;
    let bw = (wv.width() - 12.0) / bars as f32;
    let playing_sample = use_sample && sample.is_some();
    for i in 0..bars {
        let h = match &sample {
            Some(s) if playing_sample && !s.peaks.is_empty() => s.peaks[i * s.peaks.len() / bars],
            _ => ((i as f32 * 0.9 + t as f32).sin().abs() * (-(i as f32) / 14.0).exp()).max(0.03),
        };
        let bh = (h * (wv.height() - 18.0)).max(2.0);
        let bx = wv.left() + 6.0 + i as f32 * bw;
        p.rect_filled(Rect::from_center_size(pos2(bx + bw / 2.0, wv.center().y + 4.0), vec2((bw - 1.5).max(1.0), bh)), CornerRadius::same(1), col);
    }
    p.text(wv.left_top() + vec2(7.0, 3.0), Align2::LEFT_TOP, if playing_sample { "SAMPLE" } else { "BUILT-IN SYNTH" }, mono(8.5), CREAM.gamma_multiply(0.8));

    let a = Rect::from_min_size(pos2(x0, r.top() + 204.0), vec2(w - 92.0, 30.0));
    let rm = Rect::from_min_size(pos2(r.right() - 12.0 - 86.0, r.top() + 204.0), vec2(86.0, 30.0));
    if button(ui, ("aud", t), a, "▶ AUDITION", GREEN, INK, mono(11.0)).on_hover_text("Play this track's sound once").clicked() {
        shared.audition.fetch_or(1 << t, Ordering::Relaxed);
    }
    if button(ui, ("rm", t), rm, "REMOVE", CREAM, INK, mono(11.0)).on_hover_text("Forget the sample and use the built-in sound").clicked() {
        shared.samples.clear(t);
        let mut ex = params.extras.write();
        ex.tracks[t].sample_path = None;
        ex.tracks[t].use_sample = false;
    }
    p.text(pos2(x0, r.top() + 248.0), Align2::LEFT_TOP, "Samples follow the track's Pitch and", sans(11.0), BROWN);
    p.text(pos2(x0, r.top() + 263.0), Align2::LEFT_TOP, "Length. Your Live set remembers the file.", sans(11.0), BROWN);
}

fn pick_sample(params: &EuclidParams, shared: &Arc<Shared>, t: usize) {
    let picked = rfd::FileDialog::new()
        .set_title(format!("Choose a sample for {}", VOICE_NAMES[t]))
        .add_filter("Audio", &["wav", "wave", "aif", "aiff", "mp3"])
        .pick_file();
    if let Some(path) = picked {
        let extras = params.extras.clone();
        shared.samples.start_load(t, path, move |s| {
            let mut ex = extras.write();
            ex.tracks[t].sample_path = Some(s.path.clone());
            ex.tracks[t].use_sample = true;
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn orrery(ui: &mut Ui, p: &Painter, params: &EuclidParams, setter: &ParamSetter, view: &mut View, step: i64, any_solo: bool, r: Rect) {
    // oxblood frame with cream diamonds
    p.rect_filled(r.translate(vec2(4.0, 4.0)), CornerRadius::same(12), INK);
    p.rect_filled(r, CornerRadius::same(12), OXBLOOD);
    let mut y = r.top() + 9.0;
    while y < r.bottom() - 5.0 {
        let mut x = r.left() + 9.0;
        while x < r.right() - 5.0 {
            let c = pos2(x, y);
            p.add(Shape::convex_polygon(vec![c + vec2(0.0, -3.5), c + vec2(3.5, 0.0), c + vec2(0.0, 3.5), c + vec2(-3.5, 0.0)], CREAM, Stroke::NONE));
            x += 14.0;
        }
        y += 14.0;
    }
    p.rect_stroke(r, CornerRadius::same(12), Stroke::new(2.5_f32, INK), StrokeKind::Inside);

    let c = r.center();
    let disc = r.width() / 2.0 - 10.0;
    p.circle_filled(c, disc + 2.5, INK);
    for i in 0..12 {
        let rad = disc - i as f32 * (disc / 12.0);
        p.circle_filled(c, rad, if i % 2 == 0 { INDIGO } else { Color32::from_rgb(0x23, 0x2b, 0x5e) });
    }
    let mut seed = 3u32;
    for _ in 0..90 {
        seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
        let a = (seed >> 8) as f32 / 16_777_216.0 * TAU;
        seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
        let d = ((seed >> 8) as f32 / 16_777_216.0).sqrt() * disc;
        p.circle_filled(c + vec2(a.cos(), a.sin()) * d, 0.9, OCHRE.gamma_multiply(0.35));
    }

    let radius = |t: usize| disc - 14.0 - t as f32 * 15.0;
    let sel = view.sel;
    let mut dots: Vec<(usize, usize, Pos2)> = Vec::new();
    let patterns: Vec<(Vec<bool>, bool)> = (0..NUM_TRACKS).map(|t| pattern(params, t)).collect();
    for t in 0..NUM_TRACKS {
        let tp = &params.tracks[t];
        let quiet = tp.mute.value() || (any_solo && !tp.solo.value());
        let n = tp.steps.value().max(1) as usize;
        let rad = radius(t);
        let col = COLORS[t];
        let is_sel = t == sel;
        let orbit_col = if is_sel { col } else { BRASS.gamma_multiply(0.35) };
        for i in 0..72 {
            let a = i as f32 / 72.0 * TAU;
            p.circle_filled(c + vec2(a.cos(), a.sin()) * rad, if is_sel { 1.1 } else { 0.7 }, orbit_col);
        }
        let pat = &patterns[t].0;
        let pts: Vec<Pos2> = (0..n).filter(|k| pat[*k]).map(|k| {
            let a = k as f32 / n as f32 * TAU - FRAC_PI_2;
            c + vec2(a.cos(), a.sin()) * rad
        }).collect();
        if pts.len() > 2 {
            p.add(Shape::closed_line(pts, Stroke::new(1.4_f32, col.gamma_multiply(if quiet { 0.12 } else if is_sel { 0.9 } else { 0.4 }))));
        }
        let cur = if step >= 0 { Some(step.rem_euclid(n as i64) as usize) } else { None };
        for k in 0..n {
            let a = k as f32 / n as f32 * TAU - FRAC_PI_2;
            let pt = c + vec2(a.cos(), a.sin()) * rad;
            dots.push((t, k, pt));
            let on = pat[k];
            let now = cur == Some(k);
            let size = match (is_sel, on) {
                (true, true) => 6.5,
                (true, false) => 4.0,
                (false, true) => 4.3,
                _ => 2.2,
            } * if now { 1.3 } else { 1.0 };
            let mut fill = if on { col } else if is_sel { CREAM } else { Color32::from_rgb(0x6b, 0x6a, 0x8a) };
            if quiet {
                fill = fill.gamma_multiply(0.3);
            }
            p.circle_filled(pt, size, fill);
            if on {
                p.circle_stroke(pt, size, Stroke::new(1.3_f32, INK));
            }
            if now {
                p.circle_stroke(pt, size + 2.0, Stroke::new(1.8_f32, Color32::from_rgb(0xff, 0xf6, 0xd8)));
            }
        }
    }

    // click a dot: select its track and add/delete that hit
    let hub_r = 64.0;
    let resp = ui.interact(Rect::from_center_size(c, vec2(disc * 2.0, disc * 2.0)), Id::new("orrery"), Sense::click());
    if let Some(pos) = resp.hover_pos() {
        if (pos - c).length() > hub_r + 10.0 {
            let nearest = dots.iter().cloned().min_by(|a, b| (a.2 - pos).length().total_cmp(&(b.2 - pos).length()));
            if let Some((t, k, pt)) = nearest {
                if (pt - pos).length() < 9.0 {
                    p.circle_stroke(pt, 9.0, Stroke::new(1.5_f32, CREAM));
                    if resp.clicked() {
                        view.sel = t;
                        toggle_step(params, setter, t, k);
                    }
                }
            }
        }
    }

    // hub: the eye and the shape controls
    let sel = view.sel;
    let tp = &params.tracks[sel];
    let col = COLORS[sel];
    p.circle_filled(c, hub_r + 8.0, INK);
    p.circle_filled(c, hub_r + 5.5, col);
    p.circle_filled(c, hub_r + 1.0, INK);
    p.circle_filled(c, hub_r - 1.5, CARD);
    let eye_c = c - vec2(0.0, 42.0);
    let eye: Vec<Pos2> = (0..28).map(|i| {
        let a = i as f32 / 28.0 * TAU;
        eye_c + vec2(a.cos() * 17.0, a.sin() * 7.0)
    }).collect();
    p.add(Shape::convex_polygon(eye, CREAM, Stroke::new(1.8_f32, INK)));
    p.circle_filled(eye_c, 5.0, col);
    p.circle_stroke(eye_c, 5.0, Stroke::new(1.5_f32, INK));
    p.circle_filled(eye_c, 1.8, INK);
    let (pu, st, ro) = (tp.pulses.value(), tp.steps.value().max(1), tp.rotate.value());
    let edited = pattern(params, sel).1;
    p.text(c - vec2(0.0, 27.0), Align2::CENTER_CENTER, VOICE_NAMES[sel].to_uppercase(), mono(9.5), INK);
    p.text(c - vec2(0.0, 12.0), Align2::CENTER_CENTER, if edited { "EDITED".to_string() } else { format!("E({pu},{st})") }, mono(15.0), OXBLOOD);
    let rows: [(&str, String); 3] = [("hits", format!("{pu} HITS")), ("steps", format!("{st} STEPS")), ("rot", format!("ROTATE {ro}"))];
    for (i, (key, text)) in rows.iter().enumerate() {
        let y = c.y + 7.0 + i as f32 * 19.0;
        let minus = Rect::from_center_size(pos2(c.x - 42.0, y), vec2(18.0, 16.0));
        let plus = Rect::from_center_size(pos2(c.x + 42.0, y), vec2(18.0, 16.0));
        p.text(pos2(c.x, y), Align2::CENTER_CENTER, text, mono(9.0), INK);
        let dm = button(ui, ("hub-", *key), minus, "−", CREAM, INK, mono(12.0)).clicked();
        let dp = button(ui, ("hub+", *key), plus, "+", CREAM, INK, mono(12.0)).clicked();
        let d = if dp { 1 } else if dm { -1 } else { 0 };
        if d != 0 {
            match *key {
                "hits" => set_shape(params, setter, sel, pu + d, st, ro),
                "steps" => {
                    let n = (st + d).clamp(1, 32);
                    set_shape(params, setter, sel, pu.min(n), n, ro.min(n - 1))
                }
                _ => set_shape(params, setter, sel, pu, st, ro + d),
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn track_row(ui: &mut Ui, p: &Painter, params: &EuclidParams, shared: &Arc<Shared>, setter: &ParamSetter, view: &mut View, t: usize, step: i64, any_solo: bool, r: Rect) {
    let tp: &TrackParams = &params.tracks[t];
    let col = COLORS[t];
    let is_sel = view.sel == t;
    let quiet = tp.mute.value() || (any_solo && !tp.solo.value());
    let rad = CornerRadius { nw: 12, ne: 5, sw: 4, se: 14 };
    let mut fill = if is_sel { CARD_SEL } else { CARD };
    if quiet {
        fill = Color32::from_rgb(0xcf, 0xc0, 0x9c);
    }
    card(p, r, fill, rad, if is_sel { col } else { Color32::from_rgba_unmultiplied(0x1c, 0x17, 0x12, 90) });
    p.rect_filled(Rect::from_min_size(r.min + vec2(2.0, 2.0), vec2(5.0, r.height() - 4.0)), CornerRadius { nw: 10, ne: 0, sw: 2, se: 0 }, col);

    // the name area selects the track
    let name_r = Rect::from_min_size(r.min + vec2(12.0, 5.0), vec2(r.width() - 92.0, 24.0));
    if ui.interact(name_r, Id::new(("name", t)), Sense::click()).on_hover_text("Select this track").clicked() {
        view.sel = t;
    }
    let gc = name_r.left_center() + vec2(11.0, 0.0);
    p.circle_filled(gc, 11.0, col);
    p.circle_stroke(gc, 11.0, Stroke::new(1.8_f32, INK));
    glyph(p, gc, 12.0, t, INK, col);
    let name_end = p.text(gc + vec2(18.0, 0.0), Align2::LEFT_CENTER, format!("{} · {}", t + 1, VOICE_NAMES[t]), mono(12.5), INK);
    let use_sample = params.extras.read().tracks[t].use_sample;
    let src = if use_sample {
        shared.samples.get(t).map(|s| s.name.clone()).unwrap_or_else(|| "sample missing".into())
    } else {
        "built-in".into()
    };
    let src = if src.chars().count() > 18 { format!("{}…", src.chars().take(17).collect::<String>()) } else { src };
    let src_end = p.text(name_end.right_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, format!("· {src}"), sans(11.5), BROWN);
    let (pat, edited) = pattern(params, t);
    if edited {
        let tag = Rect::from_min_size(pos2(src_end.right() + 8.0, gc.y - 8.0), vec2(50.0, 16.0));
        p.rect_filled(tag, CornerRadius::same(3), OXBLOOD);
        p.text(tag.center(), Align2::CENTER_CENTER, "EDITED", mono(9.0), CREAM);
    }

    // pads
    let n = pat.len();
    let avail = r.width() - 26.0;
    let groups = (n.saturating_sub(1) / 4) as f32;
    let w = ((avail - 3.0 * (n as f32 - 1.0) - 4.0 * groups) / n as f32).min(20.0);
    let cur = if step >= 0 { Some(step.rem_euclid(n as i64) as usize) } else { None };
    let mut x = r.left() + 14.0;
    for (k, &on) in pat.iter().enumerate() {
        let pr = Rect::from_min_size(pos2(x, r.top() + 35.0), vec2(w, 22.0));
        let resp = ui.interact(pr, Id::new(("pad", t, k)), Sense::click());
        let now = cur == Some(k);
        let pr2 = if now { pr.translate(vec2(0.0, -2.0)) } else { pr };
        let prad = if k % 2 == 0 { CornerRadius { nw: 2, ne: 6, sw: 6, se: 2 } } else { CornerRadius { nw: 6, ne: 2, sw: 2, se: 6 } };
        let mut fill = if on { col } else { PAD_OFF };
        if resp.hovered() {
            fill = fill.gamma_multiply(0.85);
        }
        p.rect_filled(pr2, prad, fill);
        p.rect_stroke(pr2, prad, Stroke::new(if now { 2.5_f32 } else { 1.5 }, if now { INK } else { Color32::from_rgba_unmultiplied(0x1c, 0x17, 0x12, 150) }), StrokeKind::Inside);
        if resp.clicked() {
            view.sel = t;
            toggle_step(params, setter, t, k);
        }
        x += w + 3.0 + if k % 4 == 3 { 4.0 } else { 0.0 };
    }
    if quiet {
        // fade the row; M and S are drawn on top and stay clear
        p.rect_filled(r.shrink(2.0), rad, Color32::from_rgba_unmultiplied(0xe6, 0xd6, 0xb2, 165));
    }
    let m = Rect::from_min_size(pos2(r.right() - 72.0, r.top() + 6.0), vec2(28.0, 22.0));
    let s = Rect::from_min_size(pos2(r.right() - 38.0, r.top() + 6.0), vec2(28.0, 22.0));
    let muted = tp.mute.value();
    if button(ui, ("mute", t), m, "M", if muted { OXBLOOD } else { CREAM }, if muted { CREAM } else { INK }, mono(11.0)).on_hover_text("Mute").clicked() {
        set_bool(setter, &tp.mute, !muted);
    }
    let solo = tp.solo.value();
    if button(ui, ("solo", t), s, "S", if solo { OCHRE } else { CREAM }, INK, mono(11.0)).on_hover_text("Solo").clicked() {
        set_bool(setter, &tp.solo, !solo);
    }

}
