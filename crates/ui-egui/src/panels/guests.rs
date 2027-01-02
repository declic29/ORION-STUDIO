//! The windows of the effects of other authors (`orion_dsp::plugins::guests`), and what they share: knobs, keys, lists, bars
//! and curves on a dark chassis that is the same in every theme.
//!
//! Every change goes through `mix.insert_param` and `mix.insert_params`, so it undoes, automates and scripts like any edit.

pub(super) mod headphones;
pub(super) mod mastering;
pub(super) mod skunk;
pub(super) mod tube;
pub(super) mod vintage_preamp;
pub(super) mod voice;

use super::chassis::{dress, face, turned, within};
use crate::SoundApp;
use crate::localization::text as tr;
use crate::theme::{bold, regular};
use crate::widgets::{rounded_vgradient, show_focus};
use egui::{Align2, Color32, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use orion_dsp::plugins::guests::Preset;
use orion_dsp::plugins::live::{Live, live};
use orion_dsp::{ParamInfo, PluginInfo, Unit};
use orion_model::{Insert, TrackId};
use serde_json::{Value, json};
use std::sync::Arc;

/// Pictures a second while it plays.
const RATE: u64 = 30;
const INK: Color32 = Color32::from_rgb(232, 235, 240);
const DIM: Color32 = Color32::from_rgb(146, 152, 164);
const HOT: Color32 = Color32::from_rgb(255, 84, 72);
const GOOD: Color32 = Color32::from_rgb(92, 212, 120);
const WARM: Color32 = Color32::from_rgb(246, 188, 62);

/// One window, for one frame.
struct Cx<'a> {
    tid: TrackId,
    slot: usize,
    ins: &'a Insert,
    info: &'static PluginInfo,
    live: Option<Arc<Live>>,
    /// The colour its controls are lit in.
    glow: Color32,
    /// How a value is read.
    shown: fn(&ParamInfo, f32) -> String,
}

impl<'a> Cx<'a> {
    fn new((tid, slot): (TrackId, usize), ins: &'a Insert, info: &'static PluginInfo, glow: Color32, shown: fn(&ParamInfo, f32) -> String) -> Self {
        Self { tid, slot, ins, info, live: live(info.id, tid.0, slot), glow, shown }
    }

    fn v(&self, id: &str) -> f32 {
        self.ins.params.get(id).copied().or_else(|| self.info.param(id).map(|p| p.default)).unwrap_or(0.0)
    }

    fn on(&self, id: &str) -> bool {
        self.v(id) >= 0.5
    }

    fn at(&self, id: &str) -> usize {
        self.v(id).round().max(0.0) as usize
    }

    /// One of the values that the playing effect shows.
    fn seen(&self, i: usize) -> f32 {
        self.live.as_ref().map_or(0.0, |l| l.value(i))
    }

    fn set(&self, app: &mut SoundApp, id: &str, value: f32) {
        self.set_all(app, id, &[(id, value)]);
    }

    /// Sets several at once; those with one `name` in a row are one step to undo.
    fn set_all(&self, app: &mut SoundApp, name: &str, values: &[(&str, f32)]) {
        let all: serde_json::Map<String, Value> = values.iter().map(|(id, v)| ((*id).to_owned(), json!(v))).collect();
        let p = json!({"track": self.tid.0, "slot": self.slot, "params": all});
        if let Err(e) = app.engine.execute_merged("mix.insert_params", &p, &format!("{}:{}:{}:{name}", self.info.id, self.tid.0, self.slot)) {
            app.ui.say(crate::localization::error_text(&e.to_string()));
        }
    }
}

/// Lays the chassis out, `size` large and in the look of the effect, and has it drawn again while it plays.
fn chassis(ui: &mut Ui, cx: &Cx<'_>, size: egui::Vec2, [top, bottom]: [Color32; 2], add: impl FnOnce(&mut Ui, Rect)) {
    egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
        dress(ui);
        ui.visuals_mut().selection.bg_fill = cx.glow.gamma_multiply(0.45);
        let (r, _) = ui.allocate_exact_size(size, Sense::hover());
        rounded_vgradient(ui.painter(), r, 8.0, top, bottom);
        add(ui, r);
    });
    if cx.live.is_some() {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(1000 / RATE));
    }
}

