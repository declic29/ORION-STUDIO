//! Skunk: the amplifier with its panel, the pedals in front of it, and the cabinet, its microphones and the room behind it.

use super::{Cx, DIM, GOOD, INK, choices, column, falling, key, knob, list, meter, presets, section, tr};
use crate::SoundApp;
use crate::theme::{bold, regular};
use crate::widgets::{rounded_vgradient, show_focus};
use egui::{Align2, Color32, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use orion_dsp::plugins::guests::skunk::{AMPS, Amp, INFO, KNOBS, NO_CABINET, PEDALS, PRESETS, SLOTS};
use orion_dsp::{ParamInfo, Unit};
use orion_model::{Insert, TrackId};

pub(in crate::panels) const SIZE: egui::Vec2 = vec2(1180.0, 590.0);
const LIME: Color32 = Color32::from_rgb(176, 220, 72);
/// What the presets leave alone: how the instrument comes in.
const KEPT: &[&str] = &["input", "gate", "dual"];

pub(super) fn shown(p: &ParamInfo, v: f32) -> String {
    match p.id {
        "gate" if v <= -89.5 => tr("Off").to_owned(),
        "mica_position" | "micb_position" => format!("{:.0} %", v * 100.0),
        "mica_distance" | "micb_distance" => format!("{:.0} cm", 1.0 + 29.0 * v),
        "mica_pan" | "micb_pan" => format!("{v:+.0}"),
        _ if p.unit == Unit::None => format!("{v:.1}"),
        _ => super::plain(p, v),
    }
}

fn rgb(c: u32) -> Color32 {
    let part = |shift: u32| (c >> shift & 0xff) as u8;
    Color32::from_rgb(part(16), part(8), part(0))
}

pub(in crate::panels) fn show(app: &mut SoundApp, ui: &mut Ui, tid: TrackId, slot: usize, ins: &Insert) {
    let cx = Cx::new((tid, slot), ins, &INFO, LIME, shown);
    super::chassis(ui, &cx, SIZE, [Color32::from_rgb(27, 29, 33), Color32::from_rgb(15, 16, 19)], |ui, r| {
        header(app, ui, &cx, r.with_max_y(r.top() + 50.0));
        let body = Rect::from_min_max(r.min + vec2(10.0, 52.0), r.max - vec2(10.0, 10.0));
        let left = body.with_max_x(body.left() + 104.0);
        let right = body.with_min_x(body.right() - 104.0);
        let middle = Rect::from_x_y_ranges(left.right() + 8.0..=right.left() - 8.0, body.y_range());
        input(app, ui, &cx, left);
        output(app, ui, &cx, right);
        let head = middle.with_max_y(middle.top() + 206.0);
        amplifier(app, ui, &cx, head);
        let under = middle.with_min_y(head.bottom() + 8.0);
        pedals(app, ui, &cx, under.with_max_x(under.left() + 540.0));
        cabinet(app, ui, &cx, under.with_min_x(under.left() + 548.0));
    });
}

fn header(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let title = ui.painter().text(r.left_center() + vec2(18.0, 0.0), Align2::LEFT_CENTER, "SKUNK", bold(21.0), LIME);
    let words = tr("Bass and guitar amplifiers, pedals, cabinets and rooms");
    ui.painter().text(pos2(title.right() + 14.0, r.center().y + 1.0), Align2::LEFT_CENTER, words, regular(12.0), DIM);
    let place = Rect::from_min_size(pos2(r.right() - 330.0, r.center().y - 13.0), vec2(320.0, 26.0));
    presets(app, ui, cx, &PRESETS, KEPT, place);
}

fn input(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let r = section(ui.painter(), r, "Input", LIME);
    let bar = Rect::from_center_size(pos2(r.center().x, r.top() + 96.0), vec2(28.0, 176.0));
    let gain = cx.v("input");
    let peaks = cx.live.as_ref().map_or([-144.0; 2], |l| l.take_input_peaks());
    meter(ui.painter(), bar, falling(ui, cx, "in", peaks.map(|p| p + gain)));
    // The level its amplifiers are made for.
    let y = bar.bottom() - bar.height() * (48.0 / 60.0);
    for (from, to) in [(bar.left() - 9.0, bar.left() - 2.0), (bar.right() + 2.0, bar.right() + 9.0)] {
        ui.painter().hline(from..=to, y, Stroke::new(2.0, LIME));
    }
    let tip = "The loudest notes should reach the marks, at -12 dB";
    knob(app, ui, cx, ("input", "Gain", tip), Rect::from_min_size(pos2(r.left(), r.top() + 194.0), vec2(r.width(), 96.0)), 50.0);
    knob(
        app,
        ui,
        cx,
        ("gate", "Noise Gate", "Closes on what is quieter"),
        Rect::from_min_size(pos2(r.left(), r.top() + 296.0), vec2(r.width(), 92.0)),
        42.0,
    );
    let open = cx.seen(2);
    if open >= 0.0 {
        ui.painter().circle_filled(pos2(r.right() - 8.0, r.top() + 312.0), 4.0, GOOD.gamma_multiply(0.2 + 0.8 * open.clamp(0.0, 1.0)));
    }
    let place = Rect::from_min_size(pos2(r.left() + 2.0, r.bottom() - 32.0), vec2(r.width() - 4.0, 26.0));
    key(app, ui, cx, "dual", ("Dual", "Left and right each go through an amplifier of their own"), place);
}

fn output(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let r = section(ui.painter(), r, "Output", LIME);
    let bar = Rect::from_center_size(pos2(r.center().x, r.top() + 96.0), vec2(28.0, 176.0));
    let peaks = cx.live.as_ref().map_or([-144.0; 2], |l| l.take_peaks());
    meter(ui.painter(), bar, falling(ui, cx, "out", peaks));
    knob(app, ui, cx, ("output", "Level", ""), Rect::from_min_size(pos2(r.left(), r.top() + 194.0), vec2(r.width(), 96.0)), 50.0);
    let place = Rect::from_min_size(pos2(r.left() + 2.0, r.bottom() - 32.0), vec2(r.width() - 4.0, 26.0));
    key(app, ui, cx, "limiter", ("Limiter", "Holds the loudest peaks back"), place);
}

/// The amplifier, in the colours of the one it takes after.
fn amplifier(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let now = cx.at("amp").min(AMPS.len() - 1);
    let Some(amp) = AMPS.get(now) else { return };
    let p = ui.painter();
    rounded_vgradient(p, r, 9.0, rgb(amp.cover[0]), rgb(amp.cover[1]));
    p.rect_stroke(r, 9.0, Stroke::new(1.0, Color32::from_white_alpha(40)), StrokeKind::Inside);
    // Feet of light on the covering, so that a dark one still stands out.
    p.rect_stroke(r.shrink(5.0), 6.0, Stroke::new(1.0, rgb(amp.plate).gamma_multiply(0.25)), StrokeKind::Inside);
    pick(app, ui, cx, amp, now, Rect::from_min_size(r.min + vec2(18.0, 14.0), vec2(320.0, 42.0)));
    let about = Rect::from_min_max(pos2(r.left() + 356.0, r.top() + 14.0), pos2(r.right() - 18.0, r.top() + 56.0));
    let ink = rgb(amp.plate).gamma_multiply(0.85);
    let words = ui.painter().layout(tr(amp.about).to_owned(), regular(12.0), ink, about.width());
    ui.painter().galley(pos2(about.left(), about.center().y - words.size().y * 0.5), words, ink);
    let face = Rect::from_min_max(pos2(r.left() + 14.0, r.top() + 68.0), r.max - vec2(14.0, 14.0));
    rounded_vgradient(ui.painter(), face, 5.0, rgb(amp.face[0]), rgb(amp.face[1]));
    ui.painter().rect_stroke(face, 5.0, Stroke::new(1.0, Color32::from_black_alpha(120)), StrokeKind::Outside);
    controls(app, ui, cx, amp, face);
}

/// The name of the amplifier: a click lists the others.
fn pick(app: &mut SoundApp, ui: &Ui, cx: &Cx<'_>, amp: &Amp, now: usize, r: Rect) {
    let resp = ui.interact(r, ui.scope_id().with("skunk_amp"), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, crate::localized_format!("Amplifier: {name}", name = amp.name)));
    let plate = rgb(amp.plate);
    let p = ui.painter();
    p.rect(r, 6.0, plate.gamma_multiply(if resp.hovered() { 0.22 } else { 0.10 }), Stroke::new(1.0, plate.gamma_multiply(0.5)), StrokeKind::Inside);
    p.text(r.left_center() + vec2(14.0, 0.0), Align2::LEFT_CENTER, amp.name, bold(22.0), plate);
    let c = pos2(r.right() - 20.0, r.center().y);
    p.line(vec![c + vec2(-6.0, -3.0), c + vec2(0.0, 4.0), c + vec2(6.0, -3.0)], Stroke::new(2.0, plate));
    show_focus(p, r, &resp);
    let mut picked = None;
    egui::Popup::menu(&resp).show(|ui| {
        ui.horizontal_top(|ui| {
            for (bass, title) in [(true, "Bass"), (false, "Guitar")] {
                ui.vertical(|ui| {
                    ui.label(RichText::new(tr(title)).font(bold(12.0)));
                    for (i, a) in AMPS.iter().enumerate().filter(|(_, a)| a.bass == bass) {
                        if ui.selectable_label(i == now, format!("{}   ({})", a.name, a.year)).on_hover_text(tr(a.about)).clicked() {
                            picked = Some(i);
                            ui.close();
                        }
                    }
                });
            }
        });
    });
    if let Some((i, a)) = picked.filter(|i| *i != now).and_then(|i| Some((i, AMPS.get(i)?))) {
        cx.set_all(app, "amp", &[("amp", i as f32), ("cab", a.cabinet as f32)]);
        app.engine.end_merge();
    }
}

