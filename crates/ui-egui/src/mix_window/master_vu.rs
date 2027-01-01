//! The needle meter on the master strip, and the large one that comes out over the mixer while the pointer is on it. The
//! look is that of ROSS VU, <https://github.com/RickRossati/ross-vu>, copyright (C) 2026 Ricardo Rossati (Mister RickRoss),
//! GPL-3.0-or-later, drawn here after `RossVUUI.cpp`; `orion_mix::master_vu` measures as it does. Its output gain is left
//! out: this meter only watches what the master plays.

use super::StripCtx;
use crate::SoundApp;
use crate::localization::text;
use crate::theme::{bold, regular};
use crate::widgets::{rounded_vgradient, show_focus};
use egui::{Align2, Color32, Mesh, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use orion_mix::master_vu::{CALIBRATIONS, PEAKS, Reading, Settings, settings};
use serde_json::{Value, json};
use std::f32::consts::TAU;

/// The large meter, in the measures it is laid out in.
const SIZE: Vec2 = vec2(1000.0, 640.0);
const FACE: Rect = Rect { min: pos2(68.0, 94.0), max: pos2(932.0, 450.0) };
/// What the small one shows of the face: the scale and the needle, without the room at their sides.
const SMALL_FACE: Rect = Rect { min: pos2(140.0, 84.0), max: pos2(860.0, 450.0) };
const PIVOT: Pos2 = pos2(500.0, 440.0);
const SCALE: f32 = 282.0;
const NEEDLE: f32 = 324.0;
/// How far the scale goes to each side, degrees.
const SPAN: f32 = 57.0;
/// How far the needle is at +3 VU.
const FULL: f32 = 1.412_538;
const INK: Color32 = Color32::from_rgb(24, 20, 15);
const RED: Color32 = Color32::from_rgb(172, 36, 40);
const FADED: Color32 = Color32::from_rgb(120, 98, 58);
const CREAM: Color32 = Color32::from_rgb(203, 193, 172);
const DIM: Color32 = Color32::from_rgb(160, 152, 136);
const GOLD: Color32 = Color32::from_rgb(214, 196, 150);
const MARKS: [(f32, &str); 11] = [
    (-20.0, "-20"),
    (-10.0, "-10"),
    (-7.0, "-7"),
    (-5.0, "-5"),
    (-3.0, "-3"),
    (-2.0, "-2"),
    (-1.0, "-1"),
    (0.0, "0"),
    (1.0, "+1"),
    (2.0, "+2"),
    (3.0, "+3"),
];
const BETWEEN: [f32; 12] = [-15.0, -12.0, -9.0, -8.0, -6.0, -4.0, -2.5, -1.5, -0.5, 0.5, 1.5, 2.5];
const MODES: [&str; 5] = ["L+R", "LEFT", "RIGHT", "SIDE", "L | R"];
/// A name, the calibration, the response, the mode and the lamp's threshold.
const PRESETS: [(&str, usize, f32, usize, usize); 7] = [
    ("MIX BUS -18", 1, 0.5, 0, 2),
    ("TRACKING -20", 0, 1.0, 0, 0),
    ("MIX READY -14", 3, 0.5, 0, 3),
    ("MASTER -10", 5, 0.5, 0, 4),
    ("REFERENCE -12", 4, 0.5, 0, 4),
    ("STEREO L | R", 1, 0.5, 4, 2),
    ("PROGRAM SLOW", 1, 0.0, 0, 2),
];
/// What a room too low for the needle's whole length shows: the scale and the tip, as through a slot.
const LOW_FACE: Rect = Rect { min: pos2(230.0, 116.0), max: pos2(770.0, 306.0) };
/// How long the pointer rests on the small meter before the large one opens, and is off the large one before it closes.
const RESTS: f64 = 0.12;
/// The least height there is a meter in.
const LEAST: f32 = 26.0;

/// From the vertical, radians.
fn angle(needle: f32) -> f32 {
    (-SPAN + 2.0 * SPAN * (needle / FULL).clamp(0.0, 1.06)).to_radians()
}

fn angle_of(vu: f32) -> f32 {
    angle(10f32.powf(vu * 0.05))
}

fn vu(needle: f32) -> f32 {
    20.0 * needle.max(1e-4).log10()
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// The colour of the lit paper: brighter round the lamp behind it, darker along the edges.
fn paper(at: Pos2, face: Rect) -> Color32 {
    let away = |up: f32, from: f32, to: f32| ((at.distance(PIVOT - vec2(0.0, up)) - from) / (to - from)).clamp(0.0, 1.0);
    let base = mix([246.0, 231.0, 189.0], [196.0, 170.0, 118.0], away(30.0, 30.0, 540.0));
    let lit = mix(base, [255.0, 246.0, 214.0], 0.353 * (1.0 - away(60.0, 20.0, 300.0)));
    let edge = (at.x - face.left()).min(face.right() - at.x).min(at.y - face.top()).min(face.bottom() - at.y);
    let shaded = mix(lit, [66.0, 46.0, 18.0], 0.62 * (0.5 - edge / 78.0).clamp(0.0, 1.0));
    let glint = mix(shaded, [255.0; 3], 0.102 * (1.0 - (at.y - face.top()) / 26.0).clamp(0.0, 1.0));
    let [r, g, b] = glint.map(|c| c.round() as u8);
    Color32::from_rgb(r, g, b)
}

/// Where the laid out measures come on the screen.
#[derive(Clone, Copy)]
struct Sheet {
    at: Pos2,
    scale: f32,
}

impl Sheet {
    fn pos(&self, p: Pos2) -> Pos2 {
        self.at + p.to_vec2() * self.scale
    }

    fn rect(&self, r: Rect) -> Rect {
        Rect::from_min_max(self.pos(r.min), self.pos(r.max))
    }

    fn line(&self, width: f32, color: Color32) -> Stroke {
        Stroke::new((width * self.scale).max(0.7), color)
    }

    /// `away` from the pivot, at an angle from the vertical.
    fn out(&self, angle: f32, away: f32) -> Pos2 {
        self.pos(PIVOT + away * vec2(angle.sin(), -angle.cos()))
    }

    fn say(&self, p: &Painter, at: Pos2, align: Align2, words: &str, size: f32, color: Color32) {
        p.text(self.pos(at), align, words, regular(size * self.scale), color);
    }

    fn strong(&self, p: &Painter, at: Pos2, align: Align2, words: &str, size: f32, color: Color32) {
        p.text(self.pos(at), align, words, bold(size * self.scale), color);
    }
}

fn arc(p: &Painter, sheet: &Sheet, from: f32, to: f32, stroke: Stroke) {
    let points = (0..=40).map(|i| sheet.out(egui::lerp(from..=to, i as f32 / 40.0), SCALE)).collect();
    p.add(Shape::line(points, stroke));
}

/// What the scale has written on it: no more than can be read at its size.
#[derive(Clone, Copy, PartialEq)]
enum Words {
    None,
    Few,
    All,
}

/// The paper, the scale and the needles.
fn face(p: &Painter, sheet: &Sheet, face: Rect, seen: &Reading, mode: usize, words: Words) {
    let small = words != Words::All;
    let on = sheet.rect(face);
    let p = p.with_clip_rect(on.intersect(p.clip_rect()));
    let (columns, rows) = if small { (14, 10) } else { (44, 24) };
    let mut mesh = Mesh::default();
    for y in 0..=rows {
        for x in 0..=columns {
            let at = face.min + face.size() * vec2(x as f32 / columns as f32, y as f32 / rows as f32);
            mesh.colored_vertex(sheet.pos(at), paper(at, face));
        }
    }
    for y in 0..rows {
        for x in 0..columns {
            let i = y * (columns + 1) + x;
            mesh.add_triangle(i, i + 1, i + columns + 1);
            mesh.add_triangle(i + 1, i + columns + 1, i + columns + 2);
        }
    }
    p.add(mesh);
    let bolder = if small { 1.7 } else { 1.0 };
    arc(&p, sheet, angle_of(-24.0), angle_of(0.0), sheet.line(2.4 * bolder, INK));
    arc(&p, sheet, angle_of(0.0), angle_of(3.0), sheet.line(5.0 * bolder, RED));
    if !small {
        for v in BETWEEN {
            let (ink, wide) = if v >= 0.0 { (RED, 2.6) } else { (INK, 1.8) };
            p.line_segment([sheet.out(angle_of(v), SCALE), sheet.out(angle_of(v), 300.0)], sheet.line(wide, ink));
        }
    }
    for (v, name) in MARKS {
        let ink = if v >= 0.0 { RED } else { INK };
        let named = !small || (words == Words::Few && matches!(name, "-20" | "-7" | "-3" | "0" | "+3") && on.width() > 70.0);
        if named || !small {
            let wide = if v >= 0.0 { 4.2 } else { 3.2 };
            p.line_segment([sheet.out(angle_of(v), SCALE), sheet.out(angle_of(v), 312.0)], sheet.line(wide * bolder, ink));
        }
        if named {
            let (away, size) = if small { (344.0, 6.5) } else { (330.0, 27.0 * sheet.scale) };
            p.text(sheet.out(angle_of(v), away), Align2::CENTER_CENTER, name, regular(size), ink);
        }
    }
    if words != Words::None {
        sheet.strong(&p, pos2(PIVOT.x, 352.0), Align2::CENTER_CENTER, "VU", if small { 74.0 } else { 62.0 }, INK);
    }
    needles(&p, sheet, seen, mode, bolder);
}

fn needles(p: &Painter, sheet: &Sheet, seen: &Reading, mode: usize, bolder: f32) {
    let needle = |a: f32, [foot, tip]: [f32; 2], color: Color32, by: Vec2| {
        let side = vec2(a.cos(), a.sin()) * sheet.scale;
        let (low, high) = (sheet.out(a, -14.0) + by, sheet.out(a, NEEDLE + 4.0) + by);
        p.add(Shape::convex_polygon(vec![low - side * foot, high - side * tip, high + side * tip, low + side * foot], color, Stroke::NONE));
    };
    if mode == 4 {
        needle(angle(seen.needles[1]), [2.6 * bolder, 1.2 * bolder], Color32::from_rgba_unmultiplied(122, 88, 34, 210), Vec2::ZERO);
    }
    let a = angle(seen.needles[0]);
    needle(a, [3.6 * bolder, 1.0 * bolder], Color32::from_rgba_unmultiplied(96, 72, 32, 55), vec2(2.5, 5.0) * sheet.scale);
    needle(a, [3.6 * bolder, 1.0 * bolder], Color32::from_rgb(20, 17, 13), Vec2::ZERO);
}

/// The pin the needle turns on, over the lower edge of the face.
fn hub(p: &Painter, sheet: &Sheet, bottom: f32) {
    let foot = [vec2(-62.0, bottom - PIVOT.y), vec2(-44.0, -12.0), vec2(44.0, -12.0), vec2(62.0, bottom - PIVOT.y)];
    p.add(Shape::convex_polygon(foot.map(|v| sheet.pos(PIVOT + v)).to_vec(), Color32::from_rgb(18, 16, 14), Stroke::NONE));
    disc(p, sheet, PIVOT, 36.0, [Color32::from_rgb(126, 128, 132), Color32::from_rgb(28, 29, 32)]);
    p.circle_stroke(sheet.pos(PIVOT), 36.0 * sheet.scale, sheet.line(1.5, Color32::from_rgb(10, 10, 12)));
    disc(p, sheet, PIVOT, 22.0, [Color32::from_rgb(46, 47, 50), Color32::from_rgb(96, 98, 102)]);
    p.circle_filled(sheet.pos(PIVOT), 9.0 * sheet.scale, Color32::from_rgb(16, 16, 18));
    p.circle_filled(sheet.pos(PIVOT - vec2(2.5, 3.0)), 3.0 * sheet.scale, Color32::from_rgba_unmultiplied(120, 122, 126, 160));
}

/// A round of two colours, top and bottom.
fn disc(p: &Painter, sheet: &Sheet, at: Pos2, radius: f32, [top, bottom]: [Color32; 2]) {
    let r = Rect::from_center_size(sheet.pos(at), Vec2::splat(radius * 2.0 * sheet.scale));
    rounded_vgradient(p, r, radius * sheet.scale, top, bottom);
}

fn lamp(p: &Painter, at: Pos2, radius: f32, on: bool) {
    if on {
        for (k, strength) in [(2.4, 24), (1.8, 44), (1.3, 70)] {
            p.circle_filled(at, radius * k, Color32::from_rgba_unmultiplied(255, 40, 30, strength));
        }
    }
    let (body, core) = if on {
        (Color32::from_rgb(206, 16, 10), Color32::from_rgb(255, 150, 130))
    } else {
        (Color32::from_rgb(54, 14, 13), Color32::from_rgb(96, 30, 28))
    };
    p.circle_filled(at, radius, body);
    p.circle_filled(at - Vec2::splat(radius * 0.3), radius * 0.4, core);
    p.circle_stroke(at, radius, Stroke::new(1.0, Color32::from_rgb(12, 12, 14)));
}

fn reading(app: &SoundApp) -> Reading {
    if app.player().is_some() { app.meter_snapshot.vu } else { Reading::default() }
}

fn readout(seen: &Reading, mode: usize) -> String {
    let one = |needle: f32| if vu(needle) > -39.0 { format!("{:+.1}", vu(needle)) } else { "–".to_owned() };
    match mode {
        4 => format!("L {}   R {}", one(seen.needles[0]), one(seen.needles[1])),
        _ => format!("{} VU", one(seen.needles[0])),
    }
}

/// The small meter in `r`, and the large one while it is open.
pub(super) fn show(app: &mut SoundApp, ui: &Ui, cx: &StripCtx<'_>, r: Rect) {
    if r.height() < LEAST {
        return;
    }
    let seen = reading(app);
    let set = settings(&app.engine.session().edit);
    let resp = ui.interact(r, ui.scope_id().with(("master_vu", cx.id.0)), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, crate::localized_format!("VU meter of {}", cx.track.name)));
    small(ui.painter(), r, &seen, set.mode);
    show_focus(ui.painter(), r, &resp);
    if app.player().is_some() && (seen.lamp || seen.needles.iter().any(|n| *n > 1e-3)) {
        // The needles fall back after the last block played, too.
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    }
    if stays_open(ui, &resp) {
        large(app, ui, &resp, &seen, &set);
    }
}

/// While there is height for it, a line with the reading and the lamp goes under the dial.
fn small(p: &Painter, r: Rect, seen: &Reading, mode: usize) {
    rounded_vgradient(p, r, 3.0, Color32::from_rgb(44, 44, 49), Color32::from_rgb(9, 9, 11));
    p.rect_stroke(r, 3.0, Stroke::new(1.0, Color32::from_rgb(8, 8, 10)), StrokeKind::Inside);
    let inner = r.shrink(3.0);
    let ratio = SMALL_FACE.height() / SMALL_FACE.width();
    let foot = if inner.height() >= inner.width() * ratio + 13.0 { 13.0 } else { 0.0 };
    let room = Rect::from_min_max(inner.min, inner.max - vec2(0.0, foot));
    let low = room.height() < room.width() * 0.42;
    let kept = if low { LOW_FACE } else { SMALL_FACE };
    let scale = (room.width() / kept.width()).min(room.height() / kept.height());
    // The paper fills the room; the scale and the needle stand in its middle, on its lower edge.
    let shown = Rect::from_min_max(
        pos2(PIVOT.x - room.width() / scale * 0.5, kept.bottom() - room.height() / scale),
        pos2(PIVOT.x + room.width() / scale * 0.5, kept.bottom()),
    );
    let sheet = Sheet { at: room.min - shown.min.to_vec2() * scale, scale };
    face(p, &sheet, shown, seen, mode, if low { Words::None } else { Words::Few });
    let clipped = p.with_clip_rect(room.intersect(p.clip_rect()));
    if !low {
        hub(&clipped, &sheet, SMALL_FACE.bottom());
    }
    p.rect_stroke(room, 0.0, Stroke::new(1.0, Color32::from_black_alpha(150)), StrokeKind::Inside);
    if foot > 0.0 {
        let line = Rect::from_min_max(pos2(inner.left(), room.bottom()), inner.max);
        lamp(p, pos2(line.right() - 6.0, line.center().y + 1.0), 3.0, seen.lamp);
        if line.width() > 56.0 {
            let words = if mode == 4 {
                format!("{:+.0} | {:+.0}", vu(seen.needles[0]).max(-40.0), vu(seen.needles[1]).max(-40.0))
            } else {
                readout(seen, mode)
            };
            p.text(pos2(line.left() + 3.0, line.center().y + 1.0), Align2::LEFT_CENTER, words, regular(9.0), GOLD);
        }
    }
}

/// Whether the large meter is open, kept between frames.
#[derive(Clone, Copy, Default)]
struct Open {
    open: bool,
    /// Opened from the keyboard: it stays until the key is pressed again, or Escape.
    held: bool,
    /// When the pointer last changed its mind about it.
    since: f64,
    over: bool,
    place: Option<Rect>,
}

fn memory(ui: &Ui) -> egui::Id {
    ui.scope_id().with("master_vu_open")
}

fn stays_open(ui: &Ui, resp: &Response) -> bool {
    let id = memory(ui).with(resp.id);
    let mut state: Open = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let (now, pointer, held_down, escape) = ui.input(|i| (i.time, i.pointer.hover_pos(), i.pointer.any_down(), i.key_pressed(egui::Key::Escape)));
    let inside = state.open && pointer.is_some_and(|p| state.place.is_some_and(|r| r.expand(4.0).contains(p)));
    let over = resp.hovered() || inside;
    if over != state.over {
        state.over = over;
        state.since = now;
    }
    if resp.clicked() {
        // By pointer it is open already, or about to be.
        let by_key = !resp.hovered();
        state.open = !(by_key && state.open);
        state.held = by_key && state.open;
    } else if now - state.since >= RESTS {
        // A knob being turned keeps it open, wherever the pointer goes.
        state.open = if state.open { over || state.held || held_down } else { over && !held_down };
    } else {
        ui.ctx().request_repaint_after_secs((RESTS - (now - state.since)).max(0.0) as f32 + 0.01);
    }
    if escape && state.open {
        state = Open { since: now, over, ..Open::default() };
    }
    ui.data_mut(|d| d.insert_temp(id, state));
    state.open
}

/// Over the small one, as far as the window has the room.
fn large(app: &mut SoundApp, ui: &Ui, small: &Response, seen: &Reading, set: &Settings) {
    let screen = ui.ctx().content_rect().shrink(8.0);
    let scale = (screen.width() / SIZE.x).min(screen.height() / SIZE.y).min(0.72);
    let size = SIZE * scale;
    let centre = small.rect.center() - size * 0.5;
    let at = pos2(centre.x.min(screen.right() - size.x).max(screen.left()), centre.y.min(screen.bottom() - size.y).max(screen.top()));
    let id = memory(ui).with(small.id);
    let place = Rect::from_min_size(at, size);
    ui.data_mut(|d| d.get_temp_mut_or_default::<Open>(id).place = Some(place));
    egui::Area::new(id.with("large")).order(egui::Order::Foreground).fixed_pos(at).constrain(false).show(ui.ctx(), |ui| {
        let (r, _) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let sheet = Sheet { at: r.min, scale };
        let p = ui.painter().clone();
        p.add(egui::Shadow { offset: [0, 8], blur: 26, spread: 2, color: Color32::from_black_alpha(150) }.as_shape(r, 8.0));
        chassis(&p, &sheet, r);
        face(&p, &sheet, FACE, seen, set.mode, Words::All);
        hub(&p, &sheet, FACE.bottom());
        p.rect_stroke(sheet.rect(FACE), 2.0, sheet.line(1.5, Color32::from_black_alpha(90)), StrokeKind::Inside);
        readings(app, ui, &sheet, seen, set);
        presets(app, ui, &sheet, set);
        controls(app, ui, &sheet, seen, set);
    });
}

fn chassis(p: &Painter, sheet: &Sheet, r: Rect) {
    rounded_vgradient(p, r, 6.0, Color32::from_rgb(28, 28, 32), Color32::from_rgb(12, 12, 14));
    p.rect_stroke(r, 6.0, Stroke::new(1.0, Color32::from_rgb(58, 58, 64)), StrokeKind::Inside);
    let plate = Rect::from_min_max(pos2(20.0, 18.0), pos2(980.0, 622.0));
    p.rect(sheet.rect(plate), 4.0, Color32::from_rgb(15, 15, 17), Stroke::new(1.0, Color32::from_rgb(4, 4, 5)), StrokeKind::Inside);
    let frame = sheet.rect(Rect::from_min_size(pos2(50.0, 76.0), vec2(900.0, 392.0)));
    rounded_vgradient(p, frame, 14.0 * sheet.scale, Color32::from_rgb(44, 44, 49), Color32::from_rgb(9, 9, 11));
    p.rect_stroke(frame, 14.0 * sheet.scale, Stroke::new(1.0, Color32::from_rgb(70, 70, 78)), StrokeKind::Inside);
    p.rect_filled(sheet.rect(Rect::from_min_size(pos2(62.0, 88.0), vec2(876.0, 368.0))), 8.0 * sheet.scale, Color32::from_rgb(6, 6, 7));
    sheet.strong(p, pos2(62.0, 50.0), Align2::LEFT_CENTER, "ROSS VU", 30.0, Color32::from_rgb(233, 221, 194));
    sheet.say(p, pos2(938.0, 50.0), Align2::RIGHT_CENTER, text("Master output"), 16.0, Color32::from_rgb(139, 133, 119));
    for x in [275.0, 500.0, 725.0] {
        p.vline(
            sheet.pos(pos2(x, 0.0)).x,
            sheet.pos(pos2(0.0, 486.0)).y..=sheet.pos(pos2(0.0, 612.0)).y,
            Stroke::new(1.0, Color32::from_rgb(52, 52, 58)),
        );
    }
}

fn change(app: &mut SoundApp, name: &str, value: impl Into<Value>) {
    let _ = app.run("mix.master_vu", json!({name: value.into()}));
}

/// A part that takes clicks, in the laid out measures.
fn part(ui: &Ui, sheet: &Sheet, name: &'static str, r: Rect, label: &str, value: &str) -> Response {
    let resp = ui.interact(sheet.rect(r), ui.scope_id().with(name), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{label} : {value}")));
    show_focus(ui.painter(), sheet.rect(r), &resp);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// What is written on the face: the mode, which a click changes, the level and the true peak.
fn readings(app: &mut SoundApp, ui: &Ui, sheet: &Sheet, seen: &Reading, set: &Settings) {
    let p = ui.painter();
    let frame = Rect::from_min_size(pos2(86.0, 394.0), vec2(104.0, 28.0));
    let mode = text(MODES.get(set.mode).copied().unwrap_or_default());
    let resp = part(ui, sheet, "mode", frame, text("Channels measured"), mode);
    let lit = resp.hovered();
    let ink = Color32::from_rgb(90, 70, 34);
    p.rect(sheet.rect(frame), 2.0, ink.gamma_multiply(if lit { 0.16 } else { 0.06 }), Stroke::new(1.0, ink.gamma_multiply(0.45)), StrokeKind::Inside);
    sheet.strong(p, frame.center(), Align2::CENTER_CENTER, mode, 16.0, if lit { ink } else { FADED });
    if resp.clicked() {
        change(app, "mode", (set.mode + 1) % MODES.len());
    }
    sheet.say(p, pos2(88.0, 436.0), Align2::LEFT_CENTER, &readout(seen, set.mode), 17.0, FADED);
    let peak = if seen.true_peak > -89.0 { format!("{:+.1} dBTP", seen.true_peak) } else { "–".to_owned() };
    let words = crate::localized_format!("TRUE PEAK {peak}", peak = peak);
    sheet.say(p, pos2(912.0, 436.0), Align2::RIGHT_CENTER, &words, 17.0, if seen.true_peak > -0.1 { RED } else { FADED });
}

fn presets(app: &mut SoundApp, ui: &Ui, sheet: &Sheet, set: &Settings) {
    let p = ui.painter();
    let same = |(_, calibration, response, mode, peak): &(&str, usize, f32, usize, usize)| {
        (*calibration, *mode, *peak) == (set.calibration, set.mode, set.peak) && (response - set.response).abs() < 0.005
    };
    let now = PRESETS.iter().position(same);
    let rail = Rect::from_min_max(pos2(364.0, 32.0), pos2(636.0, 68.0));
    p.rect(sheet.rect(rail), 3.0, Color32::from_black_alpha(70), Stroke::new(1.0, Color32::from_rgb(56, 54, 50)), StrokeKind::Inside);
    let name = now.and_then(|i| PRESETS.get(i)).map_or(text("CUSTOM"), |p| text(p.0));
    sheet.strong(p, rail.center(), Align2::CENTER_CENTER, name, 15.0, if now.is_some() { GOLD } else { DIM });
    for (id, back, label) in [("before", true, "Previous preset"), ("after", false, "Next preset")] {
        let x = if back { rail.left() } else { rail.right() - 36.0 };
        let key = Rect::from_min_size(pos2(x, rail.top()), vec2(36.0, 36.0));
        let resp = part(ui, sheet, id, key, text(label), name);
        let (c, d) = (key.center(), if back { -4.0 } else { 4.0 });
        let points = [vec2(-d, -7.0), vec2(d, 0.0), vec2(-d, 7.0)].map(|v| sheet.pos(c + v)).to_vec();
        p.line(points, sheet.line(2.2, if resp.hovered() { GOLD } else { DIM }));
        if resp.clicked() {
            let n = PRESETS.len();
            let to = now.map_or(0, |i| (i + if back { n - 1 } else { 1 }) % n);
            if let Some((_, calibration, response, mode, peak)) = PRESETS.get(to) {
                let _ = app.run("mix.master_vu", json!({"calibration": calibration, "response": response, "mode": mode, "peak": peak}));
            }
        }
    }
}

fn controls(app: &mut SoundApp, ui: &Ui, sheet: &Sheet, seen: &Reading, set: &Settings) {
    const ROW: f32 = 548.0;
    let p = ui.painter();
    let named = |x: f32, name: &str, value: &str| {
        sheet.say(p, pos2(x, 496.0), Align2::CENTER_CENTER, name, 16.0, CREAM);
        sheet.say(p, pos2(x, 604.0), Align2::CENTER_CENTER, value, 15.0, DIM);
    };
    let button = |x: f32| Rect::from_center_size(pos2(x, ROW), Vec2::splat(56.0));

    let level = format!("0 VU = {:.0} dBFS", CALIBRATIONS.get(set.calibration).copied().unwrap_or_default());
    named(162.0, text("CALIBRATION"), &level);
    let resp = part(ui, sheet, "calibration", button(162.0), text("CALIBRATION"), &level);
    disc(p, sheet, pos2(162.0, ROW), 19.0, [Color32::from_rgb(70, 70, 76), Color32::from_rgb(15, 15, 17)]);
    p.circle_stroke(
        sheet.pos(pos2(162.0, ROW)),
        19.0 * sheet.scale,
        sheet.line(1.4, if resp.hovered() { GOLD } else { Color32::from_rgb(74, 74, 80) }),
    );
    p.circle_filled(sheet.pos(pos2(162.0, ROW - 8.0)), 3.2 * sheet.scale, GOLD);
    if resp.clicked() {
        change(app, "calibration", (set.calibration + 1) % CALIBRATIONS.len());
    }

    named(387.0, text("RESPONSE"), &format!("{:.0} ms", set.seconds() * 1000.0));
    if let Some(v) = knob(ui, sheet, "response", pos2(387.0, ROW), text("RESPONSE"), set.response, 0.5) {
        change(app, "response", f64::from(v));
    }

    let level = format!("{} dBTP", PEAKS.get(set.peak).copied().unwrap_or_default());
    named(612.0, text("PEAK"), &level);
    let resp = part(ui, sheet, "peak", button(612.0), text("PEAK"), &level);
    lamp(p, sheet.pos(pos2(612.0, ROW)), 15.0 * sheet.scale, seen.lamp);
    if resp.hovered() {
        p.circle_stroke(sheet.pos(pos2(612.0, ROW)), 19.0 * sheet.scale, sheet.line(1.4, GOLD));
    }
    if resp.clicked() {
        change(app, "peak", (set.peak + 1) % PEAKS.len());
    }

    named(837.0, text("INPUT"), &format!("{:+.1} dB", set.input));
    if let Some(v) = knob(ui, sheet, "input", pos2(837.0, ROW), text("INPUT"), (set.input + 24.0) / 48.0, 0.5) {
        change(app, "input_db", f64::from((v * 48.0 - 24.0).clamp(-24.0, 24.0)));
    }
}

/// A knob from 0 to 1: dragged up and down, turned with the wheel or the arrow keys, and back to `plain` by a double-click.
/// Its new place when it has one.
fn knob(ui: &Ui, sheet: &Sheet, id: &'static str, at: Pos2, label: &str, now: f32, plain: f32) -> Option<f32> {
    let round = Rect::from_center_size(sheet.pos(at), Vec2::splat(84.0 * sheet.scale));
    let resp = ui.interact(round, ui.scope_id().with(id), Sense::click_and_drag());
    resp.widget_info(|| egui::WidgetInfo::slider(true, f64::from(now), label));
    let mut to = now;
    if resp.dragged() {
        let fine = ui.input(|i| i.modifiers.shift || i.modifiers.command);
        to -= resp.drag_delta().y / sheet.scale / 220.0 * if fine { 0.2 } else { 1.0 };
    }
    if resp.hovered() {
        to += ui.input(|i| i.smooth_scroll_delta().y) * 0.0006;
    }
    if resp.has_focus() {
        let arrows = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, arrows));
        for (key, by) in [(egui::Key::ArrowUp, 0.02), (egui::Key::ArrowRight, 0.02), (egui::Key::ArrowDown, -0.02), (egui::Key::ArrowLeft, -0.02)] {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) {
                to += by;
            }
        }
    }
    if resp.double_clicked() {
        to = plain;
    }
    let to = to.clamp(0.0, 1.0);
    let turn = |part: f32| (-140.0 + 280.0 * part).to_radians();
    let on = |angle: f32, away: f32| sheet.pos(at + away * vec2(angle.sin(), -angle.cos()));
    let p = ui.painter();
    for i in 0..11 {
        p.circle_filled(on(turn(i as f32 / 10.0), 42.0), 1.9 * sheet.scale, if i == 5 { GOLD } else { Color32::from_rgb(150, 140, 118) });
    }
    p.circle_filled(sheet.pos(at + vec2(0.0, 3.0)), 32.0 * sheet.scale, Color32::from_black_alpha(120));
    disc(p, sheet, at, 31.0, [Color32::from_rgb(58, 58, 62), Color32::from_rgb(14, 14, 16)]);
    for i in 0..40 {
        let a = TAU * i as f32 / 40.0;
        p.line_segment([on(a, 25.0), on(a, 30.5)], sheet.line(1.2, Color32::from_white_alpha(if i % 2 == 0 { 50 } else { 22 })));
    }
    disc(p, sheet, at, 23.0, [Color32::from_rgb(54, 54, 58), Color32::from_rgb(18, 18, 21)]);
    let rim = if resp.hovered() || resp.dragged() { Color32::from_rgb(190, 172, 132) } else { Color32::from_rgb(78, 78, 84) };
    p.circle_stroke(sheet.pos(at), 31.0 * sheet.scale, sheet.line(1.4, rim));
    p.line_segment([on(turn(to), 6.0), on(turn(to), 26.0)], sheet.line(3.2, Color32::from_rgb(238, 234, 224)));
    show_focus(p, round, &resp);
    (to != now).then_some(to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scale_is_that_of_the_needle() {
        assert!((angle(FULL).to_degrees() - SPAN).abs() < 1e-3 && (angle(0.0).to_degrees() + SPAN).abs() < 1e-3);
        assert!((angle_of(0.0).to_degrees() - (-SPAN + 2.0 * SPAN / FULL)).abs() < 1e-3);
        assert!(MARKS.windows(2).all(|m| angle_of(m[0].0) < angle_of(m[1].0)));
    }

    #[test]
    fn the_first_preset_is_how_it_starts() {
        let plain = Settings::default();
        let (_, calibration, response, mode, peak) = PRESETS[0];
        assert_eq!((calibration, response, mode, peak), (plain.calibration, plain.response, plain.mode, plain.peak));
        assert_eq!(MODES.len(), orion_mix::master_vu::MODES.len());
    }
}
