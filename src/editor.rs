//! The plugin window: the Observatory look, ported from the approved web test
//! app. Everything is laid out on a 1160 x 720 design grid and scaled to the
//! window, which can be resized from its corner (it opens at 80%).

use crate::patterns::{self, SavedPattern};
use crate::project::{self, ChainEntry, Project, Rng, Scene, SwitchMode, TrackPat, MAX_CHAIN, MAX_SCENES};
use crate::voices::VOICE_NAMES;
use crate::{act, action_code, hold_throw, rebuild_note_map, EuclidParams, Rate, Shared, HOLD_FILL, HOLD_STUTTER, NUM_FX, NUM_TRACKS, STUTTER_BEATS};
use nih_plug::prelude::*;
use nih_plug_egui::egui::{
    self, pos2, text::LayoutJob, vec2, Align2, Color32, ColorImage, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Id, Painter, Pos2, Rect, Response,
    Sense, Shape, Stroke, StrokeKind, TextFormat, TextureHandle, TextureOptions, Ui,
};
use nih_plug_egui::resizable_window::ResizableWindow;
use nih_plug_egui::{create_egui_editor, EguiState};
use parking_lot::Mutex;
use std::collections::BTreeSet;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const W: f32 = 1160.0;
pub const H: f32 = 720.0;

/// Opens at 80% so it fits a 13-inch screen next to Live; drag the corner to resize.
pub fn default_state() -> Arc<EguiState> {
    EguiState::from_size(928, 576)
}

// ---------- the Observatory palette ----------
const T_: Color32 = Color32::from_rgb(0xec, 0xe6, 0xd4);
const M_: Color32 = Color32::from_rgb(0xa9, 0xa4, 0x8f);
const G_: Color32 = Color32::from_rgb(0xe0, 0xb8, 0x64);
const DARK: Color32 = Color32::from_rgb(0x0a, 0x0d, 0x24);
const RED: Color32 = Color32::from_rgb(0xe0, 0x68, 0x5a);
const MINT: Color32 = Color32::from_rgb(0x7f, 0xd3, 0xa0);
const CREAMY: Color32 = Color32::from_rgb(0xff, 0xf6, 0xd8);
const fn ga(a: u8) -> Color32 {
    Color32::from_rgba_premultiplied((0xe0 as u32 * a as u32 / 255) as u8, (0xb8 as u32 * a as u32 / 255) as u8, (0x64 as u32 * a as u32 / 255) as u8, a)
}
const LINE: Color32 = ga(77);
const HAIR: Color32 = ga(41);
fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}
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
const FX_COL: [Color32; NUM_FX] = [
    Color32::from_rgb(0xe0, 0xa5, 0x2e),
    Color32::from_rgb(0x4a, 0x63, 0xc4),
    Color32::from_rgb(0xb8, 0x33, 0x6a),
    Color32::from_rgb(0x2f, 0x9c, 0x96),
    Color32::from_rgb(0x5e, 0x9e, 0x3f),
    Color32::from_rgb(0x9b, 0x4f, 0xd0),
];
const FX_SHORT: [&str; NUM_FX] = ["DLY", "REV", "FLN", "CHO", "FLT", "GRN"];
const FX_FULL: [&str; NUM_FX] = ["DELAY", "REVERB", "FLANGER", "CHORUS", "LFO FILTER", "GRANULIZER"];
const RATES: [Rate; 5] = [Rate::Sixteenth, Rate::Eighth, Rate::ThirtySecond, Rate::EighthTriplet, Rate::SixteenthTriplet];
const RATE_NAMES: [&str; 5] = ["1/16", "1/8", "1/32", "1/8T", "1/16T"];

#[derive(Clone, Copy, PartialEq)]
enum Fnt {
    Sans,
    Bold,
    Mono,
    Arc,
}

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Track,
    Steps,
    Song,
}
#[derive(PartialEq, Clone, Copy)]
enum Lane {
    Vel,
    Prob,
    Rat,
}

pub struct View {
    proj: Project,
    sel: usize,
    tab: Tab,
    lane: Lane,
    effects: bool,
    fx_sel: usize,
    page: usize,
    proj_open: bool,
    load_open: bool,
    learn: Option<String>,
    flash: Option<(String, Instant)>,
    undo: Vec<(usize, Scene)>,
    clip: Option<Scene>,
    mute_save: Option<[bool; NUM_TRACKS]>,
    tempo_edit: Option<String>,
    rename_edit: Option<String>,
    projects: Vec<(String, PathBuf)>,
    library: Vec<(PathBuf, SavedPattern)>,
    keys_down: BTreeSet<String>,
    rng: Rng,
    cameo: Option<TextureHandle>,
    loaded: Arc<Mutex<Vec<(usize, String)>>>,
    del_confirm: Option<(usize, Instant)>,
    last_disk_save: Instant,
    saved_snapshot: String,
    gui_holds: u64,
    pad: Pad,
    ed: Ed,
    broken: bool,
    init: bool,
}

impl Default for View {
    fn default() -> Self {
        View {
            proj: Project::default(),
            sel: 0,
            tab: Tab::Track,
            lane: Lane::Vel,
            effects: false,
            fx_sel: 0,
            page: 0,
            proj_open: false,
            load_open: false,
            learn: None,
            flash: None,
            undo: vec![],
            clip: None,
            mute_save: None,
            tempo_edit: None,
            rename_edit: None,
            projects: vec![],
            library: vec![],
            keys_down: BTreeSet::new(),
            rng: Rng(0xA5A5_1234),
            cameo: None,
            loaded: Arc::new(Mutex::new(vec![])),
            del_confirm: None,
            last_disk_save: Instant::now(),
            saved_snapshot: String::new(),
            gui_holds: 0,
            pad: Pad::default(),
            ed: Ed::default(),
            broken: false,
            init: false,
        }
    }
}

impl View {
    fn flash(&mut self, s: impl Into<String>) {
        self.flash = Some((s.into(), Instant::now() + Duration::from_millis(2200)));
    }
    fn push_undo(&mut self) {
        let cur = self.proj.cur;
        self.undo.push((cur, *self.proj.scene()));
        if self.undo.len() > 40 {
            self.undo.remove(0);
        }
    }
    fn tp(&mut self, t: usize) -> &mut TrackPat {
        &mut self.proj.scene_mut().tracks[t]
    }
}