/// A section: a frame, and its title over a line in the colour of the effect.
fn section(p: &Painter, r: Rect, title: &str, glow: Color32) -> Rect {
    p.rect(r, 7.0, Color32::from_black_alpha(80), Stroke::new(1.0, Color32::from_white_alpha(16)), StrokeKind::Inside);
    p.text(r.min + vec2(12.0, 14.0), Align2::LEFT_CENTER, tr(title).to_uppercase(), bold(11.5), glow);
    p.hline(r.left() + 12.0..=r.left() + 40.0, r.top() + 25.0, Stroke::new(1.5, glow.gamma_multiply(0.7)));
    Rect::from_min_max(r.min + vec2(8.0, 30.0), r.max - vec2(8.0, 6.0))
}

/// `r` in `n` equal columns: column `i`.
fn column(r: Rect, i: usize, n: usize) -> Rect {
    let wide = r.width() / n.max(1) as f32;
    Rect::from_min_size(pos2(r.left() + wide * i as f32, r.top()), vec2(wide, r.height()))
}

/// The number a value is read as, in the unit without a prefix.
fn number(text: &str) -> Option<f64> {
    let text = text.trim().to_lowercase().replace(',', ".").replace('\u{2212}', "-");
    let from = text.find(|c: char| c.is_ascii_digit() || c == '-' || c == '.')?;
    let rest = &text[from..];
    let to = rest.find(|c: char| !(c.is_ascii_digit() || matches!(c, '-' | '.'))).unwrap_or(rest.len());
    let v: f64 = rest[..to].parse().ok()?;
    let unit = rest[to..].trim();
    let times = if unit.starts_with('k') {
        1000.0
    } else if unit.starts_with("ms") {
        0.001
    } else {
        1.0
    };
    Some(v * times)
}

/// The value that reads as what was typed. `shown` rises with the value, whatever the scale it is read on.
fn typed(p: &ParamInfo, shown: fn(&ParamInfo, f32) -> String, text: &str) -> Option<f64> {
    let mut want = number(text)?;
    // Without a unit it is the one shown.
    if !text.chars().any(char::is_alphabetic) && shown(p, p.from_normalized(0.5)).contains("ms") {
        want *= 0.001;
    }
    // Where what is read stops being below it, and where it goes over: the middle of what reads the same.
    let edge = |under: &dyn Fn(f64) -> bool| {
        let (mut low, mut high) = (0.0f32, 1.0f32);
        for _ in 0..40 {
            let middle = 0.5 * (low + high);
            // What has no number (silence) is below every one.
            if number(&shown(p, p.from_normalized(middle))).is_none_or(under) {
                low = middle;
            } else {
                high = middle;
            }
        }
        0.5 * (low + high)
    };
    let (first, last) = (edge(&|v| v < want), edge(&|v| v <= want));
    Some(f64::from(p.from_normalized(0.5 * (first + last))))
}

/// A knob with its name above it and its value below, which is typed too.
fn knob(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, (id, name, tip): (&str, &str, &str), cell: Rect, side: f32) {
    let lit = bare_knob(app, ui, cx, (id, name, tip), cell, side);
    let top = pos2(cell.center().x, cell.center().y - 1.0 - side * 0.5 - 9.0);
    let size = fitting(ui.painter(), tr(name), regular(11.0), cell.width() - 2.0, 7.5);
    ui.painter().text(top, Align2::CENTER_CENTER, tr(name), regular(size), if lit { INK } else { DIM });
}

