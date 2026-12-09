//! Plugin window, ported from the approved web test version: parchment and
//! indigo, the alien in an arch, a clickable orrery, track rows with velocity
//! pads and FX/M/S buttons, Track/Velocity/Sends tabs with Clear/Save/Load,
//! and an Effect Returns view.

use crate::euclid::is_hit;
use crate::patterns::{self, SavedPattern};
use crate::voices::VOICE_NAMES;
use crate::{CustomPattern, EuclidParams, Rate, Shared, FX_NAMES, NUM_FX, NUM_TRACKS};
use nih_plug::prelude::*;
use nih_plug_egui::egui::{
    self, pos2, vec2, Align2, Color32, ColorImage, CornerRadius, FontData, FontDefinitions, FontFamily,
    FontId, Id, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, TextureHandle,
    TextureOptions, Ui,
};
use nih_plug_egui::{create_egui_editor, EguiState};
use std::f32::consts::{FRAC_PI_2, TAU};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Sized to fit a 13-inch laptop screen alongside Live's own window chrome.
pub const WIDTH: u32 = 1160;
pub const HEIGHT: u32 = 720;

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
const INDIGO2: Color32 = Color32::from_rgb(0x23, 0x2b, 0x5e);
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
const FX_COLORS: [Color32; NUM_FX] = [
    Color32::from_rgb(0xe0, 0xa5, 0x2e),
    Color32::from_rgb(0x4a, 0x63, 0xc4),
    Color32::from_rgb(0xb8, 0x33, 0x6a),
    Color32::from_rgb(0x2f, 0x9c, 0x96),
    Color32::from_rgb(0x5e, 0x9e, 0x3f),
];

const RATES: [Rate; 5] = [Rate::Sixteenth, Rate::Eighth, Rate::ThirtySecond, Rate::EighthTriplet, Rate::SixteenthTriplet];

pub fn default_state() -> Arc<EguiState> {
    EguiState::from_size(WIDTH, HEIGHT)
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Track,
    Velocity,
    Sends,
}

#[derive(Default)]
struct View {
    sel: usize,
    tab: Tab,
    effects: bool,
    load_open: bool,
    library: Vec<(PathBuf, SavedPattern)>,
    flash: Option<(String, Instant)>,
    /// Tempo being typed in, if the tempo field is in edit mode.
    tempo_edit: Option<String>,
    /// Tempo drag in progress: (tempo at start, pointer y at start)
    tempo_drag: Option<(f32, f32)>,
    /// Set if drawing the window ever failed; shows a message instead of crashing Live.
    broken: bool,
    /// Pad being dragged for velocity: (track, step, start velocity, start y)
    pad_drag: Option<(usize, usize, f32, f32)>,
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
            // Spacebar starts/stops the plugin's own transport (click the window first
            // so it has keyboard focus).
            if view.tempo_edit.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Space)) {
                toggle_play(&params, &shared, view);
            }
            egui::CentralPanel::default().frame(egui::Frame::new().fill(PARCH)).show(ctx, |ui| {
                if view.broken {
                    ui.label(egui::RichText::new("Euclid Eight hit a problem drawing its window. Close and reopen it; the sound keeps playing.").color(OXBLOOD));
                    return;
                }
                let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| draw(ui, &params, &shared, setter, view))).is_ok();
                if !ok {
                    view.broken = true;
                }
            });
            if shared.playing.load(Ordering::Relaxed) || view.pad_drag.is_some() || view.tempo_drag.is_some() {
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(Duration::from_millis(120));
            }
        },
    )
}

// ---------- the file chooser ----------
//
// The chooser runs out of process on a background thread (see
// samples::choose_file), so nothing here touches Live's windows.

fn open_file_chooser(params: &EuclidParams, shared: &Arc<Shared>, t: usize) {
    let extras = params.extras.clone();
    shared.samples.pick(t, format!("Choose a sample for {}", VOICE_NAMES[t]), move |s| {
        let mut ex = extras.write();
        ex.tracks[t].sample_path = Some(s.path.clone());
        ex.tracks[t].use_sample = true;
    });
}

// ---------- transport ----------

fn toggle_play(params: &EuclidParams, shared: &Arc<Shared>, view: &mut View) {
    if shared.following_live.load(Ordering::Relaxed) {
        view.flash = Some(("Live is playing: stop Live, or turn off Live Sync".into(), Instant::now() + Duration::from_millis(2200)));
        return;
    }
    let _ = params;
    let now = shared.own_play.load(Ordering::Relaxed);
    shared.own_play.store(!now, Ordering::Relaxed);
}

// ---------- small drawing helpers ----------

fn card(p: &Painter, r: Rect, fill: Color32, radius: CornerRadius, shadow: Color32) {
    p.rect_filled(r.translate(vec2(3.0, 3.0)), radius, shadow);
    p.rect_filled(r, radius, fill);
    p.rect_stroke(r, radius, Stroke::new(2.0_f32, INK), StrokeKind::Inside);
}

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

fn small_button(ui: &mut Ui, id: impl std::hash::Hash, r: Rect, label: &str, on: bool) -> Response {
    button(ui, id, r, label, if on { OCHRE } else { CREAM }, INK, mono(10.5))
}