/// The parts of the plugin every drawing function needs.
pub struct C<'a> {
    params: &'a EuclidParams,
    shared: &'a Arc<Shared>,
    setter: &'a ParamSetter<'a>,
}

pub fn create(params: Arc<EuclidParams>, shared: Arc<Shared>) -> Option<Box<dyn Editor>> {
    create_egui_editor(
        params.editor_state.clone(),
        View::default(),
        |ctx, view| {
            let mut fonts = FontDefinitions::default();
            for (name, bytes) in [
                ("arcturia", &include_bytes!("../assets/ArcturiaHyperspace.ttf")[..]),
                ("inter", &include_bytes!("../assets/fonts/Inter-Medium.ttf")[..]),
                ("inter-semi", &include_bytes!("../assets/fonts/Inter-SemiBold.ttf")[..]),
                ("jbmono", &include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf")[..]),
            ] {
                fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
                fonts.families.insert(FontFamily::Name(name.into()), vec![name.into(), "inter".into()]);
            }
            fonts.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "inter".into());
            fonts.families.get_mut(&FontFamily::Monospace).unwrap().insert(0, "jbmono".into());
            ctx.set_fonts(fonts);
            let mut vis = egui::Visuals::dark();
            vis.window_fill = DARK;
            vis.panel_fill = Color32::from_rgb(0x07, 0x09, 0x1c);
            vis.window_stroke = Stroke::new(1.0_f32, LINE);
            vis.override_text_color = Some(T_);
            vis.extreme_bg_color = DARK;
            vis.selection.bg_fill = ga(90);
            vis.window_corner_radius = CornerRadius::same(11);
            ctx.set_visuals(vis);
            if let Ok(img) = image::load_from_memory(include_bytes!("../assets/cameo.png")) {
                let img = img.to_rgba8();
                let ci = ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                view.cameo = Some(ctx.load_texture("cameo", ci, TextureOptions::LINEAR));
            }
        },
        move |ctx, setter, view| {
            let c = C { params: &params, shared: &shared, setter };
            if !view.init {
                view.proj = params.project.read().clone();
                view.saved_snapshot = serde_json::to_string(&view.proj).unwrap_or_default();
                view.init = true;
            } else {
                // pick up the project as stored (Live may have loaded a set)
                if let Some(p) = params.project.try_read() {
                    if p.name != view.proj.name && !view.proj_open {
                        view.proj = p.clone();
                    }
                }
            }
            let before = view.proj.clone();
            let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ResizableWindow::new("euclid-resize").min_size(vec2(W * 0.6, H * 0.6)).show(ctx, &params.editor_state, |ui| {
                    if view.broken {
                        ui.label("Euclid Eight hit a problem drawing its window. Close and reopen it; the sound keeps playing.");
                        return;
                    }
                    frame(ui, &c, view);
                });
            }))
            .is_ok();
            if !ok {
                view.broken = true;
            }
            // write the project back only when it changed (keeps the audio thread's reads short)
            if view.proj != before {
                let keys_changed = view.proj.keys != before.keys;
                *params.project.write() = view.proj.clone();
                if keys_changed {
                    rebuild_note_map(&view.proj, &shared);
                }
            }
            if shared.playing.load(Ordering::Relaxed) || view.gui_holds != 0 || view.flash.is_some() || view.pad.busy || (view.ed.open && (view.ed.drag.is_some() || shared.ed_pos.load(Ordering::Relaxed) >= 0.0)) {
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(Duration::from_millis(80));
            }
        },
    )
}

// ================= drawing helpers on the 1160 x 720 design grid =================
pub struct Gx<'u> {
    ui: &'u mut Ui,
    p: Painter,
    s: f32,
    o: Pos2,
}

impl<'u> Gx<'u> {
    fn pt(&self, x: f32, y: f32) -> Pos2 {
        self.o + vec2(x * self.s, y * self.s)
    }
    fn rc(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.pt(x, y), vec2(w * self.s, h * self.s))
    }
    fn inv(&self, p: Pos2) -> (f32, f32) {
        ((p.x - self.o.x) / self.s, (p.y - self.o.y) / self.s)
    }
    fn pointer(&self) -> Option<(f32, f32)> {
        self.ui.ctx().pointer_latest_pos().map(|p| self.inv(p))
    }
    fn rad(&self, r: f32) -> CornerRadius {
        CornerRadius::same((r * self.s).round().clamp(0.0, 255.0) as u8)
    }
    fn fill_rr(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Color32) {
        self.p.rect_filled(self.rc(x, y, w, h), self.rad(r), c);
    }
    fn stroke_rr(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Color32, wd: f32) {
        self.p.rect_stroke(self.rc(x, y, w, h), self.rad(r), Stroke::new(wd * self.s.max(0.75), c), StrokeKind::Inside);
    }
    fn circle(&self, x: f32, y: f32, r: f32, fill: Option<Color32>, stroke: Option<(Color32, f32)>) {
        let c = self.pt(x, y);
        if let Some(f) = fill {
            self.p.circle_filled(c, r * self.s, f);
        }
        if let Some((sc, w)) = stroke {
            self.p.circle_stroke(c, r * self.s, Stroke::new(w * self.s.max(0.75), sc));
        }
    }
    fn line(&self, x1: f32, y1: f32, x2: f32, y2: f32, c: Color32, w: f32) {
        self.p.line_segment([self.pt(x1, y1), self.pt(x2, y2)], Stroke::new(w * self.s.max(0.75), c));
    }
    fn rule(&self, x1: f32, y: f32, x2: f32, c: Color32) {
        self.p.rect_filled(Rect::from_min_max(self.pt(x1, y), self.pt(x2, y) + vec2(0.0, self.s.max(1.0))), CornerRadius::ZERO, c);
    }
    fn poly(&self, pts: &[(f32, f32)], c: Color32, w: f32, closed: bool) {
        let v: Vec<Pos2> = pts.iter().map(|&(x, y)| self.pt(x, y)).collect();
        let st = Stroke::new(w * self.s.max(0.75), c);
        self.p.add(if closed { Shape::closed_line(v, st) } else { Shape::line(v, st) });
    }
    fn arc(&self, x: f32, y: f32, r: f32, a0: f32, a1: f32, c: Color32, w: f32) {
        let n = (((a1 - a0).abs() / TAU) * 48.0).ceil().max(2.0) as usize;
        let pts: Vec<(f32, f32)> = (0..=n).map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / n as f32;
            (x + a.cos() * r, y + a.sin() * r)
        }).collect();
        self.poly(&pts, c, w, false);
    }
    fn font(&self, f: Fnt, size: f32) -> FontId {
        let fam = match f {
            Fnt::Sans => "inter",
            Fnt::Bold => "inter-semi",
            Fnt::Mono => "jbmono",
            Fnt::Arc => "arcturia",
        };
        FontId::new(size * self.s, FontFamily::Name(fam.into()))
    }
    /// Text at (x, y) with `align` (y is the middle line). Returns its width in design units.
    fn text(&self, s: &str, x: f32, y: f32, f: Fnt, size: f32, c: Color32, align: Align2, ls: f32) -> f32 {
        let mut job = LayoutJob::default();
        job.append(s, 0.0, TextFormat { font_id: self.font(f, size), color: c, extra_letter_spacing: ls * self.s, ..Default::default() });
        let galley = self.p.layout_job(job);
        let sz = galley.size();
        let anchor = self.pt(x, y);
        let pos = pos2(
            match align.x() {
                egui::Align::Min => anchor.x,
                egui::Align::Center => anchor.x - sz.x / 2.0,
                egui::Align::Max => anchor.x - sz.x,
            },
            anchor.y - sz.y / 2.0,
        );
        self.p.galley(pos, galley, c);
        sz.x / self.s
    }
    /// Small spaced capitals, the Observatory's labels.
    fn cap(&self, s: &str, x: f32, y: f32, c: Color32, align: Align2, size: f32) -> f32 {
        self.text(&s.to_uppercase(), x, y, Fnt::Bold, size, c, align, size * 0.18)
    }
    fn hit(&mut self, id: impl std::hash::Hash, x: f32, y: f32, w: f32, h: f32) -> Response {
        let r = self.rc(x, y, w, h);
        self.ui.interact(r, Id::new(id), Sense::click_and_drag())
    }
}