/// The same without its name; whether the pointer has it.
fn bare_knob(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, (id, name, tip): (&str, &str, &str), cell: Rect, side: f32) -> bool {
    let Some(p) = cx.info.param(id) else { return false };
    let round = Rect::from_center_size(cell.center() - vec2(0.0, 1.0), egui::Vec2::splat(side));
    let resp = ui.interact(round, ui.scope_id().with(("guest_knob", id)), Sense::click_and_drag());
    let v = cx.v(id);
    resp.widget_info(|| egui::WidgetInfo::slider(true, f64::from(v), tr(name)));
    crate::widgets::say_value(&resp, || (cx.shown)(p, v));
    let lit = resp.hovered() || resp.dragged();
    let mut x = turned(ui, p, &resp, v);
    face(ui.painter(), round, p.to_normalized(x), cx.glow);
    show_focus(ui.painter(), round, &resp);
    let mut value = f64::from(x);
    let field = Rect::from_center_size(pos2(cell.center().x, round.bottom() + 12.0), vec2((cell.width() - 4.0).min(74.0), 18.0));
    let drag = egui::DragValue::new(&mut value)
        .range(f64::from(p.min)..=f64::from(p.max))
        .speed(f64::from(p.max - p.min) * 0.003)
        .custom_formatter(|v, _| (cx.shown)(p, v as f32))
        .custom_parser(|t| typed(p, cx.shown, t));
    let field = within(ui, field).add_sized(field.size(), drag).accessible_name(crate::localized_format!("{name}, value", name = tr(name)));
    if field.changed() {
        x = p.clamp(value as f32);
    }
    if x != v {
        cx.set(app, id, x);
    }
    if resp.drag_stopped() || resp.double_clicked() || field.drag_stopped() || field.lost_focus() {
        app.engine.end_merge();
    }
    if !tip.is_empty() && !resp.dragged() {
        resp.on_hover_text(tr(tip));
    }
    lit
}

/// A key that is lit while its parameter is on. `names`: on it, and for who can't see it.
fn key(app: &mut SoundApp, ui: &Ui, cx: &Cx<'_>, id: &str, (short, name): (&str, &str), r: Rect) {
    let on = cx.on(id);
    if press(ui, ("guest_key", id), r, (tr(short), tr(name)), on, cx.glow) {
        cx.set(app, id, if on { 0.0 } else { 1.0 });
        app.engine.end_merge();
    }
}

/// A key, whether it was pressed.
fn press(ui: &Ui, id: impl std::hash::Hash + std::fmt::Debug, r: Rect, (short, name): (&str, &str), on: bool, glow: Color32) -> bool {
    let resp = ui.interact(r, ui.scope_id().with(id), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, name));
    let p = ui.painter();
    let round = 5.0;
    if on {
        p.rect_filled(r.expand(2.0), round + 2.0, glow.gamma_multiply(0.16));
        rounded_vgradient(p, r, round, glow.lerp_to_gamma(Color32::WHITE, 0.22), glow.lerp_to_gamma(Color32::BLACK, 0.18));
    } else {
        let face = if resp.hovered() { Color32::from_rgb(58, 61, 70) } else { Color32::from_rgb(40, 43, 51) };
        rounded_vgradient(p, r, round, face, face.lerp_to_gamma(Color32::BLACK, 0.25));
    }
    p.rect_stroke(r, round, Stroke::new(1.0, Color32::from_white_alpha(26)), StrokeKind::Inside);
    let ink = if on { Color32::from_rgb(14, 16, 20) } else { INK };
    fitted(p, r, short, 11.0, ink);
    show_focus(p, r, &resp);
    let clicked = resp.clicked();
    if short != name {
        resp.on_hover_text(name);
    }
    clicked
}

/// The size at which `text` in `font` is no wider than `room`, though never under `least`.
fn fitting(p: &Painter, text: &str, font: egui::FontId, room: f32, least: f32) -> f32 {
    let size = font.size;
    let wide = p.layout_no_wrap(text.to_owned(), font, INK).size().x;
    (size * (room / wide.max(1.0)).min(1.0)).max(least)
}

