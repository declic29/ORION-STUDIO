//! ASH Headphones: the headphone, found by its name, with the curve that puts it right; and the room with its speakers.

use super::{Cx, DIM, GOOD, INK, Plot, choices, falling, key, knob, list, meter, section, tr};
use crate::SoundApp;
use crate::theme::{bold, regular};
use egui::{Align2, Color32, Pos2, Rect, Stroke, StrokeKind, Ui, pos2, vec2};
use orion_dsp::ParamInfo;
use orion_dsp::plugins::headphones::{Curve, INFO, POINTS, curves, headphones, point_hz};
use orion_model::{Insert, TrackId};
use std::sync::Arc;

pub(in crate::panels) const SIZE: egui::Vec2 = vec2(1020.0, 560.0);
const VIOLET: Color32 = Color32::from_rgb(164, 140, 255);
const ORANGE: Color32 = Color32::from_rgb(255, 178, 66);

pub(super) fn shown(p: &ParamInfo, v: f32) -> String {
    super::plain(p, v)
}

pub(in crate::panels) fn show(app: &mut SoundApp, ui: &mut Ui, tid: TrackId, slot: usize, ins: &Insert) {
    let cx = Cx::new((tid, slot), ins, &INFO, VIOLET, shown);
    super::chassis(ui, &cx, SIZE, [Color32::from_rgb(30, 29, 40), Color32::from_rgb(17, 17, 24)], |ui, r| {
        let p = ui.painter();
        let title = p.text(r.min + vec2(18.0, 26.0), Align2::LEFT_CENTER, "ASH", bold(21.0), VIOLET);
        p.text(pos2(title.right() + 7.0, title.center().y), Align2::LEFT_CENTER, "HEADPHONES", bold(21.0), INK);
        let words = tr("Puts your headphones right, and lets them sound like speakers in a room");
        p.text(pos2(r.left() + 262.0, r.top() + 27.0), Align2::LEFT_CENTER, words, regular(12.0), DIM);
        let print = Rect::from_min_size(pos2(r.right() - 190.0, r.top() + 13.0), vec2(180.0, 26.0));
        key(app, ui, &cx, "print", ("In Bounces Too", "Only for listening unless this is lit: a bounce leaves it out"), print);
        let body = Rect::from_min_max(r.min + vec2(10.0, 50.0), r.max - vec2(10.0, 10.0));
        let left = body.with_max_x(body.left() + 300.0);
        let right = body.with_min_x(body.right() - 104.0);
        let middle = Rect::from_x_y_ranges(left.right() + 8.0..=right.left() - 8.0, body.y_range());
        finder(app, ui, &cx, left);
        let top = middle.with_max_y(middle.top() + 218.0);
        correction(app, ui, &cx, top);
        room(app, ui, &cx, middle.with_min_y(top.bottom() + 8.0));
        output(app, ui, &cx, right);
    });
}

/// The headphones whose name has every word of `sought`, by their places from 1 on.
fn found(sought: &str) -> Vec<usize> {
    let plain = |s: &str| s.to_lowercase().replace([' ', '-', '_'], "");
    let words: Vec<String> = sought.split_whitespace().map(plain).collect();
    let all = headphones().iter().enumerate();
    all.filter(|(_, h)| {
        let name = plain(h.name);
        words.iter().all(|w| name.contains(w.as_str()))
    })
    .map(|(i, _)| i + 1)
    .collect()
}

fn finder(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let r = section(ui.painter(), r, "Headphones", VIOLET).shrink2(vec2(2.0, 0.0));
    let id = egui::Id::unique(("ash_sought", cx.tid.0, cx.slot));
    let (mut sought, mut hits): (String, Arc<Vec<usize>>) = ui.data(|d| d.get_temp(id)).unwrap_or_else(|| (String::new(), Arc::new(found(""))));
    let field = Rect::from_min_size(r.min, vec2(r.width(), 28.0));
    let edit = egui::TextEdit::singleline(&mut sought).hint_text(tr("Search: brand and model")).align(egui::Align2::LEFT_CENTER);
    let edit = super::within(ui, field).add_sized(field.size(), edit);
    if crate::widgets::named_text_field(edit, tr("Search headphones")).changed() {
        hits = Arc::new(found(&sought));
    }
    let now = cx.at("headphone");
    let mut picked = None;
    let rows = Rect::from_min_max(pos2(r.left(), field.bottom() + 8.0), r.max - vec2(0.0, 26.0));
    let mut inner = super::within(ui, rows);
    inner.spacing_mut().item_spacing.y = 2.0;
    let wide = rows.width() - 14.0;
    egui::ScrollArea::vertical().id_salt("ash_list").auto_shrink(false).show_rows(&mut inner, 22.0, hits.len() + 1, |ui, range| {
        // From the left, and as wide as the list.
        ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
            ui.set_max_width(wide);
            for row in range {
                let i = row.checked_sub(1).and_then(|k| hits.get(k)).copied().unwrap_or(0);
                let name = i.checked_sub(1).and_then(|k| headphones().get(k)).map_or(tr("No correction"), |h| h.name);
                let line = egui::Button::selectable(i == now, name).truncate();
                if ui.add(line.min_size(vec2(wide, 22.0))).clicked() {
                    picked = Some(i);
                }
            }
        });
    });
    let count = crate::localized_format!("{n} headphones", n = hits.len());
    ui.painter().text(pos2(r.left() + 2.0, r.bottom() - 9.0), Align2::LEFT_CENTER, count, regular(11.0), DIM);
    ui.data_mut(|d| d.insert_temp(id, (sought, hits)));
    if let Some(i) = picked.filter(|i| *i != now) {
        cx.set(app, "headphone", i as f32);
        app.engine.end_merge();
    }
}