const L: Align2 = Align2::LEFT_CENTER;
const CT: Align2 = Align2::CENTER_CENTER;
const R: Align2 = Align2::RIGHT_CENTER;

#[derive(Default, Clone, Copy)]
struct PillOpt<'a> {
    col: Option<Color32>,
    solid: bool,
    dis: bool,
    size: f32,
    tip: &'a str,
}

/// An outlined pill button, gold when on.
fn pill(g: &mut Gx, id: impl std::hash::Hash, x: f32, y: f32, w: f32, h: f32, label: &str, on: bool, o: PillOpt) -> Response {
    let mut resp = g.hit(id, x, y, w, h);
    if !o.tip.is_empty() {
        resp = resp.on_hover_text(o.tip);
    }
    let rad = (h / 2.0).min(14.0);
    let col = o.col.unwrap_or(G_);
    let hv = resp.hovered() && !o.dis;
    if o.solid {
        g.fill_rr(x, y, w, h, rad, if hv { Color32::from_rgb(0xf0, 0xcc, 0x80) } else { col });
    } else {
        if on {
            g.fill_rr(x, y, w, h, rad, alpha(col, 0.16));
        } else if hv {
            g.fill_rr(x, y, w, h, rad, ga(18));
        }
        g.stroke_rr(x, y, w, h, rad, if on { col } else { LINE }, 1.0);
    }
    let tc = if o.solid { Color32::from_rgb(0x14, 0x11, 0x0a) } else if o.dis { alpha(M_, 0.5) } else if on { col } else { T_ };
    g.text(label, x + w / 2.0, y + h / 2.0 + 0.5, Fnt::Sans, if o.size > 0.0 { o.size } else { 11.0 }, tc, CT, 0.3);
    if o.dis {
        return g.ui.interact(Rect::NOTHING, Id::new("dis"), Sense::hover());
    }
    resp
}

enum Slide {
    No,
    Set(f32),
    Reset,
    Begin(f32),
    End,
}

/// A hairline slider: label left, value right, a gold line and a small knob.
fn hline(g: &mut Gx, id: impl std::hash::Hash, x: f32, y: f32, w: f32, label: &str, val: &str, frac: f32, col: Color32, tip: &str) -> Slide {
    g.cap(label, x, y, M_, L, 10.0);
    g.text(val, x + w, y, Fnt::Mono, 11.0, T_, R, 0.0);
    let ly = y + 15.0;
    let kx = x + w * frac.clamp(0.0, 1.0);
    let mut resp = g.hit(id, x - 4.0, y + 5.0, w + 8.0, 20.0);
    if !tip.is_empty() {
        resp = resp.on_hover_text(tip);
    }
    g.rule(x, ly, x + w, LINE);
    g.fill_rr(x, ly - 1.0, kx - x, 3.0, 0.0, col);
    g.circle(kx, ly, 5.0, Some(DARK), Some((col, 1.2)));
    let at = |g: &Gx| resp.interact_pointer_pos().map(|p| ((g.inv(p).0 - x) / w).clamp(0.0, 1.0));
    if resp.double_clicked() {
        return Slide::Reset;
    }
    if resp.drag_started() || resp.is_pointer_button_down_on() && !resp.dragged() && resp.ctx.input(|i| i.pointer.any_pressed()) {
        if let Some(f) = at(g) {
            return Slide::Begin(f);
        }
    }
    if resp.dragged() {
        if let Some(f) = at(g) {
            return Slide::Set(f);
        }
    }
    if resp.drag_stopped() || resp.clicked() {
        return Slide::End;
    }
    Slide::No
}