/// Words in the middle of a key, smaller where they wouldn't fit.
fn fitted(p: &Painter, r: Rect, text: &str, size: f32, ink: Color32) {
    let size = fitting(p, text, bold(size), r.width() - 8.0, 8.0);
    p.with_clip_rect(r).text(r.center(), Align2::CENTER_CENTER, text, bold(size), ink);
}

/// A row of keys of which one is lit: the choices of a parameter.
fn choices(app: &mut SoundApp, ui: &Ui, cx: &Cx<'_>, (id, name): (&str, &str), r: Rect) {
    let all = cx.info.param(id).map_or(&[][..], |p| p.choices);
    let now = cx.at(id);
    for (i, c) in all.iter().enumerate() {
        let full = format!("{} : {}", tr(name), tr(c));
        if press(ui, ("guest_choice", id, i), column(r, i, all.len()).shrink2(vec2(1.5, 0.0)), (tr(c), &full), i == now, cx.glow) && i != now {
            cx.set(app, id, i as f32);
            app.engine.end_merge();
        }
    }
}

/// A list of the choices of a parameter, with its name above it.
fn list(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, (id, name): (&str, &str), r: Rect) {
    let all = cx.info.param(id).map_or(&[][..], |p| p.choices);
    let now = cx.at(id);
    ui.painter().text(r.min + vec2(1.0, 6.0), Align2::LEFT_CENTER, tr(name), regular(11.0), DIM);
    let mut picked = None;
    let mut inner = within(ui, r.with_min_y(r.top() + 15.0));
    let shown = tr(all.get(now).copied().unwrap_or_default());
    let menu = egui::ComboBox::from_id_salt(("guest_list", id)).width(r.width()).selected_text(shown).truncate().show_ui(&mut inner, |ui| {
        for (i, c) in all.iter().enumerate() {
            if ui.selectable_label(i == now, tr(c)).clicked() {
                picked = Some(i);
            }
        }
    });
    menu.response.accessible_name(tr(name));
    if let Some(i) = picked.filter(|i| *i != now) {
        cx.set(app, id, i as f32);
        app.engine.end_merge();
    }
}

/// The presets: the one before, the list, the one after. `kept`: the parameters they leave as they are.
fn presets(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, all: &'static [Preset], kept: &[&str], r: Rect) {
    let of = |p: &Preset, info: &ParamInfo| p.values.iter().find(|(id, _)| *id == info.id).map_or(info.default, |(_, v)| *v);
    let theirs = |info: &&ParamInfo| !kept.contains(&info.id);
    let same = |p: &&Preset| {
        cx.info.params.iter().filter(theirs).all(|info| (cx.v(info.id) - of(p, info)).abs() <= 1e-4 * (1.0 + info.max.abs().max(info.min.abs())))
    };
    let now = all.iter().position(|p| same(&p));
    let n = all.len().max(1);
    let p = ui.painter();
    p.rect(r, r.height() * 0.5, Color32::from_rgb(12, 14, 18), Stroke::new(1.0, Color32::from_white_alpha(26)), StrokeKind::Inside);
    let mut picked = None;
    let side = vec2(28.0, r.height());
    for (left, name) in [(true, "Previous preset"), (false, "Next preset")] {
        let place = if left { Rect::from_min_size(r.min, side) } else { Rect::from_min_size(pos2(r.right() - side.x, r.top()), side) };
        let resp = ui.interact(place, ui.scope_id().with(("guest_step", left)), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr(name)));
        let (c, d) = (place.center(), if left { -3.0 } else { 3.0 });
        ui.painter().line(vec![c + vec2(-d, -5.0), c + vec2(d, 0.0), c + vec2(-d, 5.0)], Stroke::new(1.6, if resp.hovered() { INK } else { DIM }));
        show_focus(ui.painter(), place, &resp);
        if resp.clicked() {
            picked = Some(now.map_or(0, |i| (i + if left { n - 1 } else { 1 }) % n));
        }
    }
    let shown = now.and_then(|i| all.get(i)).map_or(tr("Presets"), |p| tr(p.name));
    let mut middle = within(ui, r.shrink2(vec2(30.0, 2.0)));
    let size = middle.available_size();
    let open = middle.add_sized(size, egui::Button::new(egui::RichText::new(shown).font(bold(12.0)).color(INK)).frame(false).truncate());
    egui::Popup::menu(&open).show(|ui| {
        for (i, p) in all.iter().enumerate() {
            if ui.selectable_label(now == Some(i), tr(p.name)).clicked() {
                picked = Some(i);
                ui.close();
            }
        }
    });
    if let Some(p) = picked.and_then(|i| all.get(i)) {
        let values: Vec<(&str, f32)> = cx.info.params.iter().filter(theirs).map(|info| (info.id, of(p, info))).collect();
        cx.set_all(app, "preset", &values);
        app.engine.end_merge();
    }
}