fn controls(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, amp: &Amp, face: Rect) {
    let all = amp.controls();
    let wide = (face.width() / all.len().max(1) as f32).min(104.0);
    let start = face.center().x - wide * all.len() as f32 * 0.5;
    let ink = rgb(amp.ink);
    for (i, (p, label)) in all.iter().zip(amp.labels).enumerate() {
        let cell = Rect::from_min_size(pos2(start + wide * i as f32, face.top()), vec2(wide, face.height()));
        match p.unit {
            Unit::Toggle | Unit::Choice => {
                let name = called(label).to_uppercase();
                let at = pos2(cell.center().x, cell.top() + 14.0);
                ui.painter().text(at, Align2::CENTER_CENTER, &name, bold(super::fitting(ui.painter(), &name, bold(10.5), wide - 5.0, 6.5)), ink);
                switch(app, ui, cx, p, called(label), cell.with_min_y(cell.top() + 26.0).shrink2(vec2(5.0, 6.0)));
            }
            _ => {
                let small = cell.shrink2(vec2(1.0, 0.0)).translate(vec2(0.0, 4.0));
                printed(app, ui, cx, p, called(label), small, ink);
            }
        }
    }
}

/// What a control is called: the bands of a tone control by name, which "Bass" and "High" alone aren't in every language.
fn called(label: &'static str) -> &'static str {
    match label {
        "Bass" | "Low" => tr("Low Band"),
        "Mid" => tr("Mid Band"),
        "High" => tr("High Band"),
        _ => tr(label),
    }
}

/// A knob whose name is printed on the panel.
fn printed(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, p: &'static ParamInfo, label: &str, cell: Rect, ink: Color32) {
    let name = label.to_uppercase();
    ui.painter().text(
        pos2(cell.center().x, cell.top() + 10.0),
        Align2::CENTER_CENTER,
        &name,
        bold(super::fitting(ui.painter(), &name, bold(10.5), cell.width() - 4.0, 6.5)),
        ink,
    );
    super::bare_knob(app, ui, cx, (p.id, label, ""), cell.with_min_y(cell.top() + 14.0), (cell.width() - 8.0).min(52.0));
}

/// A switch, or the places of a selector one above the other.
fn switch(app: &mut SoundApp, ui: &Ui, cx: &Cx<'_>, p: &'static ParamInfo, label: &str, r: Rect) {
    if p.unit == Unit::Toggle {
        let at = Rect::from_center_size(r.center(), vec2(r.width().min(46.0), 28.0));
        let on = cx.on(p.id);
        if super::press(ui, ("skunk_switch", p.id), at, (tr(if on { "Switched on" } else { "Switched off" }), label), on, cx.glow) {
            cx.set(app, p.id, if on { 0.0 } else { 1.0 });
            app.engine.end_merge();
        }
        return;
    }
    let n = p.choices.len().max(1);
    let high = (r.height() / n as f32).min(24.0);
    let top = r.center().y - high * n as f32 * 0.5;
    let now = cx.at(p.id);
    for (i, c) in p.choices.iter().enumerate() {
        let at = Rect::from_min_size(pos2(r.left(), top + high * i as f32), vec2(r.width(), high)).shrink2(vec2(0.0, 1.0));
        let full = format!("{label} : {}", tr(c));
        if super::press(ui, ("skunk_place", p.id, i), at, (tr(c), &full), i == now, cx.glow) && i != now {
            cx.set(app, p.id, i as f32);
            app.engine.end_merge();
        }
    }
}

/// The colour of a pedal, which its name says.
fn paint_of(name: &str) -> Color32 {
    let (r, g, b) = match name.split(' ').next().unwrap_or_default() {
        "Green" => (76, 158, 84),
        "Silver" | "Chrome" | "Steel" => (150, 156, 164),
        "Orange" => (226, 120, 40),
        "Gold" => (196, 154, 66),
        "Pink" => (214, 108, 150),
        "White" | "Ivory" => (140, 138, 130),
        "Blue" => (62, 112, 196),
        "Aqua" => (70, 176, 196),
        "Purple" => (126, 86, 180),
        "Yellow" => (222, 190, 60),
        "Copper" => (184, 108, 68),
        "Moss" => (74, 116, 78),
        "Mint" => (126, 196, 164),
        "Heavy" | "Round" | "Squeeze" => (176, 60, 56),
        "Swirl" => (92, 96, 150),
        "Grey" | "Big" => (122, 126, 134),
        _ => (70, 72, 80),
    };
    Color32::from_rgb(r, g, b)
}

fn pedals(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let r = section(ui.painter(), r, "Pedals", LIME);
    for i in 0..SLOTS {
        pedal(app, ui, cx, i + 1, column(r, i, SLOTS).shrink2(vec2(3.0, 0.0)));
    }
}

fn pedal(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, n: usize, r: Rect) {
    let id = |what: &str| format!("pedal{n}_{what}");
    let kind = cx.at(&id("type"));
    let which = kind.checked_sub(1).and_then(|i| PEDALS.get(i));
    let on = cx.on(&id("on"));
    let tint = which.map_or(Color32::from_rgb(34, 36, 42), |p| paint_of(p.name));
    rounded_vgradient(ui.painter(), r, 8.0, tint.gamma_multiply(if on { 0.55 } else { 0.30 }), tint.gamma_multiply(if on { 0.30 } else { 0.16 }));
    ui.painter().rect_stroke(r, 8.0, Stroke::new(1.0, tint.gamma_multiply(0.9)), StrokeKind::Inside);
    choose_pedal(app, ui, cx, n, kind, Rect::from_min_size(r.min + vec2(6.0, 7.0), vec2(r.width() - 12.0, 26.0)));
    let Some(which) = which else {
        ui.painter().text(r.center(), Align2::CENTER_CENTER, tr("Empty"), regular(12.0), DIM.gamma_multiply(0.7));
        return;
    };
    let across = if which.knobs.len() > 4 { 3 } else { 2 };
    let rows = which.knobs.len().div_ceil(across);
    let field = Rect::from_min_max(pos2(r.left() + 3.0, r.top() + 38.0), pos2(r.right() - 3.0, r.bottom() - 40.0));
    let high = (field.height() / rows.max(1) as f32).min(92.0);
    let side = if across == 3 { 27.0 } else { 38.0 };
    for (k, (label, _)) in which.knobs.iter().enumerate().take(KNOBS) {
        let row = Rect::from_min_size(pos2(field.left(), field.top() + high * (k / across) as f32), vec2(field.width(), high));
        knob(app, ui, cx, (&id(&format!("k{}", k + 1)), called(label), ""), column(row, k % across, across), side);
    }
    if which.name == "FET 76" {
        choices(app, ui, cx, (&id("ratio"), "Ratio"), Rect::from_min_size(pos2(r.left() + 4.0, r.bottom() - 62.0), vec2(r.width() - 8.0, 20.0)));
    }
    let place = Rect::from_center_size(pos2(r.center().x, r.bottom() - 20.0), vec2(r.width() - 40.0, 24.0));
    let name = crate::localized_format!("Pedal {n} on", n = n);
    if super::press(ui, ("skunk_pedal", n), place, (tr(if on { "Switched on" } else { "Switched off" }), &name), on, cx.glow) {
        cx.set(app, &id("on"), if on { 0.0 } else { 1.0 });
        app.engine.end_merge();
    }
}

/// The list of the pedals. One that is taken starts as its author set it.
fn choose_pedal(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, n: usize, now: usize, r: Rect) {
    let name = |i: usize| i.checked_sub(1).and_then(|i| PEDALS.get(i)).map_or(tr("Empty"), |p| p.name);
    let mut picked = None;
    let mut inner = super::within(ui, r);
    let menu = egui::ComboBox::from_id_salt(("skunk_pedal_list", n)).width(r.width()).height(420.0).selected_text(name(now)).truncate().show_ui(
        &mut inner,
        |ui| {
            for i in 0..=PEDALS.len() {
                if ui.selectable_label(i == now, name(i)).clicked() {
                    picked = Some(i);
                }
            }
        },
    );
    menu.response.accessible_name(crate::localized_format!("Pedal {n}", n = n));
    let Some(i) = picked.filter(|i| *i != now) else { return };
    let mut values = vec![(format!("pedal{n}_type"), i as f32), (format!("pedal{n}_on"), 1.0)];
    if let Some(p) = i.checked_sub(1).and_then(|i| PEDALS.get(i)) {
        values.extend(p.knobs.iter().enumerate().map(|(k, (_, v))| (format!("pedal{n}_k{}", k + 1), *v)));
    }
    let values: Vec<(&str, f32)> = values.iter().map(|(id, v)| (id.as_str(), *v)).collect();
    cx.set_all(app, "pedal", &values);
    app.engine.end_merge();
}

fn cabinet(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let r = section(ui.painter(), r, "Cabinet, Microphones and Room", LIME);
    list(app, ui, cx, ("cab", "Speaker cabinet"), Rect::from_min_size(r.min + vec2(2.0, -2.0), vec2(r.width() - 4.0, 40.0)));
    let without = cx.at("cab") == NO_CABINET;
    let mics = Rect::from_min_size(r.min + vec2(0.0, 44.0), vec2(r.width(), 146.0));
    for (i, (mic, name)) in [("mica", "Mic A"), ("micb", "Mic B")].into_iter().enumerate() {
        microphone(app, ui, cx, (mic, name), column(mics, i, 2).shrink2(vec2(3.0, 0.0)));
    }
    let low = Rect::from_min_max(pos2(r.left(), mics.bottom() + 4.0), r.max);
    let cell = |i: usize| Rect::from_min_size(pos2(low.left() + 74.0 * i as f32, low.top()), vec2(72.0, low.height()));
    knob(app, ui, cx, ("mic_blend", "Blend", "0 %: microphone A alone. 100 %: B alone"), cell(0), 36.0);
    let place = Rect::from_min_size(low.min + vec2(80.0, 8.0), vec2(low.width() - 160.0, 24.0));
    key(app, ui, cx, "room_on", ("Room", "Microphones further away, in a room"), place);
    list(app, ui, cx, ("room_type", "Room Type"), Rect::from_min_size(place.left_bottom() + vec2(0.0, 3.0), vec2(place.width(), 40.0)));
    knob(
        app,
        ui,
        cx,
        ("room_level", "Room", "How loud the room is"),
        Rect::from_min_size(pos2(low.right() - 74.0, low.top()), vec2(72.0, low.height())),
        36.0,
    );
    if without {
        let words = tr("Without a cabinet, the microphones and the room have nothing to pick up");
        ui.painter().rect_filled(mics, 6.0, Color32::from_rgba_unmultiplied(20, 22, 26, 215));
        let galley = ui.painter().layout(words.to_owned(), regular(12.0), INK, mics.width() - 60.0);
        ui.painter().galley(mics.center() - galley.size() * 0.5, galley, INK);
    }
}

fn microphone(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, (mic, name): (&str, &str), r: Rect) {
    ui.painter().rect_filled(r, 6.0, Color32::from_white_alpha(8));
    let id = |what: &str| format!("{mic}_{what}");
    let top = Rect::from_min_size(r.min + vec2(5.0, 5.0), vec2(r.width() - 10.0, 22.0));
    key(app, ui, cx, &id("on"), (name, name), top.with_max_x(top.right() - 34.0));
    let turned = format!("{} : {}", tr(name), tr("Turns the polarity over"));
    key(app, ui, cx, &id("phase"), ("Ø", &turned), top.with_min_x(top.right() - 30.0));
    let row = top.translate(vec2(0.0, 26.0));
    choices(app, ui, cx, (&id("type"), name), row);
    let knobs = Rect::from_min_max(pos2(r.left(), row.bottom() + 6.0), r.max);
    let all = [("position", "Position", "From the middle of the speaker to its edge"), ("distance", "Distance", ""), ("pan", "Pan", "")];
    for (i, (what, label, tip)) in all.into_iter().enumerate() {
        knob(app, ui, cx, (&id(what), label, tip), column(knobs, i, 3), 34.0);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::tests::{value, window};
    use super::*;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn an_amplifier_brings_its_cabinet_and_its_own_controls() {
        let (mut h, track) = window(INFO.id, SIZE, show);
        assert!(h.query_by_label("Ultra Lo").is_some());
        h.get_by_label("Amplifier: Bass 300").click();
        h.run_steps(3);
        h.get_by_label_contains("Bass 800   (").click();
        h.run_steps(3);
        assert_eq!((value(&h, track, "amp"), value(&h, track, "cab")), (1.0, 2.0));
        h.get_by_label("Mid Contour").click();
        h.run_steps(3);
        assert_eq!(value(&h, track, "bass800_contour"), 1.0);
        h.state_mut().run("edit.undo", serde_json::json!({})).unwrap();
        h.state_mut().run("edit.undo", serde_json::json!({})).unwrap();
        assert_eq!((value(&h, track, "amp"), value(&h, track, "cab")), (0.0, 0.0), "one step");
    }

    #[test]
    fn a_pedal_starts_as_its_author_set_it() {
        let (mut h, track) = window(INFO.id, SIZE, show);
        h.get_by_label("Pedal 2").click();
        h.run_steps(3);
        h.get_by_label("Green 808").click();
        h.run_steps(3);
        assert_eq!((value(&h, track, "pedal2_type"), value(&h, track, "pedal2_k1")), (3.0, 5.0));
        h.get_by_label("Pedal 2 on").click();
        h.run_steps(3);
        assert_eq!(value(&h, track, "pedal2_on"), 0.0);
    }

    #[test]
    fn every_amplifier_and_every_pedal_is_drawn() {
        let (mut h, track) = window(INFO.id, SIZE, show);
        for i in 0..AMPS.len().max(PEDALS.len() + 1) {
            let set = |h: &mut egui_kittest::Harness<'_, SoundApp>, p: &str, v: usize| {
                h.state_mut().run("mix.insert_param", serde_json::json!({"track": track.0, "slot": 1, "param": p, "value": v})).unwrap();
            };
            set(&mut h, "amp", i.min(AMPS.len() - 1));
            set(&mut h, "pedal1_type", i.min(PEDALS.len()));
            h.run_steps(2);
            let amp = &AMPS[i.min(AMPS.len() - 1)];
            assert!(h.query_by_label(&format!("Amplifier: {}", amp.name)).is_some());
            assert_eq!(amp.controls().len(), amp.labels.len());
        }
    }
}