/// A hairline slider bound to a plugin parameter (normalized position).
fn param_line<P: Param>(g: &mut Gx, c: &C, p: &P, id: &str, x: f32, y: f32, w: f32, label: &str, val: &str, col: Color32, tip: &str) {
    match hline(g, id, x, y, w, label, val, p.unmodulated_normalized_value(), col, tip) {
        Slide::Begin(f) => {
            c.setter.begin_set_parameter(p);
            c.setter.set_parameter_normalized(p, f);
        }
        Slide::Set(f) => c.setter.set_parameter_normalized(p, f),
        Slide::End => c.setter.end_set_parameter(p),
        Slide::Reset => {
            c.setter.begin_set_parameter(p);
            c.setter.set_parameter_normalized(p, p.default_normalized_value());
            c.setter.end_set_parameter(p);
        }
        Slide::No => {}
    }
}
fn set_bool(c: &C, p: &BoolParam, v: bool) {
    c.setter.begin_set_parameter(p);
    c.setter.set_parameter(p, v);
    c.setter.end_set_parameter(p);
}
fn cycle_enum<T: Enum + PartialEq + 'static>(c: &C, p: &EnumParam<T>) {
    let n = T::variants().len();
    let i = p.value().to_index();
    c.setter.begin_set_parameter(p);
    c.setter.set_parameter(p, T::from_index((i + 1) % n));
    c.setter.end_set_parameter(p);
}

/// Right-click a jam control: assign a key / MIDI note (right-click again to forget).
fn learnable(g: &mut Gx, v: &mut View, resp: &Response, id: &str, x: f32, y: f32, w: f32, h: f32) {
    let key = v.proj.keys.iter().find(|(_, c)| c.as_str() == id).map(|(k, _)| k.clone());
    if resp.secondary_clicked() {
        if let Some(k) = &key {
            v.proj.keys.remove(k);
            v.flash(format!("Forgot {} for {}", key_label(k), control_name(id)));
        } else {
            v.learn = Some(id.to_string());
        }
    }
    if v.learn.as_deref() == Some(id) {
        let r = g.rc(x - 4.0, y - 4.0, w + 8.0, h + 8.0);
        let pts = vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
        g.p.extend(Shape::dashed_line(&pts, Stroke::new(1.2_f32, G_), 4.0, 3.0));
    }
    if let Some(k) = key {
        let lab = key_label(&k);
        let bw = lab.len() as f32 * 5.6 + 8.0;
        g.fill_rr(x + w - bw + 4.0, y - 6.0, bw, 12.0, 6.0, G_);
        g.text(&lab, x + w - bw / 2.0 + 4.0, y, Fnt::Mono, 8.0, Color32::from_rgb(0x14, 0x11, 0x0a), CT, 0.0);
    }
}
const NOTE_NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
fn key_label(k: &str) -> String {
    if let Some(n) = k.strip_prefix("n:").and_then(|n| n.parse::<i32>().ok()) {
        format!("{}{}", NOTE_NAMES[(n % 12) as usize], n / 12 - 2)
    } else {
        k.trim_start_matches("k:").chars().take(5).collect()
    }
}
fn control_name(id: &str) -> String {
    let num = |p: &str| id.strip_prefix(p).and_then(|n| n.parse::<usize>().ok());
    match id {
        "play" => "Play / Stop".into(),
        "fill" => "Fill (hold)".into(),
        "stutter" => "Stutter (hold)".into(),
        "mutate" => "Mutate".into(),
        "suggest" => "Suggest".into(),
        "undo" => "Undo".into(),
        "song" => "Song mode".into(),
        "muteall" => "Mute all".into(),
        _ => {
            if let Some(n) = num("scene") {
                return format!("Scene {:02}", n + 1);
            }
            if let Some(n) = num("srate") {
                return format!("Stutter slice {}", ["1/4", "1/8", "1/16", "1/32"][n.min(3)]);
            }
            if let Some(n) = num("mute") {
                return format!("Mute {}", VOICE_NAMES[n.min(7)]);
            }
            if let Some(n) = num("solo") {
                return format!("Solo {}", VOICE_NAMES[n.min(7)]);
            }
            if let Some(n) = num("fx") {
                return format!("FX on/off for {}", VOICE_NAMES[n.min(7)]);
            }
            if let Some(n) = num("kill") {
                return format!("Kill {}", FX_FULL[n.min(5)].to_lowercase());
            }
            if let Some(n) = num("freeze") {
                return format!("Freeze {}", FX_FULL[n.min(5)].to_lowercase());
            }
            if let Some(rest) = id.strip_prefix("throw") {
                let mut it = rest.split('-').filter_map(|x| x.parse::<usize>().ok());
                if let (Some(t), Some(f)) = (it.next(), it.next()) {
                    return format!("Throw {} into {} (hold)", VOICE_NAMES[t.min(7)], FX_FULL[f.min(5)].to_lowercase());
                }
            }
            id.into()
        }
    }
}

// ================= frame =================
fn frame(ui: &mut Ui, c: &C, v: &mut View) {
    let area = ui.max_rect();
    let s = (area.width() / W).min(area.height() / H).max(0.2);
    let o = area.min + vec2((area.width() - W * s) / 2.0, (area.height() - H * s) / 2.0);
    let painter = ui.painter().clone();
    let mut g = Gx { ui, p: painter, s, o };
    sky(&g);
    // the scene the engine is on is the one you edit
    let cur = c.shared.cur_scene.load(Ordering::Relaxed);
    if cur < MAX_SCENES && v.proj.scenes[cur].is_some() {
        v.proj.cur = cur;
    }
    apply_loaded_samples(c, v);
    drain_actions(c, v);
    keys(&mut g, c, v);
    v.gui_holds = 0;
    header(&mut g, c, v);
    if v.ed.open {
        sample_editor(&mut g, c, v);
    } else {
        scenes_row(&mut g, c, v);
        left_col(&mut g, c, v);
        centre(&mut g, c, v);
        if v.effects {
            effects(&mut g, c, v);
        } else {
            voices(&mut g, c, v);
        }
    }
    if v.load_open {
        load_popup(&mut g, c, v);
    }
    if v.proj_open {
        proj_popup(&mut g, c, v);
    }
    toast(&g, v);
    if let Some(id) = &v.learn {
        let s = format!("Assign a key: press a key here, or a MIDI note from Live, for {}   ·   Esc cancels", control_name(id));
        let w = s.len() as f32 * 6.1 + 32.0;
        g.fill_rr(W / 2.0 - w / 2.0, H - 76.0, w, 28.0, 14.0, DARK);
        g.stroke_rr(W / 2.0 - w / 2.0, H - 76.0, w, 28.0, 14.0, G_, 1.0);
        g.text(&s, W / 2.0, H - 62.0, Fnt::Sans, 12.0, G_, CT, 0.0);
    }
    c.shared.holds_gui.store(v.gui_holds | held_key_bits(v), Ordering::Relaxed);
    autosave(v);
}