/// How something stands between 0 and 1, in small lamps that go from green to red.
fn lamps(p: &Painter, r: Rect, at: f32, tint: impl Fn(f32) -> Color32) {
    let n = (r.width() / 9.0).floor().max(1.0) as usize;
    let wide = r.width() / n as f32;
    for i in 0..n {
        let part = (i as f32 + 0.5) / n as f32;
        let lamp = Rect::from_min_size(pos2(r.left() + wide * i as f32, r.top()), vec2(wide - 2.0, r.height()));
        p.rect_filled(lamp, 1.5, tint(part).gamma_multiply(if at >= part { 1.0 } else { 0.14 }));
    }
}

fn level_tint(part: f32) -> Color32 {
    if part > 0.93 {
        HOT
    } else if part > 0.78 {
        WARM
    } else {
        GOOD
    }
}

/// Two levels that fall back slowly, kept from frame to frame.
fn falling(ui: &Ui, cx: &Cx<'_>, name: &'static str, now: [f32; 2]) -> [f32; 2] {
    let id = egui::Id::unique(("guest_level", name, cx.tid.0, cx.slot));
    let time = ui.input(|i| i.time);
    let (was, at): ([f32; 2], f64) = ui.data(|d| d.get_temp(id)).unwrap_or(([-144.0; 2], time));
    let fall = 28.0 * (time - at).clamp(0.0, 1.0) as f32;
    let shown = [now[0].max(was[0] - fall), now[1].max(was[1] - fall)];
    ui.data_mut(|d| d.insert_temp(id, (shown, time)));
    shown
}

/// A standing meter of two sides, from -60 dB to 0.
fn meter(p: &Painter, r: Rect, peaks: [f32; 2]) {
    let n = (r.height() / 5.0) as usize;
    let step = r.height() / n.max(1) as f32;
    let wide = (r.width() - 3.0) * 0.5;
    for (side, peak) in peaks.iter().enumerate() {
        let x = r.left() + (wide + 3.0) * side as f32;
        for i in 0..n {
            let part = (i as f32 + 0.5) / n as f32;
            let lit = (peak + 60.0) / 60.0 >= part;
            let mark = Rect::from_min_size(pos2(x, r.bottom() - step * (i as f32 + 1.0)), vec2(wide, step - 1.5));
            p.rect_filled(mark, 1.0, level_tint(part).gamma_multiply(if lit { 1.0 } else { 0.13 }));
        }
    }
}

/// A plot of levels over the frequencies.
struct Plot {
    r: Rect,
    /// The gain at its top.
    most: f32,
}

const LOW: f32 = 20.0;
const HIGH: f32 = 20_000.0;

impl Plot {
    fn x(&self, hz: f32) -> f32 {
        self.r.left() + self.r.width() * (hz.max(1.0) / LOW).ln() / (HIGH / LOW).ln()
    }

    fn hz(&self, x: f32) -> f32 {
        LOW * (HIGH / LOW).powf(((x - self.r.left()) / self.r.width()).clamp(0.0, 1.0))
    }

