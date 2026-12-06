//! Plugin window: concentric pattern rings plus eight track rows, matching the
//! web prototype (`web/index.html`).

use crate::euclid::is_hit;
use crate::voices::VOICE_NAMES;
use crate::{EuclidParams, NUM_TRACKS};
use nih_plug::prelude::*;
use nih_plug_egui::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, RichText, Sense, Shape, Stroke, Vec2,
};
use nih_plug_egui::{create_egui_editor, widgets, EguiState};
use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

pub const WIDTH: u32 = 1100;
pub const HEIGHT: u32 = 540;

const BG: Color32 = Color32::from_rgb(0x11, 0x12, 0x14);
const PANEL: Color32 = Color32::from_rgb(0x19, 0x1b, 0x1f);
const LINE: Color32 = Color32::from_rgb(0x2a, 0x2d, 0x33);
const OFF: Color32 = Color32::from_rgb(0x24, 0x27, 0x2c);
const DIM: Color32 = Color32::from_rgb(0x5c, 0x61, 0x6b);
const TEXT: Color32 = Color32::from_rgb(0xd9, 0xdc, 0xe1);

pub const COLORS: [Color32; NUM_TRACKS] = [
    Color32::from_rgb(0xff, 0x6b, 0x4a),
    Color32::from_rgb(0xff, 0xb2, 0x3e),
    Color32::from_rgb(0xe8, 0xe3, 0x5a),
    Color32::from_rgb(0x7a, 0xd6, 0x6f),
    Color32::from_rgb(0x3f, 0xc9, 0xc0),
    Color32::from_rgb(0x4f, 0x9d, 0xff),
    Color32::from_rgb(0x9c, 0x7b, 0xff),
    Color32::from_rgb(0xff, 0x6f, 0xb5),
];

pub fn default_state() -> Arc<EguiState> {
    EguiState::from_size(WIDTH, HEIGHT)
}

/// `playhead` holds the global step index while playing, or -1 when stopped.
pub fn create(params: Arc<EuclidParams>, playhead: Arc<AtomicI64>) -> Option<Box<dyn Editor>> {
    create_egui_editor(
        params.editor_state.clone(),
        (),
        |ctx, _| {
            let mut style = (*ctx.style()).clone();
            style.visuals = egui::Visuals::dark();
            style.visuals.panel_fill = BG;
            style.visuals.override_text_color = Some(TEXT);
            style.spacing.item_spacing = Vec2::new(6.0, 3.0);
            style.spacing.interact_size.y = 19.0;
            ctx.set_style(style);
        },
        move |ctx, setter, _| {
            let step = playhead.load(Ordering::Relaxed);
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(BG).inner_margin(14.0))
                .show(ctx, |ui| {
                    header(ui, &params, setter);
                    ui.add_space(8.0);
                    ui.horizontal_top(|ui| {
                        rings(ui, &params, step);
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            for t in 0..NUM_TRACKS {
                                track_row(ui, &params, setter, t, step);
                            }
                        });
                    });
                });
            if step >= 0 {
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        },
    )
}

fn header(ui: &mut egui::Ui, p: &EuclidParams, setter: &ParamSetter) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("EUCLID").size(18.0).strong().color(TEXT));
        ui.label(RichText::new("EIGHT").size(18.0).color(DIM));
        ui.add_space(24.0);
        for (label, w) in [("Rate", 0), ("Swing", 1), ("Master", 2)] {
            ui.label(RichText::new(label).color(DIM));
            match w {
                0 => ui.add(widgets::ParamSlider::for_param(&p.rate, setter).with_width(90.0)),
                1 => ui.add(widgets::ParamSlider::for_param(&p.swing, setter).with_width(90.0)),
                _ => ui.add(widgets::ParamSlider::for_param(&p.master, setter).with_width(90.0)),
            };
            ui.add_space(10.0);
        }
        ui.add_space(10.0);
        ui.label(RichText::new("Plays with Live's transport").color(DIM).size(11.0));
    });
}

fn track_pos(step: i64, steps: i32) -> Option<i64> {
    (step >= 0).then(|| step.rem_euclid(steps.max(1) as i64))
}