fn sky(g: &Gx) {
    g.p.rect_filled(g.ui.max_rect(), CornerRadius::ZERO, Color32::from_rgb(0x07, 0x09, 0x1c));
    g.p.rect_filled(g.rc(0.0, 0.0, W, H), CornerRadius::ZERO, Color32::from_rgb(0x08, 0x0b, 0x22));
    // fixed stars (cheap: drawn as dots)
    let mut sd: u32 = 11;
    let mut rnd = || {
        sd = sd.wrapping_mul(1664525).wrapping_add(1013904223);
        sd as f32 / u32::MAX as f32
    };
    for _ in 0..260 {
        let (x, y, r, a) = (rnd() * W, rnd() * H, 0.4 + rnd() * 0.7, 0.2 + rnd() * 0.5);
        g.circle(x, y, r, Some(Color32::from_rgba_unmultiplied(240, 240, 255, (a * 255.0) as u8)), None);
    }
    let pts = [(960.0, 40.0), (1010.0, 92.0), (1090.0, 70.0), (1128.0, 124.0)];
    g.poly(&pts, ga(46), 1.0, false);
    for (x, y) in pts {
        g.circle(x, y, 1.6, Some(G_), None);
    }
}

fn toast(g: &Gx, v: &mut View) {
    if let Some((s, until)) = &v.flash {
        if Instant::now() > *until {
            v.flash = None;
            return;
        }
        let w = s.len() as f32 * 6.2 + 28.0;
        g.fill_rr(W / 2.0 - w / 2.0, H - 40.0, w, 26.0, 13.0, DARK);
        g.stroke_rr(W / 2.0 - w / 2.0, H - 40.0, w, 26.0, 13.0, G_, 1.0);
        g.text(s, W / 2.0, H - 27.0, Fnt::Sans, 12.0, T_, CT, 0.0);
    }
}

fn autosave(v: &mut View) {
    if v.last_disk_save.elapsed() < Duration::from_secs(8) {
        return;
    }
    v.last_disk_save = Instant::now();
    let now = serde_json::to_string(&v.proj).unwrap_or_default();
    if now != v.saved_snapshot {
        if project::save_project(&v.proj).is_ok() {
            v.saved_snapshot = now;
        }
    }
}

// ================= actions (buttons, keys, MIDI notes) =================
fn is_playing(c: &C) -> bool {
    c.shared.playing.load(Ordering::Relaxed)
}
fn toggle_play(c: &C, v: &mut View) {
    if c.shared.following_live.load(Ordering::Relaxed) {
        v.flash("Live is playing: stop Live, or turn off Live Sync");
        return;
    }
    let now = c.shared.own_play.load(Ordering::Relaxed);
    c.shared.own_play.store(!now, Ordering::Relaxed);
}
fn launch_scene(c: &C, v: &mut View, i: usize) {
    if i >= MAX_SCENES {
        return;
    }
    if v.proj.ensure_scene(i) {
        v.flash(format!("New scene {:02} (copied from {:02})", i + 1, v.proj.cur + 1));
    }
    c.shared.request.store(i as i32, Ordering::Relaxed);
    c.setter.begin_set_parameter(&c.params.scene);
    c.setter.set_parameter(&c.params.scene, i as i32 + 1);
    c.setter.end_set_parameter(&c.params.scene);
    if !is_playing(c) {
        v.proj.cur = i;
        c.shared.cur_scene.store(i, Ordering::Relaxed);
    }
    v.page = i / 12;
}
fn mute_all(c: &C, v: &mut View) {
    let all = c.params.tracks.iter().all(|t| t.mute.value());
    if !all {
        v.mute_save = Some(std::array::from_fn(|t| c.params.tracks[t].mute.value()));
        for t in &c.params.tracks {
            set_bool(c, &t.mute, true);
        }
    } else {
        let saved = v.mute_save.take().filter(|s| s.iter().any(|m| !m));
        for (i, t) in c.params.tracks.iter().enumerate() {
            set_bool(c, &t.mute, saved.map(|s| s[i]).unwrap_or(false));
        }
    }
}
fn undo(v: &mut View) {
    if let Some((i, s)) = v.undo.pop() {
        v.proj.scenes[i] = Some(s);
        v.flash(if i != v.proj.cur { format!("Undone (scene {:02})", i + 1) } else { "Undone".into() });
    } else {
        v.flash("Nothing to undo");
    }
}
fn do_mutate(v: &mut View) {
    v.push_undo();
    let t = v.sel;
    let mut rng = v.rng;
    mutate_track(v, t, &mut rng);
    v.rng = rng;
    v.flash(format!("Mutated {}. Undo takes it back", VOICE_NAMES[t]));
}
fn mutate_track(v: &mut View, t: usize, rng: &mut Rng) {
    project::mutate(v.tp(t), t, rng);
}
fn do_suggest(v: &mut View) {
    v.push_undo();
    let t = v.sel;
    let mut rng = v.rng;
    let (p, _) = project::suggest(v.proj.scene_mut(), t, &mut rng);
    v.rng = rng;
    let n = v.proj.scene().tracks[t].steps;
    v.flash(format!("Suggested E({p},{n}) for {}, fitted around the other tracks", VOICE_NAMES[t]));
}
/// A control fired by a key or a MIDI note (down / up).
fn action(c: &C, v: &mut View, id: &str, down: bool) {
    let code = action_code(id);
    match code {
        act::FILL | act::STUTTER => {}
        x if (act::THROW..act::THROW + (NUM_TRACKS * NUM_FX) as u16).contains(&x) => {}
        _ if !down => {}
        act::PLAY => toggle_play(c, v),
        act::MUTATE => do_mutate(v),
        act::SUGGEST => do_suggest(v),
        act::UNDO => undo(v),
        act::SONG => v.proj.chain_on = !v.proj.chain_on,
        act::MUTE_ALL => mute_all(c, v),
        x => run_code(c, v, x),
    }
}
fn run_code(c: &C, v: &mut View, x: u16) {
    match x {
        act::MUTATE => do_mutate(v),
        act::SUGGEST => do_suggest(v),
        act::UNDO => undo(v),
        act::SONG => v.proj.chain_on = !v.proj.chain_on,
        act::MUTE_ALL => mute_all(c, v),
        act::PLAY => toggle_play(c, v),
        x if (act::SRATE..act::SRATE + 4).contains(&x) => c.shared.stutter_rate.store((x - act::SRATE) as u8, Ordering::Relaxed),
        x if (act::MUTE..act::MUTE + 8).contains(&x) => {
            let p = &c.params.tracks[(x - act::MUTE) as usize].mute;
            set_bool(c, p, !p.value());
        }
        x if (act::SOLO..act::SOLO + 8).contains(&x) => {
            let p = &c.params.tracks[(x - act::SOLO) as usize].solo;
            set_bool(c, p, !p.value());
        }
        x if (act::FX..act::FX + 8).contains(&x) => {
            let t = (x - act::FX) as usize;
            v.proj.tracks[t].fx_on = !v.proj.tracks[t].fx_on;
        }
        x if (act::KILL..act::KILL + NUM_FX as u16).contains(&x) => {
            let p = c.params.fx.on_param((x - act::KILL) as usize);
            set_bool(c, p, !p.value());
        }
        x if (act::FREEZE..act::FREEZE + NUM_FX as u16).contains(&x) => {
            if let Some(p) = c.params.fx.freeze_param((x - act::FREEZE) as usize) {
                set_bool(c, p, !p.value());
            }
        }
        x if (act::SCENE..act::SCENE + MAX_SCENES as u16).contains(&x) => launch_scene(c, v, (x - act::SCENE) as usize),
        _ => {}
    }
}
/// Actions from MIDI notes that the audio thread passed on.
fn drain_actions(c: &C, v: &mut View) {
    let list: Vec<u16> = std::mem::take(&mut *c.shared.actions.lock());
    for x in list {
        run_code(c, v, x);
    }
}
/// Hold bits for learned laptop keys that are held down.
fn held_key_bits(v: &View) -> u64 {
    let mut bits = 0;
    for k in &v.keys_down {
        if let Some(id) = v.proj.keys.get(k) {
            let code = action_code(id);
            bits |= match code {
                act::FILL => HOLD_FILL,
                act::STUTTER => HOLD_STUTTER,
                x if (act::THROW..act::THROW + (NUM_TRACKS * NUM_FX) as u16).contains(&x) => {
                    let i = (x - act::THROW) as usize;
                    hold_throw(i / NUM_FX, i % NUM_FX)
                }
                _ => 0,
            };
        }
    }
    bits
}