    fn y(&self, db: f32) -> f32 {
        self.r.center().y - db / self.most * self.r.height() * 0.5
    }

    fn db(&self, y: f32) -> f32 {
        (self.r.center().y - y) / (self.r.height() * 0.5) * self.most
    }

    fn grid(&self, p: &Painter, every: f32) {
        p.rect(self.r, 5.0, Color32::from_rgb(9, 11, 15), Stroke::new(1.0, Color32::from_white_alpha(22)), StrokeKind::Outside);
        let faint = Stroke::new(1.0, Color32::from_white_alpha(14));
        for (hz, name) in [(50.0, "50"), (100.0, "100"), (200.0, "200"), (500.0, "500"), (1e3, "1k"), (2e3, "2k"), (5e3, "5k"), (1e4, "10k")] {
            p.vline(self.x(hz), self.r.y_range(), faint);
            p.text(pos2(self.x(hz), self.r.bottom() - 7.0), Align2::CENTER_CENTER, name, regular(9.0), DIM.gamma_multiply(0.8));
        }
        let steps = (self.most / every).ceil() as i32;
        for k in -steps + 1..steps {
            let db = k as f32 * every;
            p.hline(self.r.x_range(), self.y(db), if k == 0 { Stroke::new(1.0, Color32::from_white_alpha(38)) } else { faint });
            if k != 0 {
                p.text(pos2(self.r.left() + 4.0, self.y(db)), Align2::LEFT_CENTER, format!("{db:+.0}"), regular(9.0), DIM.gamma_multiply(0.8));
            }
        }
    }

    /// The spectrum of what comes out, behind the curve.
    fn spectrum(&self, ui: &Ui, cx: &Cx<'_>, tint: Color32) {
        const N: usize = 160;
        let Some(live) = &cx.live else { return };
        let now = live.spectrum::<N>([LOW, HIGH], 4.5);
        let id = egui::Id::unique(("guest_spectrum", cx.tid.0, cx.slot));
        let (was, at): (Arc<Vec<f32>>, f64) = ui.data(|d| d.get_temp(id)).unwrap_or_else(|| (Arc::new(vec![-144.0; N]), 0.0));
        let time = ui.input(|i| i.time);
        let fall = 40.0 * (time - at).clamp(0.0, 1.0) as f32;
        let shown: Vec<f32> = now.iter().zip(was.iter()).map(|(n, w)| n.max(w - fall)).collect();
        let points: Vec<Pos2> = shown
            .iter()
            .enumerate()
            .map(|(i, db)| {
                let up = ((db + 84.0) / 84.0).clamp(0.0, 1.0);
                pos2(egui::lerp(self.r.x_range(), i as f32 / (N - 1) as f32), self.r.bottom() - up * self.r.height())
            })
            .collect();
        ui.data_mut(|d| d.insert_temp(id, (Arc::new(shown), time)));
        self.fill(ui.painter(), &points, self.r.bottom(), tint.gamma_multiply(0.22));
        ui.painter().with_clip_rect(self.r).add(egui::Shape::line(points, Stroke::new(1.0, tint.gamma_multiply(0.6))));
    }

    /// The room between a line and the height `base`.
    fn fill(&self, p: &Painter, line: &[Pos2], base: f32, tint: Color32) {
        let mut mesh = egui::Mesh::default();
        for (i, at) in line.iter().enumerate() {
            mesh.colored_vertex(*at, tint);
            mesh.colored_vertex(pos2(at.x, base), tint);
            if i > 0 {
                let k = 2 * i as u32;
                mesh.add_triangle(k - 2, k - 1, k);
                mesh.add_triangle(k - 1, k, k + 1);
            }
        }
        p.with_clip_rect(self.r).add(mesh);
    }