fn glyph(p: &Painter, c: Pos2, s: f32, idx: usize, col: Color32, bg: Color32) {
    let st = Stroke::new(1.6_f32, col);
    match idx {
        0 => {
            p.circle_stroke(c, s * 0.26, st);
            for i in 0..8 {
                let a = i as f32 / 8.0 * TAU;
                let d = vec2(a.cos(), a.sin());
                p.line_segment([c + d * s * 0.4, c + d * s * 0.58], st);
            }
        }
        1 => {
            let pts: Vec<Pos2> = (0..24).map(|i| {
                let a = i as f32 / 24.0 * TAU;
                c + vec2(a.cos() * s * 0.55, a.sin() * s * 0.28)
            }).collect();
            p.add(Shape::closed_line(pts, st));
            p.circle_filled(c, s * 0.15, col);
        }
        2 => {
            for (i, h) in [0.45f32, 0.75, 0.65, 0.4].iter().enumerate() {
                let x = c.x - s * 0.33 + i as f32 * s * 0.22;
                p.line_segment([pos2(x, c.y + s * 0.42), pos2(x, c.y + s * 0.42 - h * s)], st);
            }
            p.line_segment([pos2(c.x - s * 0.45, c.y + s * 0.42), pos2(c.x + s * 0.45, c.y + s * 0.42)], st);
        }
        3 => {
            let pts: Vec<Pos2> = (0..56).map(|i| {
                let a = i as f32 * 0.22;
                c + vec2(a.cos(), a.sin()) * (s * 0.03 + a * s * 0.043)
            }).collect();
            p.add(Shape::line(pts, st));
        }
        4 => {
            let pts: Vec<Pos2> = (0..10).map(|i| {
                let a = i as f32 / 10.0 * TAU - FRAC_PI_2;
                let r = if i % 2 == 0 { s * 0.55 } else { s * 0.22 };
                c + vec2(a.cos(), a.sin()) * r
            }).collect();
            p.add(Shape::closed_line(pts, st));
        }
        5 => {
            p.circle_filled(c, s * 0.48, col);
            p.circle_filled(c + vec2(s * 0.22, -s * 0.12), s * 0.4, bg);
        }
        6 => {
            let tri = vec![c + vec2(0.0, -s * 0.5), c + vec2(s * 0.52, s * 0.42), c + vec2(-s * 0.52, s * 0.42)];
            p.add(Shape::closed_line(tri, st));
            p.circle_filled(c + vec2(0.0, s * 0.12), s * 0.11, col);
        }
        _ => {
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
fn cycle_enum<T: Enum + PartialEq + 'static>(setter: &ParamSetter, p: &EnumParam<T>) {
    let n = T::variants().len();
    let i = p.value().to_index();
    setter.begin_set_parameter(p);
    setter.set_parameter(p, T::from_index((i + 1) % n));
    setter.end_set_parameter(p);
}
fn enum_name<T: Enum + PartialEq + 'static>(p: &EnumParam<T>) -> &'static str {
    T::variants()[p.value().to_index()]
}

fn pattern(params: &EuclidParams, t: usize) -> (Vec<bool>, bool) {
    let p = &params.tracks[t];
    let (pu, st, ro) = (p.pulses.value(), p.steps.value().max(1), p.rotate.value());
    if let Some(c) = params.extras.read().custom_for(t, pu, st, ro) {
        return (c.hits.clone(), true);
    }
    ((0..st as i64).map(|i| is_hit(pu, st, ro, i)).collect(), false)
}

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

fn set_vel(params: &EuclidParams, t: usize, k: usize, v: f32) {
    let mut ex = params.extras.write();
    let mut vel = ex.tracks[t].vel_full();
    if k < vel.len() {
        vel[k] = v.clamp(0.05, 1.0);
    }
    ex.tracks[t].vel = vel;
}

// ---------- slider ----------

struct Gesture {
    new: Option<f32>,
    began: bool,
    ended: bool,
    reset: bool,
}

#[allow(clippy::too_many_arguments)]
fn slider(ui: &mut Ui, id: impl std::hash::Hash, r: Rect, label: &str, value_text: &str, hint: &str, frac: f32, on_dark: bool, accent: Option<Color32>) -> Gesture {
    let p = ui.painter().clone();
    let (txt, sub) = if on_dark { (CREAM, Color32::from_rgb(0xc8, 0xbf, 0xa0)) } else { (INK, BROWN) };
    let val = accent.unwrap_or(if on_dark { OCHRE } else { OXBLOOD });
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

#[allow(clippy::too_many_arguments)]
fn param_slider<P: Param>(ui: &mut Ui, setter: &ParamSetter, param: &P, id: impl std::hash::Hash, r: Rect, label: &str, value_text: &str, hint: &str, on_dark: bool, accent: Option<Color32>) {
    let g = slider(ui, id, r, label, value_text, hint, param.unmodulated_normalized_value(), on_dark, accent);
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

fn pct(v: f32) -> String {
    format!("{:.0}%", v * 100.0)
}

// ---------- the window ----------

fn draw(ui: &mut Ui, params: &EuclidParams, shared: &Arc<Shared>, setter: &ParamSetter, view: &mut View) {
    let full = ui.max_rect();
    let o = full.min;
    let at = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(o + vec2(x, y), vec2(w, h));
    let p = ui.painter().clone();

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
    let any_solo = params.tracks.iter().any(|t| t.solo.value());

    // ===== top plate =====
    plate(&p, at(14.0, 12.0, 830.0, 52.0));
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
    tempo_field(ui, &p, params, shared, setter, view, at(144.0, 18.0, 136.0, 40.0));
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
    param_slider(ui, setter, &params.swing, "swing", at(428.0, 19.0, 180.0, 34.0), "SWING (SHUFFLE)", &format!("{:.0}%", params.swing.value() * 100.0), "", true, None);
    let following = shared.following_live.load(Ordering::Relaxed);
    let own = shared.own_play.load(Ordering::Relaxed);
    let (label, fill, txt, tip) = if following {
        ("▶ LIVE", GREEN, INK, "Following Live's transport. Stop Live, or turn off Live Sync, to use Play here")
    } else if own {
        ("■ STOP", OXBLOOD, CREAM, "Stop (spacebar)")
    } else {
        ("▶ PLAY", GREEN, INK, "Play at the plugin's tempo (spacebar). Click the window first so it gets the key")
    };
    if button(ui, "play", at(632.0, 22.0, 96.0, 32.0), label, fill, txt, mono(12.0)).on_hover_text(tip).clicked() {
        toggle_play(params, shared, view);
    }
    let sync = params.live_sync.value();
    if button(ui, "sync", at(734.0, 22.0, 96.0, 32.0), if sync { "LIVE SYNC" } else { "SYNC OFF" }, if sync { OCHRE } else { CREAM }, INK, mono(11.0))
        .on_hover_text(if sync { "On: when Live plays, Euclid Eight follows Live's tempo and position" } else { "Off: Euclid Eight ignores Live's transport and runs on its own Play and tempo" })
        .clicked()
    {
        set_bool(setter, &params.live_sync, !sync);
    }
    let _ = playing;
    plate(&p, at(858.0, 12.0, 288.0, 52.0));
    param_slider(ui, setter, &params.master, "master", at(878.0, 19.0, 248.0, 34.0), "MASTER VOLUME", &format!("{:.1} dB", util::gain_to_db(params.master.value())), "", true, None);

    // ===== left: title, alien, sound =====
    let title = at(14.0, 76.0, 250.0, 56.0);
    p.rect_filled(title.translate(vec2(4.0, 4.0)), CornerRadius::same(8), OXBLOOD);
    p.rect_filled(title, CornerRadius::same(8), INK);
    p.text(title.center() - vec2(0.0, 7.0), Align2::CENTER_CENTER, "EUCLID EIGHT", arcturia(23.0), OCHRE);
    p.text(title.center() + vec2(0.0, 16.0), Align2::CENTER_CENTER, "ORACLE OF THE EIGHTFOLD PULSE", mono(8.5), CREAM);

    let arch = at(14.0, 144.0, 250.0, 256.0);
    let arch_rad = CornerRadius { nw: 125, ne: 125, sw: 8, se: 8 };
    p.rect_filled(arch.translate(vec2(4.0, 4.0)), arch_rad, INK);
    p.rect_filled(arch, arch_rad, OLIVE);
    if let Some(tex) = &view.alien {
        // Cover the arch at the picture's true proportions (same maths as the web
        // version): scale to fill, centre horizontally, sit it at the bottom.
        let [iw, ih] = tex.size();
        let (iw, ih) = (iw as f32, ih as f32);
        let sc = (arch.width() / iw).max(arch.height() / ih) * 1.06;
        let (dw, dh) = (iw * sc, ih * sc);
        let x0 = arch.left() + (arch.width() - dw) / 2.0;
        let y0 = arch.bottom() - dh + dh * 0.03;
        let uv = Rect::from_min_max(
            pos2((arch.left() - x0) / dw, (arch.top() - y0) / dh),
            pos2((arch.right() - x0) / dw, (arch.bottom() - y0) / dh),
        );
        ui.put(arch, egui::Image::new(tex).uv(uv).corner_radius(arch_rad).maintain_aspect_ratio(false).fit_to_exact_size(arch.size()));
    }
    p.rect_stroke(arch, arch_rad, Stroke::new(2.5_f32, INK), StrokeKind::Inside);

    let sel = view.sel.min(NUM_TRACKS - 1);
    sound_panel(ui, &p, params, shared, sel, at(14.0, 412.0, 250.0, 296.0));

    // ===== middle =====
    orrery(ui, &p, params, setter, view, step, any_solo, at(278.0, 76.0, 420.0, 400.0));
    middle_panel(ui, &p, params, setter, view, step, at(278.0, 488.0, 420.0, 220.0));

    // ===== right =====
    if small_button(ui, "v-voices", at(712.0, 76.0, 190.0, 24.0), "THE EIGHT VOICES", !view.effects).clicked() {
        view.effects = false;
    }
    if small_button(ui, "v-fx", at(908.0, 76.0, 170.0, 24.0), "EFFECT RETURNS", view.effects).clicked() {
        view.effects = true;
    }
    if view.effects {
        effects(ui, &p, params, setter, at(712.0, 108.0, 434.0, 600.0));
    } else {
        for t in 0..NUM_TRACKS {
            track_row(ui, &p, params, shared, setter, view, t, step, any_solo, at(712.0, 108.0 + t as f32 * 75.0, 434.0, 67.0));
        }
    }

    if view.load_open {
        load_popup(ui, params, setter, view, at(452.0, 518.0, 240.0, 182.0));
    }
    if let Some((msg, until)) = &view.flash {
        if Instant::now() < *until {
            let r = at(458.0, 680.0, 230.0, 22.0);
            p.rect_filled(r, CornerRadius::same(6), INK);
            p.text(r.center(), Align2::CENTER_CENTER, msg, sans(12.0), CREAM);
        }
    }
}

/// Tempo display. While following Live it shows Live's tempo (read-only);
/// otherwise click to type a tempo, or drag up/down, like Live's tempo field.
#[allow(clippy::too_many_arguments)]
fn tempo_field(ui: &mut Ui, p: &Painter, params: &EuclidParams, shared: &Arc<Shared>, setter: &ParamSetter, view: &mut View, r: Rect) {
    let following = shared.following_live.load(Ordering::Relaxed);
    p.rect_filled(r, CornerRadius::same(4), LCD);
    let editing = view.tempo_edit.is_some();
    p.rect_stroke(r, CornerRadius::same(4), Stroke::new(2.0_f32, if editing { AMBER } else { Color32::from_rgb(0x3a, 0x2a, 0x10) }), StrokeKind::Inside);
    p.text(r.left_top() + vec2(8.0, 5.0), Align2::LEFT_TOP, if following { "TEMPO · FROM LIVE" } else { "TEMPO · TYPE OR DRAG" }, mono(8.5), Color32::from_rgb(0xc8, 0xa0, 0x50));
    let tp = &params.own_tempo;
    if following {
        view.tempo_edit = None;
        p.text(r.left_bottom() + vec2(8.0, -4.0), Align2::LEFT_BOTTOM, format!("{:.2} BPM", shared.tempo.load(Ordering::Relaxed)), mono(17.0), AMBER);
        ui.interact(r, Id::new("tempo"), Sense::hover()).on_hover_text("Live is playing, so its tempo is used. Turn off Live Sync to set your own");
        return;
    }
    if let Some(buf) = view.tempo_edit.as_mut() {
        let edit_r = Rect::from_min_max(r.left_bottom() + vec2(6.0, -24.0), r.right_bottom() - vec2(6.0, 2.0));
        let resp = ui.put(
            edit_r,
            egui::TextEdit::singleline(buf).font(mono(17.0)).text_color(AMBER).frame(false).desired_width(edit_r.width()).char_limit(7),
        );
        if !resp.has_focus() && !resp.lost_focus() {
            resp.request_focus();
        }
        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if esc {
            view.tempo_edit = None;
        } else if enter || resp.lost_focus() {
            if let Ok(v) = buf.trim().replace(',', ".").parse::<f32>() {
                setter.begin_set_parameter(tp);
                setter.set_parameter(tp, v.clamp(40.0, 240.0));
                setter.end_set_parameter(tp);
            }
            view.tempo_edit = None;
        }
        return;
    }
    p.text(r.left_bottom() + vec2(8.0, -4.0), Align2::LEFT_BOTTOM, format!("{:.2} BPM", tp.value()), mono(17.0), AMBER);
    let resp = ui
        .interact(r, Id::new("tempo"), Sense::click_and_drag())
        .on_hover_text("Click to type a tempo, or drag up/down. Double-click: 120");
    if resp.drag_started() {
        if let Some(pos) = resp.interact_pointer_pos() {
            view.tempo_drag = Some((tp.value(), pos.y));
            setter.begin_set_parameter(tp);
        }
    }
    if resp.dragged() {
        if let (Some((v0, y0)), Some(pos)) = (view.tempo_drag, resp.interact_pointer_pos()) {
            setter.set_parameter(tp, (v0 + ((y0 - pos.y) / 3.0).round()).clamp(40.0, 240.0));
        }
    }
    if resp.drag_stopped() {
        view.tempo_drag = None;
        setter.end_set_parameter(tp);
    }
    if resp.double_clicked() {
        setter.begin_set_parameter(tp);
        setter.set_parameter(tp, 120.0);
        setter.end_set_parameter(tp);
        view.tempo_edit = None;
    } else if resp.clicked() {
        view.tempo_edit = Some(format!("{:.2}", tp.value()));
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
    if button(ui, ("synth", t), Rect::from_min_size(pos2(x0, r.top() + 36.0), vec2(half, 28.0)), "BUILT-IN", if use_sample { CREAM } else { OCHRE }, INK, mono(11.0)).on_hover_text("Use the built-in drum synth").clicked() {
        params.extras.write().tracks[t].use_sample = false;
    }
    if button(ui, ("samp", t), Rect::from_min_size(pos2(x0 + half + 6.0, r.top() + 36.0), vec2(half, 28.0)), "SAMPLE", if use_sample { OCHRE } else { CREAM }, INK, mono(11.0)).on_hover_text("Play a sample from your hard drive").clicked() {
        if sample.is_some() {
            params.extras.write().tracks[t].use_sample = true;
        } else {
            open_file_chooser(params, shared, t);
        }
    }

    let dz = Rect::from_min_size(pos2(x0, r.top() + 72.0), vec2(w, 72.0));
    let dresp = ui.interact(dz, Id::new(("drop", t)), Sense::click()).on_hover_text("Choose a WAV, AIFF or MP3");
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
    let picking = shared.samples.picking[t].load(Ordering::Relaxed);
    let loading = shared.samples.loading[t].load(Ordering::Relaxed);
    let err = shared.samples.errors.lock()[t].clone();
    let (line1, line2, c2) = if picking {
        ("Choosing a file…".to_string(), "Pick a sample in the window that opened".to_string(), BROWN)
    } else if loading {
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
        open_file_chooser(params, shared, t);
    }

    let wv = Rect::from_min_size(pos2(x0, r.top() + 152.0), vec2(w, 42.0));
    p.rect_filled(wv, CornerRadius::same(6), INDIGO);
    p.rect_stroke(wv, CornerRadius::same(6), Stroke::new(2.0_f32, INK), StrokeKind::Inside);
    let bars = 54;
    let bw = (wv.width() - 12.0) / bars as f32;
    let smp = use_sample && sample.is_some();
    for i in 0..bars {
        let h = match &sample {
            Some(s) if smp && !s.peaks.is_empty() => s.peaks[i * s.peaks.len() / bars],
            _ => ((i as f32 * 0.9 + t as f32).sin().abs() * (-(i as f32) / 14.0).exp()).max(0.03),
        };
        let bh = (h * 24.0).max(2.0);
        let bx = wv.left() + 6.0 + i as f32 * bw;
        p.rect_filled(Rect::from_center_size(pos2(bx + bw / 2.0, wv.center().y + 4.0), vec2((bw - 1.5).max(1.0), bh)), CornerRadius::same(1), col);
    }
    p.text(wv.left_top() + vec2(7.0, 3.0), Align2::LEFT_TOP, if smp { "SAMPLE" } else { "BUILT-IN SYNTH" }, mono(8.5), CREAM.gamma_multiply(0.8));

    if button(ui, ("aud", t), Rect::from_min_size(pos2(x0, r.top() + 204.0), vec2(w - 92.0, 30.0)), "▶ AUDITION", GREEN, INK, mono(11.0)).on_hover_text("Play this track's sound once").clicked() {
        shared.audition.fetch_or(1 << t, Ordering::Relaxed);
    }
    if button(ui, ("rm", t), Rect::from_min_size(pos2(r.right() - 98.0, r.top() + 204.0), vec2(86.0, 30.0)), "REMOVE", CREAM, INK, mono(11.0)).on_hover_text("Forget the sample and use the built-in sound").clicked() {
        shared.samples.clear(t);
        let mut ex = params.extras.write();
        ex.tracks[t].sample_path = None;
        ex.tracks[t].use_sample = false;
    }
    p.text(pos2(x0, r.top() + 248.0), Align2::LEFT_TOP, "Samples follow the track's Pitch and", sans(11.0), BROWN);
    p.text(pos2(x0, r.top() + 263.0), Align2::LEFT_TOP, "Length. Your Live set remembers the file.", sans(11.0), BROWN);
}

#[allow(clippy::too_many_arguments)]
fn orrery(ui: &mut Ui, p: &Painter, params: &EuclidParams, setter: &ParamSetter, view: &mut View, step: i64, any_solo: bool, r: Rect) {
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
    let disc = 188.0;
    p.circle_filled(c, disc + 2.5, INK);
    for i in 0..12 {
        p.circle_filled(c, disc - i as f32 * (disc / 12.0), if i % 2 == 0 { INDIGO } else { INDIGO2 });
    }
    let mut seed = 3u32;
    for _ in 0..90 {
        seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
        let a = (seed >> 8) as f32 / 16_777_216.0 * TAU;
        seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
        let d = ((seed >> 8) as f32 / 16_777_216.0).sqrt() * disc;
        p.circle_filled(c + vec2(a.cos(), a.sin()) * d, 0.9, OCHRE.gamma_multiply(0.35));
    }

    let radius = |t: usize| disc - 14.0 - t as f32 * 13.5;
    let sel = view.sel;
    let mut dots: Vec<(usize, usize, Pos2)> = Vec::new();
    let vels: Vec<Vec<f32>> = {
        let ex = params.extras.read();
        (0..NUM_TRACKS).map(|t| ex.tracks[t].vel_full()).collect()
    };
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
        let (pat, _) = pattern(params, t);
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
            let mut size = match (is_sel, on) {
                (true, true) => 6.5,
                (true, false) => 4.0,
                (false, true) => 4.3,
                _ => 2.2,
            } * if now { 1.3 } else { 1.0 };
            if on {
                size *= 0.7 + 0.3 * vels[t][k];
            }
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

    let hub_r = 62.0;
    let resp = ui.interact(Rect::from_center_size(c, vec2(disc * 2.0, disc * 2.0)), Id::new("orrery"), Sense::click());
    if let Some(pos) = resp.hover_pos() {
        if (pos - c).length() > hub_r + 8.0 && (pos - c).length() < disc {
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

    let sel = view.sel;
    let tp = &params.tracks[sel];
    let col = COLORS[sel];
    p.circle_filled(c, hub_r + 8.0, INK);
    p.circle_filled(c, hub_r + 5.5, col);
    p.circle_filled(c, hub_r + 1.0, INK);
    p.circle_filled(c, hub_r - 1.5, CARD);
    let eye_c = c - vec2(0.0, 40.0);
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
    p.text(c - vec2(0.0, 25.0), Align2::CENTER_CENTER, VOICE_NAMES[sel].to_uppercase(), mono(9.5), INK);
    p.text(c - vec2(0.0, 10.0), Align2::CENTER_CENTER, if edited { "EDITED".to_string() } else { format!("E({pu},{st})") }, mono(15.0), OXBLOOD);
    let rows: [(&str, String); 3] = [("hits", format!("{pu} HITS")), ("steps", format!("{st} STEPS")), ("rot", format!("ROTATE {ro}"))];
    for (i, (key, text)) in rows.iter().enumerate() {
        let y = c.y + 5.0 + i as f32 * 17.0;
        p.text(pos2(c.x, y + 1.0), Align2::CENTER_CENTER, text, mono(9.0), INK);
        let dm = button(ui, ("hub-", *key), Rect::from_min_size(pos2(c.x - 48.0, y - 7.0), vec2(17.0, 15.0)), "−", CREAM, INK, mono(11.0)).clicked();
        let dp = button(ui, ("hub+", *key), Rect::from_min_size(pos2(c.x + 31.0, y - 7.0), vec2(17.0, 15.0)), "+", CREAM, INK, mono(11.0)).clicked();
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
fn middle_panel(ui: &mut Ui, p: &Painter, params: &EuclidParams, setter: &ParamSetter, view: &mut View, step: i64, r: Rect) {
    card(p, r, CARD, CornerRadius { nw: 14, ne: 5, sw: 5, se: 14 }, INK);
    let t = view.sel;
    let tp = &params.tracks[t];
    for (i, (tab, label)) in [(Tab::Track, "TRACK"), (Tab::Velocity, "VELOCITY"), (Tab::Sends, "SENDS")].iter().enumerate() {
        if small_button(ui, ("tab", i), Rect::from_min_size(r.min + vec2(10.0 + i as f32 * 72.0, 8.0), vec2(68.0, 22.0)), label, view.tab == *tab).clicked() {
            view.tab = *tab;
        }
    }
    let name = VOICE_NAMES[t];
    if small_button(ui, "clear", Rect::from_min_size(pos2(r.right() - 180.0, r.top() + 8.0), vec2(52.0, 22.0)), "CLEAR", false).on_hover_text(format!("Empty the {name} pattern")).clicked() {
        set_shape(params, setter, t, 0, tp.steps.value(), 0);
        params.extras.write().tracks[t].vel.clear();
    }
    if small_button(ui, "save", Rect::from_min_size(pos2(r.right() - 124.0, r.top() + 8.0), vec2(50.0, 22.0)), "SAVE", false).on_hover_text(format!("Save the {name} pattern to your library")).clicked() {
        let msg = match patterns::library_dir() {
            Some(dir) => {
                let (hits, edited) = pattern(params, t);
                let label = if edited { "edited".to_string() } else { format!("E({},{})", tp.pulses.value(), tp.steps.value()) };
                let pat = SavedPattern {
                    name: format!("{} · {label}", patterns::next_name(&dir, name)),
                    from: name.into(),
                    pulses: tp.pulses.value(),
                    steps: tp.steps.value(),
                    rotate: tp.rotate.value(),
                    custom: edited.then_some(hits),
                    vel: params.extras.read().tracks[t].vel_full(),
                };
                match patterns::save(&dir, &pat) {
                    Ok(_) => "Saved to your pattern library".to_string(),
                    Err(e) => e,
                }
            }
            None => "Can't find your Documents folder".into(),
        };
        view.flash = Some((msg, Instant::now() + Duration::from_millis(1800)));
        if view.load_open {
            view.library = patterns::library_dir().map(|d| patterns::list(&d)).unwrap_or_default();
        }
    }
    if small_button(ui, "load", Rect::from_min_size(pos2(r.right() - 68.0, r.top() + 8.0), vec2(58.0, 22.0)), "LOAD ▾", view.load_open).on_hover_text(format!("Load a saved pattern onto {name}")).clicked() {
        view.load_open = !view.load_open;
        if view.load_open {
            view.library = patterns::library_dir().map(|d| patterns::list(&d)).unwrap_or_default();
        }
    }

    let x0 = r.left() + 14.0;
    let top = r.top() + 40.0;
    let cw = (r.width() - 28.0 - 18.0) / 2.0;
    let cell = |c: usize, row: usize| Rect::from_min_size(pos2(x0 + c as f32 * (cw + 18.0), top + row as f32 * 57.0), vec2(cw, 48.0));
    let (pu, st, ro) = (tp.pulses.value(), tp.steps.value().max(1), tp.rotate.value());
    match view.tab {
        Tab::Track => {
            let mut int_slider = |key: &str, r: Rect, label: &str, text: String, hint: &str, v: i32, lo: i32, hi: i32| -> Option<i32> {
                let frac = if hi > lo { (v - lo) as f32 / (hi - lo) as f32 } else { 0.0 };
                let g = slider(ui, (key, t), r, label, &text, hint, frac, false, None);
                g.new.map(|f| lo + (f * (hi - lo) as f32).round() as i32).filter(|n| *n != v)
            };
            if let Some(n) = int_slider("hits", cell(0, 0), "HITS", format!("{pu} of {st}"), "How many drum hits per cycle", pu, 0, st) {
                set_shape(params, setter, t, n, st, ro);
            }
            if let Some(n) = int_slider("steps", cell(1, 0), "STEPS", format!("{st}"), "Cycle length; uneven lengths drift", st, 1, 32) {
                set_shape(params, setter, t, pu.min(n), n, ro.min(n - 1));
            }
            if let Some(n) = int_slider("rot", cell(0, 1), "ROTATE", format!("{ro} steps"), "Shifts the pattern later in time", ro, 0, st - 1) {
                set_shape(params, setter, t, pu, st, n);
            }
            param_slider(ui, setter, &tp.level, ("lvl", t), cell(1, 1), "VOLUME", &pct(tp.level.value()), "Loudness of this track", false, None);
            param_slider(ui, setter, &tp.tune, ("tune", t), cell(0, 2), "PITCH", &format!("{:+.0} semitones", tp.tune.value()), "Tune up or down", false, None);
            param_slider(ui, setter, &tp.decay, ("dec", t), cell(1, 2), "LENGTH", &pct(tp.decay.value()), "How long each hit rings out", false, None);
        }
        Tab::Velocity => {
            let (pat, _) = pattern(params, t);
            let vel = params.extras.read().tracks[t].vel_full();
            let n = st as usize;
            let lane = Rect::from_min_size(pos2(x0, top + 4.0), vec2(r.width() - 28.0, 132.0));
            p.rect_filled(lane, CornerRadius::same(6), Color32::from_rgb(0xd9, 0xc9, 0xa3));
            for f in [0.25f32, 0.5, 0.75] {
                let y = lane.top() + lane.height() * (1.0 - f);
                p.line_segment([pos2(lane.left(), y), pos2(lane.right(), y)], Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0x1c, 0x17, 0x12, 30)));
            }
            let bw = (lane.width() - 3.0 * (n as f32 - 1.0)) / n as f32;
            let cur = if step >= 0 { Some(step.rem_euclid(n as i64) as usize) } else { None };
            for k in 0..n {
                let bx = lane.left() + k as f32 * (bw + 3.0);
                let col_r = Rect::from_min_size(pos2(bx, lane.top()), vec2(bw, lane.height()));
                let on = pat[k];
                let resp = ui.interact(col_r, Id::new(("vel", t, k)), Sense::click_and_drag());
                let resp = if on { resp.on_hover_text(format!("Step {}: velocity {}. Drag up or down", k + 1, (vel[k] * 127.0).round())) } else { resp.on_hover_text(format!("Step {} has no hit", k + 1)) };
                if on && (resp.dragged() || resp.clicked()) {
                    if let Some(pos) = resp.interact_pointer_pos() {
                        set_vel(params, t, k, (lane.bottom() - 4.0 - pos.y) / (lane.height() - 8.0));
                    }
                }
                let bh = if on { ((lane.height() - 8.0) * vel[k]).max(4.0) } else { 4.0 };
                let bar = Rect::from_min_size(pos2(bx, lane.bottom() - 4.0 - bh), vec2(bw, bh));
                let rad = CornerRadius { nw: 3, ne: 3, sw: 1, se: 1 };
                p.rect_filled(bar, rad, if on { COLORS[t] } else { Color32::from_rgba_unmultiplied(0x1c, 0x17, 0x12, 38) });
                if on {
                    p.rect_stroke(bar, rad, Stroke::new(1.5_f32, INK), StrokeKind::Inside);
                }
                if cur == Some(k) {
                    p.rect_filled(Rect::from_min_size(pos2(bx, lane.bottom() + 2.0), vec2(bw, 3.0)), CornerRadius::same(1), INK);
                }
            }
            p.text(pos2(x0, top + 150.0), Align2::LEFT_CENTER, "Drag a bar to set how hard each hit plays (or drag a lit pad).", sans(11.5), BROWN);
        }
        Tab::Sends => {
            let pan = tp.pan.value();
            let pan_text = if pan.abs() < 0.01 { "centre".to_string() } else if pan < 0.0 { format!("{:.0}% left", -pan * 100.0) } else { format!("{:.0}% right", pan * 100.0) };
            param_slider(ui, setter, &tp.pan, ("pan", t), Rect::from_min_size(pos2(x0, top), vec2(r.width() - 28.0, 34.0)), "PAN", &pan_text, "", false, None);
            for f in 0..NUM_FX {
                let c = Rect::from_min_size(pos2(x0 + (f % 2) as f32 * (cw + 18.0), top + 42.0 + (f / 2) as f32 * 44.0), vec2(cw, 34.0));
                let s = tp.send(f);
                param_slider(ui, setter, s, ("send", f, t), c, &format!("→ {}", FX_NAMES[f].to_uppercase()), &pct(s.value()), "", false, Some(FX_COLORS[f]));
            }
            if small_button(ui, "gofx", Rect::from_min_size(pos2(x0 + cw + 18.0, top + 130.0), vec2(cw, 24.0)), "OPEN EFFECTS ▸", view.effects).on_hover_text("Show the effect returns on the right").clicked() {
                view.effects = true;
            }
        }
    }
}

fn load_popup(ui: &mut Ui, params: &EuclidParams, setter: &ParamSetter, view: &mut View, r: Rect) {
    let p = ui.painter().clone();
    let _ = ui.interact(r, Id::new("load-bg"), Sense::click());
    card(&p, r, CREAM, CornerRadius::same(8), INK);
    let t = view.sel;
    p.text(r.left_top() + vec2(12.0, 15.0), Align2::LEFT_CENTER, format!("LOAD ONTO {}", VOICE_NAMES[t].to_uppercase()), mono(10.5), INK);
    if button(ui, "lp-x", Rect::from_min_size(pos2(r.right() - 30.0, r.top() + 5.0), vec2(22.0, 20.0)), "×", CREAM, INK, mono(13.0)).on_hover_text("Close").clicked() {
        view.load_open = false;
        return;
    }
    if view.library.is_empty() {
        p.text(r.left_top() + vec2(12.0, 48.0), Align2::LEFT_CENTER, "Nothing saved yet.", sans(13.0), BROWN);
        p.text(r.left_top() + vec2(12.0, 66.0), Align2::LEFT_CENTER, "Press SAVE to keep a pattern here.", sans(12.0), BROWN);
        return;
    }
    let mut load: Option<SavedPattern> = None;
    let mut delete: Option<usize> = None;
    for (i, (_, pat)) in view.library.iter().take(7).enumerate() {
        let y = r.top() + 30.0 + i as f32 * 21.0;
        let row = Rect::from_min_size(pos2(r.left() + 8.0, y), vec2(r.width() - 42.0, 19.0));
        let resp = ui.interact(row, Id::new(("lp", i)), Sense::click()).on_hover_text("Load this pattern");
        if resp.hovered() {
            p.rect_filled(row, CornerRadius::same(4), CARD_SEL);
        }
        let name = if pat.name.chars().count() > 30 { format!("{}…", pat.name.chars().take(29).collect::<String>()) } else { pat.name.clone() };
        p.text(row.left_center() + vec2(6.0, 0.0), Align2::LEFT_CENTER, name, sans(12.0), INK);
        if resp.clicked() {
            load = Some(pat.clone());
        }
        if button(ui, ("lpdel", i), Rect::from_min_size(pos2(r.right() - 30.0, y), vec2(22.0, 19.0)), "×", CREAM, OXBLOOD, mono(12.0)).on_hover_text("Delete from library").clicked() {
            delete = Some(i);
        }
    }
    if let Some(i) = delete {
        let (path, _) = view.library.remove(i);
        let _ = std::fs::remove_file(path);
    }
    if let Some(pat) = load {
        set_shape(params, setter, t, pat.pulses, pat.steps, pat.rotate);
        let mut ex = params.extras.write();
        if let Some(hits) = pat.custom.filter(|h| h.len() == pat.steps as usize) {
            ex.tracks[t].custom = Some(CustomPattern { pulses: pat.pulses, steps: pat.steps, rotate: pat.rotate, hits });
        }
        ex.tracks[t].vel = pat.vel;
        view.load_open = false;
    }
}

#[allow(clippy::too_many_arguments)]
fn track_row(ui: &mut Ui, p: &Painter, params: &EuclidParams, shared: &Arc<Shared>, setter: &ParamSetter, view: &mut View, t: usize, step: i64, any_solo: bool, r: Rect) {
    let tp = &params.tracks[t];
    let col = COLORS[t];
    let is_sel = view.sel == t;
    let quiet = tp.mute.value() || (any_solo && !tp.solo.value());
    let rad = CornerRadius { nw: 12, ne: 5, sw: 4, se: 14 };
    card(p, r, if is_sel { CARD_SEL } else { CARD }, rad, if is_sel { col } else { Color32::from_rgba_unmultiplied(0x1c, 0x17, 0x12, 90) });
    p.rect_filled(Rect::from_min_size(r.min + vec2(2.0, 2.0), vec2(5.0, r.height() - 4.0)), CornerRadius { nw: 10, ne: 0, sw: 2, se: 0 }, col);

    let name_r = Rect::from_min_size(r.min + vec2(12.0, 5.0), vec2(r.width() - 130.0, 24.0));
    if ui.interact(name_r, Id::new(("name", t)), Sense::click()).on_hover_text("Select this track").clicked() {
        view.sel = t;
    }
    let gc = r.min + vec2(23.0, 17.0);
    p.circle_filled(gc, 11.0, col);
    p.circle_stroke(gc, 11.0, Stroke::new(1.8_f32, INK));
    glyph(p, gc, 12.0, t, INK, col);
    let name_end = p.text(gc + vec2(18.0, 1.0), Align2::LEFT_CENTER, format!("{} · {}", t + 1, VOICE_NAMES[t]), mono(12.5), INK);
    let use_sample = params.extras.read().tracks[t].use_sample;
    let src = if use_sample { shared.samples.get(t).map(|s| s.name.clone()).unwrap_or_else(|| "sample missing".into()) } else { "built-in".into() };
    let src = if src.chars().count() > 14 { format!("{}…", src.chars().take(13).collect::<String>()) } else { src };
    let src_end = p.text(name_end.right_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, format!("· {src}"), sans(11.5), BROWN);
    let (pat, edited) = pattern(params, t);
    if edited {
        let tag = Rect::from_min_size(pos2(src_end.right() + 8.0, gc.y - 8.0), vec2(50.0, 16.0));
        p.rect_filled(tag, CornerRadius::same(3), OXBLOOD);
        p.text(tag.center(), Align2::CENTER_CENTER, "EDITED", mono(9.0), CREAM);
    }

    // pads, filled to their velocity; click to add/delete, drag a lit pad for velocity
    let vel = params.extras.read().tracks[t].vel_full();
    let n = pat.len();
    let avail = r.width() - 26.0;
    let groups = (n.saturating_sub(1) / 4) as f32;
    let w = ((avail - 3.0 * (n as f32 - 1.0) - 4.0 * groups) / n as f32).min(20.0);
    let cur = if step >= 0 { Some(step.rem_euclid(n as i64) as usize) } else { None };
    let mut x = r.left() + 14.0;
    for (k, &on) in pat.iter().enumerate() {
        let pr = Rect::from_min_size(pos2(x, r.top() + 36.0), vec2(w, 24.0));
        let resp = ui.interact(pr, Id::new(("pad", t, k)), Sense::click_and_drag());
        let resp = if on { resp.on_hover_text(format!("Step {}: click to delete, drag up/down for velocity ({})", k + 1, (vel[k] * 127.0).round())) } else { resp.on_hover_text(format!("Step {}: click to add a hit", k + 1)) };
        let now = cur == Some(k);
        let pr2 = if now { pr.translate(vec2(0.0, -2.0)) } else { pr };
        let prad = if k % 2 == 0 { CornerRadius { nw: 2, ne: 6, sw: 6, se: 2 } } else { CornerRadius { nw: 6, ne: 2, sw: 2, se: 6 } };
        p.rect_filled(pr2, prad, if on { col.gamma_multiply(0.35) } else if resp.hovered() { PAD_OFF.gamma_multiply(0.9) } else { PAD_OFF });
        if on {
            let vh = (22.0 * vel[k]).max(3.0);
            let fill = Rect::from_min_max(pos2(pr2.left() + 1.0, pr2.bottom() - 1.0 - vh), pr2.max - vec2(1.0, 1.0));
            p.rect_filled(fill, CornerRadius { nw: 1, ne: 1, sw: prad.sw.saturating_sub(1), se: prad.se.saturating_sub(1) }, col);
        }
        p.rect_stroke(pr2, prad, Stroke::new(if now { 2.5_f32 } else { 1.5 }, if now { INK } else { Color32::from_rgba_unmultiplied(0x1c, 0x17, 0x12, 150) }), StrokeKind::Inside);
        if resp.drag_started() && on {
            if let Some(pos) = resp.interact_pointer_pos() {
                view.pad_drag = Some((t, k, vel[k], pos.y));
            }
        }
        if resp.dragged() {
            if let (Some((dt, dk, v0, y0)), Some(pos)) = (view.pad_drag, resp.interact_pointer_pos()) {
                if dt == t && dk == k {
                    set_vel(params, t, k, v0 + (y0 - pos.y) / 60.0);
                }
            }
        }
        if resp.drag_stopped() {
            view.pad_drag = None;
        }
        if resp.clicked() {
            view.sel = t;
            toggle_step(params, setter, t, k);
        }
        x += w + 3.0 + if k % 4 == 3 { 4.0 } else { 0.0 };
    }
    if quiet {
        p.rect_filled(r.shrink(2.0), rad, Color32::from_rgba_unmultiplied(0xe6, 0xd6, 0xb2, 165));
    }

    let sends: Vec<(usize, f32)> = (0..NUM_FX).map(|f| (f, tp.send(f).value())).filter(|(_, v)| *v > 0.0).collect();
    let tip = if sends.is_empty() {
        "Send this track to the effects".to_string()
    } else {
        format!("Sends: {}", sends.iter().map(|(f, v)| format!("{} {}", FX_NAMES[*f].to_lowercase(), pct(*v))).collect::<Vec<_>>().join(", "))
    };
    if small_button(ui, ("fx", t), Rect::from_min_size(pos2(r.right() - 106.0, r.top() + 6.0), vec2(32.0, 22.0)), "FX", !sends.is_empty()).on_hover_text(tip).clicked() {
        view.sel = t;
        view.tab = Tab::Sends;
    }
    let muted = tp.mute.value();
    if button(ui, ("mute", t), Rect::from_min_size(pos2(r.right() - 70.0, r.top() + 6.0), vec2(28.0, 22.0)), "M", if muted { OXBLOOD } else { CREAM }, if muted { CREAM } else { INK }, mono(11.0)).on_hover_text("Mute").clicked() {
        set_bool(setter, &tp.mute, !muted);
    }
    let solo = tp.solo.value();
    if small_button(ui, ("solo", t), Rect::from_min_size(pos2(r.right() - 38.0, r.top() + 6.0), vec2(28.0, 22.0)), "S", solo).on_hover_text("Solo").clicked() {
        set_bool(setter, &tp.solo, !solo);
    }
}

fn effects(ui: &mut Ui, p: &Painter, params: &EuclidParams, setter: &ParamSetter, area: Rect) {
    let fx = &params.fx;
    for f in 0..NUM_FX {
        let r = Rect::from_min_size(area.min + vec2(0.0, f as f32 * 119.0), vec2(area.width(), 111.0));
        let col = FX_COLORS[f];
        let on = fx.on(f);
        card(p, r, CARD, CornerRadius { nw: 12, ne: 5, sw: 4, se: 14 }, INK);
        p.rect_filled(Rect::from_min_size(r.min + vec2(2.0, 2.0), vec2(5.0, r.height() - 4.0)), CornerRadius { nw: 10, ne: 0, sw: 2, se: 0 }, col);
        p.text(r.left_top() + vec2(16.0, 16.0), Align2::LEFT_CENTER, FX_NAMES[f].to_uppercase(), arcturia(16.0), if on { OXBLOOD } else { BROWN });
        let on_param = [&fx.delay_on, &fx.reverb_on, &fx.flanger_on, &fx.chorus_on, &fx.filter_on][f];
        if button(ui, ("on", f), Rect::from_min_size(pos2(r.right() - 58.0, r.top() + 6.0), vec2(48.0, 22.0)), if on { "ON" } else { "OFF" }, if on { GREEN } else { CREAM }, INK, mono(10.5))
            .on_hover_text(if on { "Turn this effect off" } else { "Turn this effect on" })
            .clicked()
        {
            set_bool(setter, on_param, !on);
        }
        let users: Vec<String> = (0..NUM_TRACKS)
            .filter_map(|t| {
                let v = params.tracks[t].send(f).value();
                (v > 0.0).then(|| format!("{} {}", VOICE_NAMES[t], pct(v)))
            })
            .collect();
        let mut u = if users.is_empty() { "No track sends here yet".to_string() } else { format!("From: {}", users.join(", ")) };
        if u.chars().count() > 50 {
            u = format!("{}…", u.chars().take(49).collect::<String>());
        }
        p.text(pos2(r.right() - 66.0, r.top() + 17.0), Align2::RIGHT_CENTER, u, sans(11.0), BROWN);

        let x0 = r.left() + 16.0;
        let cw = (r.width() - 32.0 - 24.0) / 3.0;
        let row1 = r.top() + 34.0;
        let row2 = r.top() + 72.0;
        let cell = |c: usize, y: f32| Rect::from_min_size(pos2(x0 + c as f32 * (cw + 12.0), y), vec2(cw, 34.0));
        let acc = Some(col);
        let cycle_btn = |ui: &mut Ui, id: &str, c: usize, y: f32, label: &str, value: &str, tip: &str| -> bool {
            p.text(cell(c, y).left_top(), Align2::LEFT_TOP, label, mono(11.0), INK);
            button(ui, (id, f), Rect::from_min_size(pos2(x0 + c as f32 * (cw + 12.0), y + 14.0), vec2(cw, 20.0)), &format!("{value} ▸"), CREAM, INK, mono(10.5)).on_hover_text(tip).clicked()
        };
        match f {
            0 => {
                if cycle_btn(ui, "dtime", 0, row1, "TIME", enum_name(&fx.delay_time), "Echo spacing, synced to the tempo") {
                    cycle_enum(setter, &fx.delay_time);
                }
                param_slider(ui, setter, &fx.delay_fb, "dfb", cell(1, row1), "FEEDBACK", &pct(fx.delay_fb.value()), "", false, acc);
                param_slider(ui, setter, &fx.delay_tone, "dtone", cell(2, row1), "TONE", &pct(fx.delay_tone.value()), "", false, acc);
                param_slider(ui, setter, &fx.delay_ret, "dret", cell(0, row2), "RETURN LEVEL", &pct(fx.delay_ret.value()), "", false, acc);
            }
            1 => {
                param_slider(ui, setter, &fx.reverb_size, "rsize", cell(0, row1), "SIZE", &pct(fx.reverb_size.value()), "", false, acc);
                param_slider(ui, setter, &fx.reverb_damp, "rdamp", cell(1, row1), "DAMPING", &pct(fx.reverb_damp.value()), "", false, acc);
                param_slider(ui, setter, &fx.reverb_ret, "rret", cell(2, row1), "RETURN LEVEL", &pct(fx.reverb_ret.value()), "", false, acc);
            }
            2 => {
                param_slider(ui, setter, &fx.flanger_rate, "frate", cell(0, row1), "RATE", &format!("{:.2} Hz", fx.flanger_hz()), "", false, acc);
                param_slider(ui, setter, &fx.flanger_depth, "fdepth", cell(1, row1), "DEPTH", &pct(fx.flanger_depth.value()), "", false, acc);
                param_slider(ui, setter, &fx.flanger_fb, "ffb", cell(2, row1), "FEEDBACK", &pct(fx.flanger_fb.value()), "", false, acc);
                param_slider(ui, setter, &fx.flanger_ret, "fret", cell(0, row2), "RETURN LEVEL", &pct(fx.flanger_ret.value()), "", false, acc);
            }
            3 => {
                param_slider(ui, setter, &fx.chorus_rate, "crate", cell(0, row1), "RATE", &format!("{:.2} Hz", fx.chorus_hz()), "", false, acc);
                param_slider(ui, setter, &fx.chorus_depth, "cdepth", cell(1, row1), "DEPTH", &pct(fx.chorus_depth.value()), "", false, acc);
                param_slider(ui, setter, &fx.chorus_ret, "cret", cell(2, row1), "RETURN LEVEL", &pct(fx.chorus_ret.value()), "", false, acc);
            }
            _ => {
                if cycle_btn(ui, "ftype", 0, row1, "TYPE", enum_name(&fx.filter_type), "Which frequencies the filter lets through") {
                    cycle_enum(setter, &fx.filter_type);
                }
                param_slider(ui, setter, &fx.filter_cut, "fcut", cell(1, row1), "CUTOFF", &format!("{:.0} Hz", fx.cutoff_hz()), "", false, acc);
                param_slider(ui, setter, &fx.filter_res, "fres", cell(2, row1), "RESONANCE", &pct(fx.filter_res.value()), "", false, acc);
                if cycle_btn(ui, "flrate", 0, row2, "LFO SPEED", enum_name(&fx.filter_lrate), "How fast the filter sweeps, synced to the tempo") {
                    cycle_enum(setter, &fx.filter_lrate);
                }
                param_slider(ui, setter, &fx.filter_depth, "fdep", cell(1, row2), "LFO DEPTH", &pct(fx.filter_depth.value()), "", false, acc);
                param_slider(ui, setter, &fx.filter_ret, "flret", cell(2, row2), "RETURN", &pct(fx.filter_ret.value()), "", false, acc);
            }
        }
    }
}