/// Keys in the window: learned keys first, then the fixed shortcuts.
fn keys(g: &mut Gx, c: &C, v: &mut View) {
    if v.tempo_edit.is_some() || v.rename_edit.is_some() {
        return;
    }
    let events = g.ui.ctx().input(|i| i.events.clone());
    for e in events {
        let egui::Event::Key { key, pressed, repeat, modifiers, .. } = e else { continue };
        let k = format!("k:{}", key.name());
        if let Some(id) = v.learn.clone() {
            if pressed && !repeat {
                if key == egui::Key::Escape {
                    v.learn = None;
                    continue;
                }
                v.proj.keys.retain(|_, c2| c2 != &id);
                v.proj.keys.insert(k.clone(), id.clone());
                v.flash(format!("{} now plays {}", key_label(&k), control_name(&id)));
                v.learn = None;
            }
            continue;
        }
        if repeat {
            continue;
        }
        if let Some(id) = v.proj.keys.get(&k).cloned() {
            if pressed {
                v.keys_down.insert(k.clone());
            } else {
                v.keys_down.remove(&k);
            }
            action(c, v, &id, pressed);
            continue;
        }
        if !pressed {
            continue;
        }
        match key {
            egui::Key::Space => toggle_play(c, v),
            egui::Key::Z if modifiers.command => undo(v),
            egui::Key::ArrowRight | egui::Key::ArrowLeft => {
                let pend = c.shared.pending.load(Ordering::Relaxed);
                let base = if pend >= 0 { pend as usize } else { v.proj.cur };
                let nx = if key == egui::Key::ArrowRight { (base + 1).min(MAX_SCENES - 1) } else { base.saturating_sub(1) };
                launch_scene(c, v, nx);
            }
            egui::Key::Escape => {
                if v.ed.open {
                    c.shared.ed_stop.store(true, Ordering::Relaxed);
                }
                v.ed.open = false;
                v.proj_open = false;
                v.load_open = false;
            }
            _ => {
                let n = ["1", "2", "3", "4", "5", "6", "7", "8"].iter().position(|d| *d == key.name());
                if let Some(t) = n {
                    v.sel = t;
                }
            }
        }
    }
}