    fn curve(&self, p: &Painter, db: impl Fn(f32) -> f32, tint: Color32) {
        let n = (self.r.width() / 3.0) as usize;
        let points: Vec<Pos2> = (0..=n)
            .map(|i| {
                let x = egui::lerp(self.r.x_range(), i as f32 / n.max(1) as f32);
                pos2(x, self.y(db(self.hz(x)).clamp(-60.0, 60.0)))
            })
            .collect();
        self.fill(p, &points, self.y(0.0), tint.gamma_multiply(0.16));
        p.with_clip_rect(self.r).add(egui::Shape::line(points, Stroke::new(2.0, tint)));
    }

    /// A handle at a frequency and a gain, and where it was dragged to.
    fn handle(
        &self,
        ui: &Ui,
        (id, label, name): (&str, &str, &str),
        (hz, db): (f32, f32),
        tint: Color32,
        on: bool,
    ) -> (egui::Response, Option<(f32, f32)>) {
        let at = pos2(self.x(hz).clamp(self.r.left() + 9.0, self.r.right() - 9.0), self.y(db).clamp(self.r.top() + 9.0, self.r.bottom() - 9.0));
        let resp =
            ui.interact(Rect::from_center_size(at, egui::Vec2::splat(22.0)), ui.scope_id().with(("guest_handle", id)), Sense::click_and_drag());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, crate::localized_format!("{name}, on the curve", name = name)));
        let p = ui.painter();
        let tint = if on { tint } else { tint.gamma_multiply(0.45) };
        if resp.hovered() || resp.dragged() {
            p.circle_filled(at, 13.0, tint.gamma_multiply(0.25));
        }
        p.circle(at, 8.5, tint, Stroke::new(1.0, Color32::from_black_alpha(140)));
        p.text(at, Align2::CENTER_CENTER, label, bold(9.0), Color32::from_rgb(12, 14, 18));
        if resp.has_focus() {
            p.circle_stroke(at, 12.0, Stroke::new(1.5, INK));
        }
        let to = resp.interact_pointer_pos().filter(|_| resp.dragged()).map(|to| (self.hz(to.x), self.db(to.y)));
        (resp, to)
    }
}

/// A bell's gain at `hz`, and that of a shelf: analogue filters of second order.
fn bell(hz: f32, at: f32, gain: f32, q: f32) -> f32 {
    let a = 10f32.powf(gain / 40.0);
    let w = hz / at.max(1.0);
    let re = 1.0 - w * w;
    let part = |k: f32| (re * re + (w * k) * (w * k)).max(1e-12);
    10.0 * (part(a / q.max(0.05)) / part(1.0 / (a * q.max(0.05)))).log10()
}

fn shelf(hz: f32, at: f32, gain: f32, low: bool) -> f32 {
    let a = 10f32.powf(gain / 40.0);
    let w = if low { hz / at.max(1.0) } else { at / hz.max(1.0) };
    let k = a.sqrt() * std::f32::consts::SQRT_2;
    let over = (a - w * w).powi(2) + (k * w).powi(2);
    let under = (1.0 - a * w * w).powi(2) + (k * w).powi(2);
    20.0 * a.log10() + 10.0 * (over / under.max(1e-12)).log10()
}

/// Hz as they are read.
fn hertz(v: f32) -> String {
    if v >= 10_000.0 {
        format!("{:.1} kHz", v / 1000.0)
    } else if v >= 1000.0 {
        format!("{:.2} kHz", v / 1000.0)
    } else {
        format!("{v:.0} Hz")
    }
}

/// Milliseconds as they are read.
fn millis(v: f32) -> String {
    if v < 10.0 { format!("{v:.1} ms") } else { format!("{v:.0} ms") }
}