fn rings(ui: &mut egui::Ui, p: &EuclidParams, step: i64) {
    let size = 440.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(10), PANEL);
    let c = rect.center();
    let outer = size * 0.5 - 18.0;
    let gap = outer / 9.2;

    for t in 0..NUM_TRACKS {
        let tp = &p.tracks[t];
        let (pulses, steps, rot) = (tp.pulses.value(), tp.steps.value().max(1), tp.rotate.value());
        let muted = tp.mute.value();
        let r = outer - t as f32 * gap;
        let col = COLORS[t];
        let pos = track_pos(step, steps);
        painter.circle_stroke(c, r, Stroke::new(1.0_f32, LINE));

        let mut hits = Vec::new();
        for i in 0..steps {
            let a = i as f32 / steps as f32 * TAU - FRAC_PI_2;
            let pt = c + Vec2::new(a.cos(), a.sin()) * r;
            let on = is_hit(pulses, steps, rot, i as i64);
            let cur = pos == Some(i as i64);
            if on {
                hits.push(pt);
            }
            let (rad, fill) = match (on, cur) {
                (_, true) => (5.5, col),
                (true, false) => (4.0, col),
                _ => (1.8, Color32::from_rgb(0x3a, 0x3e, 0x46)),
            };
            let fill = if muted { fill.gamma_multiply(0.3) } else { fill };
            painter.circle_filled(pt, rad, fill);
            if cur && !on {
                painter.circle_stroke(pt, 5.5, Stroke::new(1.5_f32, Color32::WHITE));
            }
        }
        if hits.len() > 2 {
            let alpha = if muted { 0.1 } else { 0.35 };
            painter.add(Shape::closed_line(hits, Stroke::new(1.0_f32, col.gamma_multiply(alpha))));
        }
    }
}

fn int_drag(ui: &mut egui::Ui, setter: &ParamSetter, param: &IntParam, min: i32, max: i32, label: &str) {
    let v = param.value();
    let resp = ui.add_sized(
        [46.0, 20.0],
        egui::DragValue::from_get_set(|new| {
            if let Some(n) = new {
                let n = (n.round() as i32).clamp(min, max.max(min));
                setter.set_parameter(param, n);
                n as f64
            } else {
                v as f64
            }
        })
        .speed(0.15)
        .max_decimals(0)
        .prefix(format!("{label} ")),
    );
    if resp.drag_started() {
        setter.begin_set_parameter(param);
    }
    if resp.drag_stopped() {
        setter.end_set_parameter(param);
    }
    if resp.double_clicked() {
        setter.begin_set_parameter(param);
        setter.set_parameter(param, param.default_plain_value());
        setter.end_set_parameter(param);
    }
}

fn track_row(ui: &mut egui::Ui, p: &EuclidParams, setter: &ParamSetter, t: usize, step: i64) {
    let tp = &p.tracks[t];
    let col = COLORS[t];
    let muted = tp.mute.value();
    let (pulses, steps, rot) = (tp.pulses.value(), tp.steps.value().max(1), tp.rotate.value());
    let pos = track_pos(step, steps);

    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0_f32, LINE))
        .corner_radius(CornerRadius::same(7))
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.set_width(596.0);
            ui.horizontal(|ui| {
                // Mute button: the coloured track number
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
                let fill = if muted { col.gamma_multiply(0.25) } else { col };
                ui.painter().circle_filled(r.center(), 10.0, fill);
                ui.painter().text(r.center(), Align2::CENTER_CENTER, format!("{}", t + 1), FontId::proportional(11.0), Color32::from_rgb(0x11, 0x11, 0x11));
                if resp.clicked() {
                    setter.begin_set_parameter(&tp.mute);
                    setter.set_parameter(&tp.mute, !muted);
                    setter.end_set_parameter(&tp.mute);
                }
                resp.on_hover_text(if muted { "Unmute" } else { "Mute" });

                let (nr, _) = ui.allocate_exact_size(Vec2::new(80.0, 20.0), Sense::hover());
                ui.painter().text(
                    nr.left_center(),
                    Align2::LEFT_CENTER,
                    VOICE_NAMES[t],
                    FontId::proportional(13.0),
                    if muted { DIM } else { TEXT },
                );

                // Step lights
                let n = steps as usize;
                let cell = (232.0 / n as f32).min(13.0);
                let (r, _) = ui.allocate_exact_size(Vec2::new(236.0, 18.0), Sense::hover());
                for i in 0..n {
                    let x = r.left() + i as f32 * (cell + 0.0);
                    let cr = egui::Rect::from_min_size(Pos2::new(x, r.top()), Vec2::new(cell - 2.0, 18.0));
                    let on = is_hit(pulses, steps, rot, i as i64);
                    let mut fill = if on { col } else { OFF };
                    if muted {
                        fill = fill.gamma_multiply(0.4);
                    }
                    ui.painter().rect_filled(cr, CornerRadius::same(2), fill);
                    if pos == Some(i as i64) {
                        ui.painter().rect_stroke(cr, CornerRadius::same(2), Stroke::new(1.5_f32, Color32::WHITE), egui::StrokeKind::Inside);
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.add_space(26.0);
                int_drag(ui, setter, &tp.pulses, 0, steps, "P");
                int_drag(ui, setter, &tp.steps, 1, 32, "S");
                int_drag(ui, setter, &tp.rotate, 0, steps - 1, "R");
                for (lbl, f) in [("Lvl", &tp.level), ("Tune", &tp.tune), ("Dec", &tp.decay)] {
                    ui.label(RichText::new(lbl).color(DIM).size(11.0));
                    ui.add(widgets::ParamSlider::for_param(f, setter).with_width(64.0));
                }
            });
        });
    ui.add_space(1.0);
}