/// The level of a curve between its points.
fn level(c: &Curve, hz: f32) -> f32 {
    let i = (1..POINTS).find(|i| point_hz(*i) >= hz).unwrap_or(POINTS - 1);
    let (a, b) = (point_hz(i - 1), point_hz(i));
    c[i - 1] + (c[i] - c[i - 1]) * ((hz / a).ln() / (b / a).ln()).clamp(0.0, 1.0)
}

fn correction(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let r = section(ui.painter(), r, "Correction", VIOLET);
    let now = cx.at("headphone");
    let name = now.checked_sub(1).and_then(|i| headphones().get(i)).map_or(tr("No correction"), |h| h.name);
    ui.painter().with_clip_rect(r.expand2(vec2(0.0, 30.0))).text(pos2(r.right() - 4.0, r.top() - 16.0), Align2::RIGHT_CENTER, name, bold(12.5), INK);
    let plot = Plot { r: Rect::from_min_max(r.min + vec2(2.0, 0.0), pos2(r.right() - 100.0, r.bottom() - 2.0)), most: 16.0 };
    plot.grid(ui.painter(), 6.0);
    plot.spectrum(ui, cx, VIOLET);
    let [own, whole] = curves(cx.v("headphone"), cx.v("amount"), cx.v("target"));
    plot.curve(ui.painter(), |hz| level(&whole, hz), ORANGE);
    if now > 0 {
        let n = 120;
        let line: Vec<Pos2> = (0..=n)
            .map(|i| {
                let x = egui::lerp(plot.r.x_range(), i as f32 / n as f32);
                pos2(x, plot.y(level(&own, plot.hz(x))))
            })
            .collect();
        ui.painter().with_clip_rect(plot.r).add(egui::Shape::line(line, Stroke::new(1.3, VIOLET)));
    }
    let side = Rect::from_min_max(pos2(plot.r.right() + 6.0, r.top()), r.max);
    knob(app, ui, cx, ("amount", "Amount", "How much of the correction is used"), side.with_max_y(side.top() + 94.0), 46.0);
    list(app, ui, cx, ("fit", "Fit"), Rect::from_min_size(pos2(side.left() + 2.0, side.top() + 92.0), vec2(side.width() - 6.0, 40.0)));
    list(app, ui, cx, ("target", "Target"), Rect::from_min_size(pos2(side.left() + 2.0, side.top() + 134.0), vec2(side.width() - 6.0, 40.0)));
}

/// Where the sound comes from, seen from above.
fn room(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let r = section(ui.painter(), r, "Room", VIOLET);
    let map = Rect::from_min_size(r.min + vec2(2.0, 0.0), vec2(238.0, r.height() - 2.0));
    from_above(ui, cx, map);
    let side = Rect::from_min_max(pos2(map.right() + 14.0, r.top()), r.max);
    let line = |i: usize| Rect::from_min_size(side.min + vec2(0.0, 44.0 * i as f32 - 2.0), vec2(side.width() - 4.0, 40.0));
    list(app, ui, cx, ("room", "Room"), line(0));
    let inside = cx.at("room") > 0;
    ui.scope(|ui| {
        if !inside {
            ui.disable();
        }
        ui.painter().text(line(1).min + vec2(1.0, 6.0), Align2::LEFT_CENTER, tr("Speaker Angle"), regular(11.0), DIM);
        choices(app, ui, cx, ("angle", "Speaker Angle"), line(1).with_min_y(line(1).top() + 15.0));
        let low = Rect::from_min_max(pos2(side.left(), line(2).top()), side.max);
        let tip = "Louder speakers sound nearer, quieter ones further away";
        knob(app, ui, cx, ("direct", "Nearness", tip), low.with_max_x(low.left() + 96.0), 48.0);
        let heads = Rect::from_min_max(pos2(low.left() + 104.0, low.top()), pos2(low.right() - 4.0, low.top() + 40.0));
        ui.painter().text(heads.min + vec2(1.0, 6.0), Align2::LEFT_CENTER, tr("Listener"), regular(11.0), DIM);
        choices(app, ui, cx, ("listener", "Listener"), heads.with_min_y(heads.top() + 15.0));
        let words = tr("Two measured heads: keep the one that puts the speakers in front of you");
        let galley = ui.painter().layout(words.to_owned(), regular(11.0), DIM, heads.width());
        ui.painter().galley(heads.left_bottom() + vec2(1.0, 8.0), galley, DIM);
    });
}