// ================= header =================
fn header(g: &mut Gx, c: &C, v: &mut View) {
    g.text("EUCLID EIGHT", 24.0, 30.0, Fnt::Arc, 22.0, G_, L, 1.0);
    let name = if v.proj.name.chars().count() > 22 { format!("{}…", v.proj.name.chars().take(21).collect::<String>()) } else { v.proj.name.clone() };
    let pr = g.hit("proj", 24.0, 48.0, 250.0, 18.0).on_hover_text("Your projects: open, add, rename, duplicate");
    g.cap(&format!("Project · {name} ›"), 24.0, 57.0, if pr.hovered() || v.proj_open { G_ } else { M_ }, L, 10.0);
    if pr.clicked() {
        v.proj_open = !v.proj_open;
        if v.proj_open {
            let _ = project::save_project(&v.proj);
            v.projects = project::list_projects();
        }
    }
    // position
    let tick = c.shared.scene_tick.load(Ordering::Relaxed);
    let spb = c.params.rate.value().steps_per_beat() as i64;
    let pos = if tick >= 0 { format!("{}.{}.{}", tick / (spb * 4) + 1, (tick % (spb * 4)) / spb + 1, tick % spb + 1) } else { "–.–.–".into() };
    let song_on = v.proj.chain_on && !v.proj.chain.is_empty();
    let label = if song_on {
        let pos_i = if is_playing(c) { c.shared.chain_pos.load(Ordering::Relaxed) } else { v.proj.song_from.min(v.proj.chain.len() - 1) };
        format!("Song {}/{} · sc {:02}", pos_i % v.proj.chain.len() + 1, v.proj.chain.len(), v.proj.cur + 1)
    } else {
        format!("Scene {:02} · bar", v.proj.cur + 1)
    };
    g.cap(&label, 326.0, 26.0, M_, CT, 10.0);
    g.text(&pos, 326.0, 50.0, Fnt::Mono, 18.0, T_, CT, 0.0);
    g.line(384.0, 20.0, 384.0, 56.0, LINE, 1.0);
    tempo_field(g, c, v);
    // play
    let following = c.shared.following_live.load(Ordering::Relaxed);
    let playing = is_playing(c);
    let pr = g.hit("play", 502.0, 18.0, 44.0, 44.0).on_hover_text(if following { "Live is playing: Euclid Eight follows it" } else if playing { "Stop (spacebar)" } else { "Play (spacebar)" });
    learnable(g, v, &pr, "play", 502.0, 18.0, 44.0, 44.0);
    g.circle(524.0, 40.0, 21.0, Some(if playing { ga(56) } else if pr.hovered() { ga(26) } else { ga(15) }), Some((G_, 1.2)));
    if playing {
        g.fill_rr(518.0, 34.0, 12.0, 12.0, 1.0, G_);
    } else {
        let pts: Vec<Pos2> = [(519.0, 32.0), (533.0, 40.0), (519.0, 48.0)].iter().map(|&(x, y)| g.pt(x, y)).collect();
        g.p.add(Shape::convex_polygon(pts, G_, Stroke::NONE));
    }
    if pr.clicked() {
        toggle_play(c, v);
    }
    if pill(g, "jam", 562.0, 27.0, 52.0, 26.0, "Jam", !v.proj.chain_on, PillOpt { tip: "JAM: play the current scene; switch scenes by hand", ..Default::default() }).clicked() {
        v.proj.chain_on = false;
    }
    let sr = pill(g, "songm", 618.0, 27.0, 58.0, 26.0, "Song", v.proj.chain_on, PillOpt { tip: "SONG: play your scene order (Song tab)", ..Default::default() });
    learnable(g, v, &sr, "song", 618.0, 27.0, 58.0, 26.0);
    if sr.clicked() {
        v.proj.chain_on = true;
    }
    let ls = c.params.live_sync.value();
    if pill(g, "sync", 688.0, 27.0, 84.0, 26.0, "Live sync", ls, PillOpt { tip: "On: when Live plays, follow Live's tempo and position", ..Default::default() }).clicked() {
        set_bool(c, &c.params.live_sync, !ls);
    }
    let ri = RATES.iter().position(|r| *r == c.params.rate.value()).unwrap_or(0);
    if pill(g, "rate", 778.0, 27.0, 76.0, 26.0, &format!("{} ›", RATE_NAMES[ri]), false, PillOpt { tip: "Step length: click for the next one", ..Default::default() }).clicked() {
        let p = &c.params.rate;
        c.setter.begin_set_parameter(p);
        c.setter.set_parameter(p, RATES[(ri + 1) % RATES.len()]);
        c.setter.end_set_parameter(p);
    }
    let sw = c.params.swing.value();
    param_line(g, c, &c.params.swing, "swing", 878.0, 28.0, 88.0, "Swing", &format!("{:.0}%", sw * 100.0), G_, "Swing: delays every other step. Double-click: 0");
    let m = util::gain_to_db(c.params.master.value());
    param_line(g, c, &c.params.master, "master", 990.0, 28.0, 146.0, "Master", &format!("{m:.1} dB"), G_, "Master volume. Double-click: −2 dB");
    g.rule(24.0, 78.0, 1136.0, LINE);
}

fn tempo_field(g: &mut Gx, c: &C, v: &mut View) {
    let following = c.shared.following_live.load(Ordering::Relaxed);
    let tp = &c.params.own_tempo;
    if following {
        g.cap("Tempo · Live", 442.0, 26.0, M_, CT, 10.0);
        g.text(&format!("{:.2}", c.shared.tempo.load(Ordering::Relaxed)), 442.0, 50.0, Fnt::Mono, 18.0, G_, CT, 0.0);
        g.hit("tempo", 392.0, 16.0, 100.0, 46.0).on_hover_text("Live is playing, so its tempo is used. Turn off Live sync to set your own");
        v.tempo_edit = None;
        return;
    }
    if let Some(buf) = v.tempo_edit.as_mut() {
        g.cap("Tempo · type", 442.0, 26.0, G_, CT, 10.0);
        let r = g.rc(400.0, 38.0, 84.0, 24.0);
        let font = g.font(Fnt::Mono, 16.0);
        let resp = g.ui.put(r, egui::TextEdit::singleline(buf).font(font).text_color(G_).frame(true).horizontal_align(egui::Align::Center).char_limit(7));
        if !resp.has_focus() && !resp.lost_focus() {
            resp.request_focus();
        }
        let (enter, esc) = g.ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
        if esc {
            v.tempo_edit = None;
        } else if enter || resp.lost_focus() {
            if let Ok(x) = buf.trim().replace(',', ".").parse::<f32>() {
                c.setter.begin_set_parameter(tp);
                c.setter.set_parameter(tp, x.clamp(40.0, 240.0));
                c.setter.end_set_parameter(tp);
            }
            v.tempo_edit = None;
        }
        return;
    }
    let resp = g.hit("tempo", 392.0, 16.0, 100.0, 46.0).on_hover_text("Click to type a tempo, or drag up/down. Double-click: 120");
    g.cap("Tempo", 442.0, 26.0, if resp.hovered() { G_ } else { M_ }, CT, 10.0);
    g.text(&format!("{:.2}", tp.value()), 442.0, 50.0, Fnt::Mono, 18.0, G_, CT, 0.0);
    if resp.drag_started() {
        c.setter.begin_set_parameter(tp);
    }
    if resp.dragged() {
        let dy = resp.drag_delta().y / g.s;
        c.setter.set_parameter(tp, (tp.value() - dy / 3.0).clamp(40.0, 240.0));
    }
    if resp.drag_stopped() {
        c.setter.set_parameter(tp, tp.value().round());
        c.setter.end_set_parameter(tp);
    }
    if resp.double_clicked() {
        c.setter.begin_set_parameter(tp);
        c.setter.set_parameter(tp, 120.0);
        c.setter.end_set_parameter(tp);
        v.tempo_edit = None;
    } else if resp.clicked() {
        v.tempo_edit = Some(format!("{:.2}", tp.value()));
    }
}

