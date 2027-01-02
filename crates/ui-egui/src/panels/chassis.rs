//! What the windows drawn on a dark chassis share, the same in every theme: the colours of their controls and menus, and
//! their knobs.

use crate::widgets::rounded_vgradient;
use egui::{Color32, Rect, Stroke, Ui, vec2};
use orion_dsp::ParamInfo;

const GLOW: Color32 = Color32::from_rgb(255, 140, 26);
const INK: Color32 = Color32::from_rgb(236, 230, 220);

fn white(alpha: f32) -> Color32 {
    Color32::from_white_alpha((alpha * 255.0) as u8)
}

/// The controls and menus in the chassis' colours, whatever the theme.
pub(super) fn dress(ui: &mut Ui) {
    let v = ui.visuals_mut();
    v.override_text_color = Some(INK);
    v.extreme_bg_color = Color32::from_rgb(10, 10, 12);
    v.selection.bg_fill = GLOW.gamma_multiply(0.45);
    v.selection.stroke = Stroke::new(1.0, INK);
    v.window_fill = Color32::from_rgb(28, 27, 30);
    v.panel_fill = v.window_fill;
    for (w, fill) in [
        (&mut v.widgets.inactive, Color32::from_rgb(38, 37, 41)),
        (&mut v.widgets.hovered, Color32::from_rgb(54, 50, 50)),
        (&mut v.widgets.active, Color32::from_rgb(80, 56, 36)),
        (&mut v.widgets.open, Color32::from_rgb(54, 50, 50)),
    ] {
        (w.bg_fill, w.weak_bg_fill) = (fill, fill);
        w.bg_stroke = Stroke::new(1.0, white(0.12));
        w.fg_stroke = Stroke::new(1.0, INK);
    }
}

pub(super) fn within(ui: &mut Ui, r: Rect) -> Ui {
    ui.new_child(egui::UiBuilder::new().max_rect(r))
}

/// Where the knob is after what the mouse, the wheel and the keys did to it.
pub(super) fn turned(ui: &Ui, p: &ParamInfo, resp: &egui::Response, v: f32) -> f32 {
    if resp.double_clicked() {
        return p.default;
    }
    let was = p.to_normalized(v);
    let mut at = was;
    if resp.dragged() {
        let d = resp.drag_delta();
        let fine = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
        at += (d.x - d.y) * if fine { 0.0007 } else { 0.006 };
    }
    if resp.has_focus() {
        let arrows = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, arrows));
        for (key, by) in [(egui::Key::ArrowUp, 0.01), (egui::Key::ArrowRight, 0.01), (egui::Key::ArrowDown, -0.01), (egui::Key::ArrowLeft, -0.01)] {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) {
                at += by;
            }
        }
    }
    if at == was { v } else { p.from_normalized(at.clamp(0.0, 1.0)) }
}

/// A knob with its arc lit in `glow`.
pub(super) fn face(p: &egui::Painter, r: Rect, at: f32, glow: Color32) {
    use std::f32::consts::PI;
    let (from, to) = (PI * 0.75, PI * 2.25);
    let c = r.center();
    let k = r.width() * 0.5;
    let arc = |a: f32, b: f32| (0..=28).map(|i| c + egui::Vec2::angled(egui::lerp(a..=b, i as f32 / 28.0)) * (k - 2.0)).collect::<Vec<_>>();
    p.add(egui::Shape::line(arc(from, to), Stroke::new(3.0, white(0.10))));
    let now = egui::lerp(from..=to, at.clamp(0.0, 1.0));
    if at > 0.005 {
        p.add(egui::Shape::line(arc(from, now), Stroke::new(3.0, glow)));
    }
    let body = Rect::from_center_size(c, egui::Vec2::splat((k - 6.0) * 2.0));
    p.circle_filled(c + vec2(0.0, 2.0), k - 6.0, Color32::from_black_alpha(130));
    rounded_vgradient(p, body, k - 6.0, Color32::from_rgb(84, 78, 74), Color32::from_rgb(30, 28, 30));
    p.circle_stroke(c, k - 6.0, Stroke::new(1.0, Color32::from_black_alpha(180)));
    let d = egui::Vec2::angled(now);
    p.line_segment([c + d * (k - 6.0) * 0.35, c + d * (k - 8.0)], Stroke::new(2.4, INK));
}