fn from_above(ui: &Ui, cx: &Cx<'_>, r: Rect) {
    let p = ui.painter().with_clip_rect(r);
    p.rect(r, 6.0, Color32::from_rgb(11, 11, 17), Stroke::new(1.0, Color32::from_white_alpha(22)), StrokeKind::Inside);
    let (room, angle) = (cx.at("room"), [30.0f32, 45.0, 60.0, 90.0][cx.at("angle").min(3)].to_radians());
    let head = pos2(r.center().x, r.bottom() - 46.0);
    if room == 0 {
        let words = tr("Without a room, each side goes to its own ear");
        let galley = p.layout(words.to_owned(), regular(11.5), DIM, r.width() - 40.0);
        p.galley(pos2(r.center().x - galley.size().x * 0.5, r.top() + 28.0), galley, DIM);
    } else {
        if room > 1 {
            p.rect_stroke(r.shrink(12.0), 4.0, Stroke::new(2.0, VIOLET.gamma_multiply(0.35)), StrokeKind::Inside);
        }
        // Nearer when they are louder.
        let far = 112.0 - cx.v("direct") * 3.2;
        for side in [-1.0f32, 1.0] {
            let at = head + vec2(side * angle.sin(), -angle.cos()) * far.min(if angle > 1.2 { 88.0 } else { 140.0 });
            for k in 1..4 {
                let to = at + (head - at) * (k as f32 * 0.21);
                p.circle_stroke(to, 5.0 + 5.0 * k as f32, Stroke::new(1.0, ORANGE.gamma_multiply(0.42 - 0.1 * k as f32)));
            }
            p.rect(Rect::from_center_size(at, vec2(20.0, 20.0)), 4.0, Color32::from_rgb(54, 54, 66), Stroke::new(1.2, INK), StrokeKind::Inside);
            p.circle_filled(at, 5.0, ORANGE);
        }
    }
    p.circle(head, 15.0, Color32::from_rgb(64, 62, 80), Stroke::new(1.5, INK));
    p.add(egui::Shape::convex_polygon(vec![head + vec2(-4.0, -14.0), head + vec2(0.0, -21.0), head + vec2(4.0, -14.0)], INK, Stroke::NONE));
    for side in [-1.0, 1.0] {
        p.rect_filled(Rect::from_center_size(head + vec2(side * 17.0, 0.0), vec2(7.0, 17.0)), 3.0, VIOLET);
    }
}

fn output(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let r = section(ui.painter(), r, "Output", VIOLET);
    let bar = Rect::from_center_size(pos2(r.center().x, r.top() + 150.0), vec2(28.0, 270.0));
    meter(ui.painter(), bar, falling(ui, cx, "out", cx.live.as_ref().map_or([-144.0; 2], |l| l.take_peaks())));
    knob(app, ui, cx, ("level", "Level", ""), Rect::from_min_size(pos2(r.left(), r.bottom() - 132.0), vec2(r.width(), 104.0)), 50.0);
    let on = cx.live.is_some();
    ui.painter().circle_filled(pos2(r.center().x, r.bottom() - 12.0), 4.0, GOOD.gamma_multiply(if on { 1.0 } else { 0.2 }));
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::tests::{value, window};
    use super::*;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn a_headphone_is_found_by_brand_and_model_however_it_is_written() {
        for sought in ["sennheiser hd 650", "HD-650 senn", "hd650"] {
            assert!(found(sought).iter().any(|i| headphones()[i - 1].name == "Sennheiser HD650"), "{sought}");
        }
        assert_eq!((found("").len(), found("zzzz").len()), (headphones().len(), 0));
        let (mut h, track) = window(INFO.id, SIZE, show);
        h.get_by_label("Search headphones").focus();
        h.run_steps(2);
        h.get_by_label("Search headphones").type_text("sennheiser hd650");
        h.run_steps(4);
        h.get_by_label("Sennheiser HD650").click();
        h.run_steps(3);
        let at = value(&h, track, "headphone") as usize;
        assert_eq!(headphones()[at - 1].name, "Sennheiser HD650");
        h.get_by_label("Speaker Angle : 60°").click();
        h.run_steps(3);
        assert_eq!(value(&h, track, "angle"), 2.0);
    }
}