// ================= scenes: a row of moons =================
fn scenes_row(g: &mut Gx, c: &C, v: &mut View) {
    g.cap("Scenes", 24.0, 110.0, M_, L, 10.0);
    let pending = c.shared.pending.load(Ordering::Relaxed);
    let playing = is_playing(c);
    let blink = (g.ui.ctx().input(|i| i.time) * 4.0) as i64 % 2 == 0;
    let tick = c.shared.scene_tick.load(Ordering::Relaxed);
    let bar_steps = (c.params.rate.value().steps_per_beat() * 4.0) as i64;
    for j in 0..12 {
        let i = v.page * 12 + j;
        if i >= MAX_SCENES {
            break;
        }
        let (cx, cy) = (106.0 + j as f32 * 40.0, 104.0);
        let has = v.proj.scenes[i].is_some();
        let cur = i == v.proj.cur;
        let q = pending == i as i32;
        let in_chain = v.proj.chain.iter().any(|e| e.scene == i);
        let id = format!("scene{i}");
        let tip = if has {
            if cur { format!("Scene {:02} is playing", i + 1) } else { format!("Queue scene {:02} (right-click to assign a key)", i + 1) }
        } else {
            format!("Empty: click to start scene {:02} as a copy of this one", i + 1)
        };
        let resp = g.hit(&id, cx - 15.0, cy - 15.0, 30.0, 30.0).on_hover_text(tip);
        learnable(g, v, &resp, &id, cx - 15.0, cy - 15.0, 30.0, 30.0);
        if cur {
            g.circle(cx, cy, 15.0, Some(alpha(G_, 0.92)), None);
        } else if q {
            g.circle(cx, cy, 15.0, Some(alpha(MINT, if blink { 0.35 } else { 0.12 })), Some((MINT, 1.2)));
        } else if has {
            g.circle(cx, cy, 15.0, Some(Color32::from_rgba_unmultiplied(236, 230, 212, if resp.hovered() { 36 } else { 18 })), Some((LINE, 1.0)));
        } else {
            g.circle(cx, cy, 15.0, None, Some((if resp.hovered() { LINE } else { HAIR }, 1.0)));
        }
        g.text(&format!("{:02}", i + 1), cx, cy + 0.5, Fnt::Mono, 10.5, if cur { Color32::from_rgb(0x14, 0x11, 0x0a) } else if has { T_ } else { alpha(M_, 0.6) }, CT, 0.0);
        if let Some(sc) = v.proj.scenes[i] {
            g.text(&format!("{} bar{}", sc.len, if sc.len > 1 { "s" } else { "" }), cx, cy + 25.0, Fnt::Sans, 9.0, M_, CT, 0.0);
            if cur && playing && tick >= 0 {
                let len = sc.len as i64 * bar_steps;
                let frac = (tick % len) as f32 / len as f32;
                g.arc(cx, cy, 12.0, -FRAC_PI_2, -FRAC_PI_2 + frac * TAU, Color32::from_rgb(0x14, 0x11, 0x0a), 2.0);
            }
        }
        if in_chain {
            g.circle(cx + 12.0, cy - 12.0, 2.2, Some(MINT), None);
        }
        if resp.clicked() {
            launch_scene(c, v, i);
        }
    }
    if pill(g, "pg-", 590.0, 91.0, 24.0, 26.0, "‹", false, PillOpt { dis: v.page == 0, tip: "Earlier scenes", ..Default::default() }).clicked() {
        v.page = v.page.saturating_sub(1);
    }
    g.text(&format!("{}–{}", v.page * 12 + 1, (v.page * 12 + 12).min(99)), 632.0, 104.0, Fnt::Mono, 9.5, M_, CT, 0.0);
    if pill(g, "pg+", 650.0, 91.0, 24.0, 26.0, "›", false, PillOpt { dis: v.page >= 8, tip: "More scenes (up to 99)", ..Default::default() }).clicked() {
        v.page = (v.page + 1).min(8);
    }
    let len = v.proj.scene().len;
    g.cap("Length", 742.0, 104.0, M_, L, 10.0);
    if pill(g, "len-", 796.0, 91.0, 26.0, 26.0, "−", false, PillOpt { tip: "Shorter scene", ..Default::default() }).clicked() {
        v.proj.scene_mut().len = len.saturating_sub(1).max(1);
    }
    g.text(&format!("{len} bar{}", if len > 1 { "s" } else { "" }), 852.0, 104.0, Fnt::Sans, 12.0, T_, CT, 0.0);
    if pill(g, "len+", 882.0, 91.0, 26.0, 26.0, "+", false, PillOpt { tip: "Longer scene (up to 16 bars)", ..Default::default() }).clicked() {
        v.proj.scene_mut().len = (len + 1).min(16);
    }
    let cur = v.proj.cur;
    if pill(g, "copy", 916.0, 91.0, 58.0, 26.0, "Copy", v.clip.is_some(), PillOpt { tip: "Copy this scene's patterns", ..Default::default() }).clicked() {
        v.clip = Some(*v.proj.scene());
        v.flash(format!("Copied scene {:02}. Pick another scene and press Paste", cur + 1));
    }
    if pill(g, "paste", 980.0, 91.0, 60.0, 26.0, "Paste", false, PillOpt { dis: v.clip.is_none(), tip: "Paste into this scene", ..Default::default() }).clicked() {
        if let Some(s) = v.clip {
            v.push_undo();
            *v.proj.scene_mut() = s;
            v.flash(format!("Pasted into scene {:02}. Undo takes it back", cur + 1));
        }
    }
    let sw = ["At end", "Next bar", "At once"][v.proj.switch as usize];
    if pill(g, "switch", 1046.0, 91.0, 90.0, 26.0, &format!("{sw} ›"), false, PillOpt { tip: "When a queued scene starts: at the end of this scene, at the next bar, or at once", ..Default::default() }).clicked() {
        v.proj.switch = match v.proj.switch {
            SwitchMode::AtEnd => SwitchMode::NextBar,
            SwitchMode::NextBar => SwitchMode::AtOnce,
            SwitchMode::AtOnce => SwitchMode::AtEnd,
        };
    }
    g.rule(24.0, 148.0, 1136.0, HAIR);
}

include!("editor_parts.rs");
include!("editor_alien.rs");
include!("editor_sample.rs");