/// How the values of most of them are read.
fn plain(p: &ParamInfo, v: f32) -> String {
    match p.unit {
        Unit::Db => format!("{v:+.1} dB"),
        Unit::Hz => hertz(v),
        Unit::Ms => millis(v),
        Unit::Percent => format!("{v:.0} %"),
        Unit::Ratio => format!("{v:.1}:1"),
        Unit::Choice => tr(p.choices.get(v.round().max(0.0) as usize).copied().unwrap_or_default()).to_owned(),
        _ => format!("{v:.2}"),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(super) mod tests {
    use super::*;
    use egui_kittest::Harness;

    /// An app with the effect `id` on a new stereo track, in slot 1, and its window drawn by `show`.
    pub(super) fn window(
        id: &str,
        size: egui::Vec2,
        show: impl Fn(&mut SoundApp, &mut Ui, TrackId, usize, &Insert) + 'static,
    ) -> (Harness<'static, SoundApp>, TrackId) {
        let mut app = SoundApp::new(orion_engine::Engine::default(), None, crate::Services::default());
        let made = app.run("track.new", json!({"kind": "audio", "format": "stereo"})).unwrap();
        let track = TrackId(made["tracks"][0].as_u64().unwrap());
        app.run("mix.insert", json!({"track": track.0, "slot": 1, "plugin": id})).unwrap();
        let mut h = Harness::builder().with_context_setup(crate::framework::install_headless).with_size(size + vec2(30.0, 30.0)).build_ui_state(
            move |ui, app: &mut SoundApp| {
                crate::fonts::install(ui.ctx(), true);
                let ins = app.engine.session().track(track).unwrap().mixer.inserts[1].clone().unwrap();
                show(app, ui, track, 1, &ins);
            },
            app,
        );
        h.run_steps(3);
        (h, track)
    }

    pub(super) fn value(h: &Harness<'_, SoundApp>, track: TrackId, id: &str) -> f32 {
        let ins = h.state().engine.session().track(track).unwrap().mixer.inserts[1].clone().unwrap();
        let info = orion_dsp::plugin_info(&ins.plugin).unwrap();
        ins.params.get(id).copied().unwrap_or_else(|| info.param(id).unwrap().default)
    }

    #[test]
    fn what_is_typed_is_what_was_read() {
        let all = [
            (&orion_dsp::plugins::guests::mastering::INFO, plain as fn(&ParamInfo, f32) -> String),
            (&orion_dsp::plugins::guests::voice::INFO, voice::shown),
            (&orion_dsp::plugins::guests::tube_channel::INFO, tube::shown),
            (&orion_dsp::plugins::guests::skunk::INFO, skunk::shown),
        ];
        for (info, shown) in all {
            for p in info.params.iter().filter(|p| !matches!(p.unit, Unit::Toggle | Unit::Choice)) {
                for k in 0..=8 {
                    let text = shown(p, p.from_normalized(k as f32 / 8.0));
                    if number(&text).is_none() {
                        continue;
                    }
                    let back = p.clamp(typed(p, shown, &text).unwrap() as f32);
                    let (a, b) = (number(&shown(p, back)).unwrap(), number(&text).unwrap());
                    assert!(
                        (a - b).abs() <= 0.011 * b.abs().max(1e-3) + 0.11 * f64::from(u8::from(b.abs() > 1.0)),
                        "{}: {text} came back as {}",
                        p.id,
                        shown(p, back)
                    );
                }
            }
        }
        assert_eq!((number("4,5 kHz"), number("-12 dB"), number("mute")), (Some(4500.0), Some(-12.0), None));
    }

    #[test]
    fn the_curves_have_their_gains_where_they_should() {
        assert!((bell(1000.0, 1000.0, 6.0, 1.0) - 6.0).abs() < 1e-3 && bell(50.0, 1000.0, 6.0, 1.0).abs() < 0.1);
        assert!((shelf(5.0, 200.0, -8.0, true) + 8.0).abs() < 0.05 && shelf(18_000.0, 200.0, -8.0, true).abs() < 0.05);
        assert!((shelf(20_000.0, 1000.0, 9.0, false) - 9.0).abs() < 0.1 && (shelf(1000.0, 1000.0, 9.0, false) - 4.5).abs() < 0.05);
    }
}
