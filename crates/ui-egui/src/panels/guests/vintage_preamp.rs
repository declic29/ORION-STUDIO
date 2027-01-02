//! ORION Vintage Preamp's window: the face of NOVA or ASTRIA as its author photographed it, with its knobs, switches and
//! needle moving. Its places are those of the plug-in's `Source/GUI/Layout.h`. Bypass is the switch of the mixer strip.
//!
//! Every change goes through `mix.insert_params` and `mix.preamp`, so it undoes, automates and scripts like any edit.

mod pictures;

use super::{Cx, INK, typed, within};
use crate::SoundApp;
use crate::localization::text as tr;
use crate::panels::chassis::{dress, turned};
use crate::theme::bold;
use crate::widgets::show_focus;
use egui::{Align2, Color32, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use orion_dsp::ParamInfo;
use orion_dsp::plugins::vintage_preamp::{INFO, KEPT, METER_BEAT, METER_IN, METER_OUT, PRESETS};
use orion_model::{Insert, PREAMP_SLOT, TrackId};
use serde_json::{Value, json};
use std::time::Duration;

pub(in crate::panels) const SIZE: egui::Vec2 = vec2(1000.0, 450.0);
/// The face in its own units.
const FACE: egui::Vec2 = vec2(1200.0, 540.0);
/// From its opening size, how small and how large the window's own size makes it.
const SCALES: std::ops::RangeInclusive<f32> = 0.6..=2.0;

const METER: [f32; 4] = [60.0, 112.0, 320.0, 208.0];
const PIVOT: Pos2 = pos2(220.0, 338.0);
const DISPLAY: [f32; 4] = [408.0, 32.0, 352.0, 46.0];
/// The parameter of each knob, its middle and its radius.
const KNOBS: [(&str, Pos2, f32); 5] = [
    ("input", pos2(488.0, 214.0), 50.0),
    ("drive", pos2(676.0, 214.0), 58.0),
    ("output", pos2(872.0, 214.0), 50.0),
    ("mix", pos2(1060.0, 214.0), 50.0),
    ("load", pos2(372.0, 432.0), 34.0),
];
const SELECTOR: (Pos2, f32) = (pos2(532.0, 432.0), 34.0);
const STOPS: [f32; 4] = [-60.0, -20.0, 20.0, 60.0];
const SWITCHES: [(&str, f32); 6] =
    [("model", 98.0), ("impedance", 222.0), ("transformer", 672.0), ("analog", 776.0), ("phase", 872.0), ("autolevel", 972.0)];
const BYPASS: f32 = 1088.0;
/// The seconds something that was done stays on the display.
const SAID: f64 = 1.6;
/// What a sine of -18 dBFS comes to, which the needle shows as 0 VU.
const ZERO_VU: f32 = 0.0794;

/// The face in the window, for one frame.
struct Plate<'a> {
    cx: Cx<'a>,
    /// Where it is, and how many points one of its units is.
    r: Rect,
    k: f32,
    astria: bool,
}

impl Plate<'_> {
    fn at(&self, p: Pos2) -> Pos2 {
        self.r.min + p.to_vec2() * self.k
    }

    fn place(&self, [x, y, w, h]: [f32; 4]) -> Rect {
        Rect::from_min_size(self.at(pos2(x, y)), vec2(w, h) * self.k)
    }

    fn around(&self, c: Pos2, size: egui::Vec2) -> Rect {
        Rect::from_center_size(self.at(c), size * self.k)
    }

    fn picture(&self, ui: &Ui, name: &str) {
        pictures::face(self.astria).paint(ui.painter(), self.r, name);
    }

    fn id(&self, what: &'static str) -> egui::Id {
        egui::Id::unique(("vintage_preamp", what, self.cx.tid.0, self.cx.slot))
    }

    /// Puts words on the display for a while.
    fn say(&self, ui: &Ui, words: String) {
        let until = ui.input(|i| i.time) + SAID;
        ui.data_mut(|d| d.insert_temp(self.id("said"), (words, until)));
        ui.ctx().request_repaint_after(Duration::from_secs_f64(SAID));
    }

    fn say_value(&self, ui: &Ui, p: &ParamInfo, v: f32) {
        self.say(ui, format!("{}   {}", tr(p.name), self.value(p, v)));
    }

    /// A value as the display has it.
    fn value(&self, p: &ParamInfo, v: f32) -> String {
        let on = v >= 0.5;
        match p.id {
            "impedance" => match (self.astria, on) {
                (false, false) => "1200 Ω",
                (false, true) => "300 Ω",
                (true, false) => "150 Ω",
                (true, true) => "600 Ω",
            }
            .to_owned(),
            "phase" => tr(if on { "Inverted" } else { "Normal" }).to_owned(),
            "transformer" | "analog" | "autolevel" => tr(if on { "On" } else { "Off" }).to_owned(),
            _ => shown(p, v),
        }
    }
}

fn shown(p: &ParamInfo, v: f32) -> String {
    match p.id {
        "mix" => format!("{:.0} %", v * 100.0),
        "load" if v >= 999.5 => format!("{:.2} kΩ", v / 1000.0),
        "load" => format!("{v:.0} Ω"),
        "input" => format!("{v:+.1} dB"),
        "drive" | "output" => format!("{v:.1} dB"),
        _ => p.format(v),
    }
}

pub(in crate::panels) fn show(app: &mut SoundApp, ui: &mut Ui, tid: TrackId, slot: usize, ins: &Insert) {
    let cx = Cx::new((tid, slot), ins, &INFO, Color32::from_rgb(255, 140, 26), shown);
    egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
        dress(ui);
        let room = ui.available_size();
        let k = (room.x / FACE.x).min(room.y / FACE.y).clamp(*SCALES.start(), *SCALES.end());
        let (r, _) = ui.allocate_exact_size(FACE * k, Sense::hover());
        let plate = Plate { astria: cx.on("model"), cx, r, k };
        plate.picture(ui, "bg");
        keys(app, ui, &plate);
        for (id, x) in SWITCHES {
            switch(app, ui, &plate, id, x);
        }
        bypass(app, ui, &plate);
        for (id, c, radius) in KNOBS {
            knob(app, ui, &plate, id, c, radius);
        }
        selector(app, ui, &plate);
        meter(ui, &plate);
        display(app, ui, &plate);
    });
}

/// Something of the face that is clicked, and how it is read out.
fn press(ui: &Ui, id: impl std::hash::Hash + std::fmt::Debug, r: Rect, name: &str, on: Option<bool>) -> Response {
    let resp = ui.interact(r, ui.scope_id().with(("preamp_press", id)), Sense::click());
    resp.widget_info(|| match on {
        Some(on) => egui::WidgetInfo::selected(egui::Role::Button, true, on, name),
        None => egui::WidgetInfo::labeled(egui::Role::Button, true, name),
    });
    show_focus(ui.painter(), r, &resp);
    resp
}

fn switch(app: &mut SoundApp, ui: &Ui, plate: &Plate<'_>, id: &'static str, x: f32) {
    let Some(p) = INFO.param(id) else { return };
    let on = plate.cx.on(id);
    if on {
        plate.picture(ui, &format!("sw_{id}"));
    }
    if press(ui, id, plate.around(pos2(x, 436.0), vec2(80.0, 108.0)), tr(p.name), Some(on)).clicked() {
        let to = f32::from(u8::from(!on));
        plate.cx.set(app, id, to);
        app.engine.end_merge();
        plate.say_value(ui, p, to);
    }
}

/// Its bypass is the switch of the strip, or of the insert it is in.
fn bypass(app: &mut SoundApp, ui: &Ui, plate: &Plate<'_>) {
    let on = plate.cx.ins.active && !plate.cx.ins.bypass;
    plate.picture(ui, if on { "lamp" } else { "sw_bypass" });
    let resp = press(ui, "bypass", plate.around(pos2(BYPASS, 436.0), vec2(80.0, 108.0)), tr("Preamp Bypass"), Some(!on));
    if resp.on_hover_text(tr("Turns the preamp on or off")).clicked() {
        if plate.cx.slot == PREAMP_SLOT {
            preamp(app, json!({"track": plate.cx.tid.0, "on": !on}));
        } else {
            let _ = app.run("mix.insert_bypass", json!({"track": plate.cx.tid.0, "slot": plate.cx.slot}));
        }
    }
}

fn preamp(app: &mut SoundApp, change: Value) {
    if let Err(e) = app.run("mix.preamp", change) {
        app.ui.say(crate::localization::error_text(&e));
    }
}

/// How far the wheel turned over something, which then doesn't scroll the window.
fn wheel(ui: &Ui, resp: &Response) -> f32 {
    if !resp.hovered() {
        return 0.0;
    }
    ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta).y)
}

fn knob(app: &mut SoundApp, ui: &Ui, plate: &Plate<'_>, id: &'static str, c: Pos2, radius: f32) {
    let Some(p) = INFO.param(id) else { return };
    let r = plate.around(c, egui::Vec2::splat(radius * 2.0));
    let resp = ui.interact(r, ui.scope_id().with(("preamp_knob", id)), Sense::click_and_drag());
    let v = plate.cx.v(id);
    resp.widget_info(|| egui::WidgetInfo::slider(true, f64::from(v), tr(p.name)));
    crate::widgets::say_value(&resp, || shown(p, v));
    let mut x = turned(ui, p, &resp, v);
    let rolled = wheel(ui, &resp);
    if rolled != 0.0 {
        x = p.from_normalized(p.to_normalized(x) + rolled * 0.0006);
    }
    if x != v {
        plate.cx.set(app, id, x);
    }
    if resp.drag_stopped() || resp.double_clicked() || resp.lost_focus() {
        app.engine.end_merge();
    }
    if resp.secondary_clicked() {
        ui.data_mut(|d| d.insert_temp(plate.id("typing"), Some((id, shown(p, x)))));
    }
    if resp.hovered() || resp.dragged() || x != v {
        plate.say_value(ui, p, x);
    }
    index(ui, plate, id, c, radius, 135.0 * (2.0 * p.to_normalized(x) - 1.0));
    if resp.has_focus() {
        ui.painter().circle_stroke(r.center(), r.width() * 0.5, Stroke::new(1.5, Color32::from_white_alpha(130)));
    }
}

/// The knob of the oversampling, with four places to stand in: a click goes to the next.
fn selector(app: &mut SoundApp, ui: &Ui, plate: &Plate<'_>) {
    const ID: &str = "oversampling";
    let Some(p) = INFO.param(ID) else { return };
    let (c, radius) = SELECTOR;
    let r = plate.around(c, egui::Vec2::splat(radius * 2.0));
    let resp = ui.interact(r, ui.scope_id().with(("preamp_knob", ID)), Sense::click_and_drag());
    let now = plate.cx.at(ID).min(3);
    resp.widget_info(|| egui::WidgetInfo::slider(true, now as f64, tr(p.name)));
    crate::widgets::say_value(&resp, || shown(p, now as f32));
    // What was dragged or rolled and hasn't made a step yet.
    let rest = plate.id("selector");
    let mut way: f32 = if resp.drag_started() { 0.0 } else { ui.data(|d| d.get_temp(rest).unwrap_or(0.0)) };
    if resp.dragged() {
        way += (resp.drag_delta().x - resp.drag_delta().y) / 30.0;
    }
    way += wheel(ui, &resp) / 50.0;
    if resp.has_focus() {
        let arrows = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, arrows));
        for (key, by) in [(egui::Key::ArrowUp, 1.0), (egui::Key::ArrowRight, 1.0), (egui::Key::ArrowDown, -1.0), (egui::Key::ArrowLeft, -1.0)] {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) {
                way += by;
            }
        }
    }
    let steps = way.trunc();
    ui.data_mut(|d| d.insert_temp(rest, way - steps));
    let to = if resp.clicked() { (now + 1) % 4 } else { (now as f32 + steps).clamp(0.0, 3.0) as usize };
    if to != now {
        plate.cx.set(app, ID, to as f32);
        app.engine.end_merge();
    }
    if resp.hovered() || resp.dragged() || to != now {
        plate.say_value(ui, p, to as f32);
    }
    index(ui, plate, ID, c, radius, STOPS[to]);
    if resp.has_focus() {
        ui.painter().circle_stroke(r.center(), r.width() * 0.5, Stroke::new(1.5, Color32::from_white_alpha(130)));
    }
}

/// A knob turned to `degrees`: the picture nearest to it, and its two marks over that, seen from where the picture was
/// taken: the knob has a height, so they shift a little to one side.
fn index(ui: &Ui, plate: &Plate<'_>, id: &str, c: Pos2, radius: f32, degrees: f32) {
    const EYE: Pos2 = pos2(600.0, -130.0);
    const HEIGHT: f32 = 2600.0;
    let (period, frames) = if plate.astria { (5.0, 6.0f32) } else { (20.0, 24.0) };
    let frame = (degrees.rem_euclid(period) / period * frames).round() % frames;
    plate.picture(ui, &format!("kn_{id}_{frame:.0}"));
    let (sin, cos) = degrees.to_radians().sin_cos();
    let bar = |[middle, length, wide, up]: [f32; 4], ink: Color32| {
        let near = HEIGHT / (HEIGHT - up);
        let corner = |(across, along): (f32, f32)| {
            let (across, along) = (across * wide * 0.5, middle + along * length * 0.5);
            let on = c + vec2(along * sin + across * cos, across * sin - along * cos);
            plate.at(EYE + (on - EYE) * near)
        };
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(corner);
        ui.painter().add(Shape::convex_polygon(corners.to_vec(), ink, Stroke::NONE));
    };
    let u = radius / 50.0;
    let (white, dark) = (Color32::from_rgb(220, 220, 214), Color32::from_rgb(34, 35, 38));
    let top = if id == "drive" { white } else { dark };
    if plate.astria {
        bar([radius - 3.9 * u, 8.0 * u, 2.8 * u, 7.6 * u + 1.0], white);
        bar([radius - 22.0 * u, 15.0 * u, 3.0 * u, 48.0 * u], top);
    } else {
        bar([radius - 4.6 * u, 9.0 * u, 2.6 * u, 8.9 * u + 1.2], white);
        bar([(radius - 18.0 * u) * 0.62, radius - 22.0 * u, 2.6 * u, 46.9 * u], top);
    }
}

/// The needle, kept from frame to frame.
#[derive(Clone, Copy, Default)]
struct Needle {
    /// 1 at 0 VU.
    at: f32,
    speed: f32,
    time: f64,
    beat: f32,
    /// When the effect last played.
    played: f64,
    /// It shows what goes in.
    before: bool,
}

impl Needle {
    /// Goes on by `dt` seconds towards `to` as a VU meter's does: 99 % of the way in 300 ms, and a little over it.
    fn go(&mut self, to: f32, dt: f32) {
        const STEP: f32 = 0.002;
        for _ in 0..(dt.clamp(STEP, 0.1) / STEP).round() as usize {
            self.speed += STEP * (185.0 * (to - self.at) - 22.0 * self.speed);
            self.at += STEP * self.speed;
            if !(0.0..=1.47).contains(&self.at) {
                (self.at, self.speed) = (self.at.clamp(0.0, 1.47), 0.0);
            }
        }
    }
}

fn meter(ui: &Ui, plate: &Plate<'_>) {
    let key = plate.id("needle");
    let mut n: Needle = ui.data(|d| d.get_temp(key)).unwrap_or_default();
    let r = plate.place(METER);
    if press(ui, "meter", r, tr("VU Meter"), None).on_hover_text(tr("Click to measure what goes in or what comes out")).clicked() {
        n.before = !n.before;
        plate.say(ui, tr(if n.before { "VU Meter: Input" } else { "VU Meter: Output" }).to_owned());
    }
    let now = ui.input(|i| i.time);
    let beat = plate.cx.seen(METER_BEAT);
    if beat != n.beat {
        (n.beat, n.played) = (beat, now);
    }
    let plays = plate.cx.live.is_some() && now - n.played < 0.25;
    let level = if plays { plate.cx.seen(if n.before { METER_IN } else { METER_OUT }) } else { 0.0 };
    n.go((level / ZERO_VU).min(1.5), (now - n.time) as f32);
    n.time = now;
    ui.data_mut(|d| d.insert_temp(key, n));
    let p = ui.painter().with_clip_rect(r.with_max_y(r.bottom() - 18.0 * plate.k).intersect(ui.clip_rect()));
    // +3 VU is at the end of the scale.
    let turn = (43.0 * (2.0 * n.at / 10f32.powf(0.15) - 1.0)).to_radians();
    let line = |shift: egui::Vec2, wide: f32, ink: Color32| {
        let along = |far: f32| plate.at(PIVOT + vec2(turn.sin(), -turn.cos()) * far + shift);
        p.line_segment([along(38.0), along(173.0)], Stroke::new(wide * plate.k, ink));
    };
    let shade = if plate.astria { [56, 64] } else { [26, 36] }.map(Color32::from_black_alpha);
    line(vec2(2.4, 3.0), 3.4, shade[0]);
    line(vec2(2.4, 3.0), 1.8, shade[1]);
    line(egui::Vec2::ZERO, 1.5, if plate.astria { Color32::from_rgb(255, 94, 60) } else { Color32::from_rgb(28, 26, 24) });
    if plate.cx.live.is_some() {
        let wait = if plays || n.at > 0.002 { 16 } else { 100 };
        ui.ctx().request_repaint_after(Duration::from_millis(wait));
    }
}

/// The two sets of settings that are compared: which one is heard, and the other.
#[derive(Clone, Default)]
struct Compared {
    b: bool,
    other: Option<Vec<(&'static str, f32)>>,
}

fn keys(app: &mut SoundApp, ui: &Ui, plate: &Plate<'_>) {
    let key = |name: &'static str, x: f32, wide: f32, says: &str, lit: Option<bool>| {
        let resp = press(ui, name, plate.around(pos2(x, 55.0), vec2(wide + 8.0, 32.0)), tr(says), lit);
        if lit == Some(true) || resp.is_pointer_button_down_on() {
            plate.picture(ui, &format!("key_{name}"));
        }
        resp.on_hover_text(tr(says)).clicked()
    };
    let n = PRESETS.len();
    let now = preset(&plate.cx);
    if key("prev", 382.0, 28.0, "Previous preset", None) {
        load(app, ui, plate, now.map_or(n - 1, |i| (i + n - 1) % n));
    }
    if key("next", 786.0, 28.0, "Next preset", None) {
        load(app, ui, plate, now.map_or(0, |i| (i + 1) % n));
    }
    let kept = plate.id("compared");
    let mut sets: Compared = ui.data(|d| d.get_temp(kept)).unwrap_or_default();
    let all = || INFO.params.iter().map(|p| (p.id, plate.cx.v(p.id))).collect::<Vec<_>>();
    for (name, x, says, b) in [("A", 846.0, "Settings A", false), ("B", 890.0, "Settings B", true)] {
        if key(name, x, 28.0, says, Some(sets.b == b)) && sets.b != b {
            // The first time the other set is the same.
            let heard = all();
            if let Some(other) = sets.other.replace(heard) {
                plate.cx.set_all(app, "compare", &other);
                app.engine.end_merge();
            }
            sets.b = b;
            plate.say(ui, tr(says).to_owned());
        }
    }
    if key("copy", 946.0, 44.0, "Copy to the other set (A or B)", None) {
        sets.other = Some(all());
        plate.say(ui, tr(if sets.b { "Settings B copied to A" } else { "Settings A copied to B" }).to_owned());
    }
    ui.data_mut(|d| d.insert_temp(kept, sets));
}

/// What preset `p` sets, without what presets leave alone.
fn values(p: &super::Preset) -> impl Iterator<Item = (&'static str, f32)> {
    let of = |info: &ParamInfo| p.values.iter().find(|(id, _)| *id == info.id).map_or(info.default, |(_, v)| *v);
    INFO.params.iter().filter(|i| !KEPT.contains(&i.id)).map(move |i| (i.id, of(i)))
}

/// Whether `name` is one of its own presets, or none.
pub(in crate::panels) fn names(name: &str) -> bool {
    name.starts_with('<') || PRESETS.iter().any(|p| p.name == name)
}

/// The preset whose settings these are.
fn preset(cx: &Cx<'_>) -> Option<usize> {
    PRESETS.iter().position(|p| values(p).all(|(id, v)| (cx.v(id) - v).abs() <= 1e-3 * (1.0 + v.abs())))
}

fn load(app: &mut SoundApp, ui: &Ui, plate: &Plate<'_>, which: usize) {
    let Some(p) = PRESETS.get(which) else { return };
    plate.cx.set_all(app, "preset", &values(p).collect::<Vec<_>>());
    app.engine.end_merge();
    ui.data_mut(|d| d.remove::<(String, f64)>(plate.id("said")));
}

fn display(app: &mut SoundApp, ui: &mut Ui, plate: &Plate<'_>) {
    let r = plate.place(DISPLAY);
    let typing: Option<(&'static str, String)> = ui.data(|d| d.get_temp(plate.id("typing"))).flatten();
    if let Some((id, words)) = typing {
        return entry(app, ui, plate, id, words);
    }
    let now = ui.input(|i| i.time);
    let said: Option<(String, f64)> = ui.data(|d| d.get_temp(plate.id("said")));
    let at = preset(&plate.cx);
    let words = match (said.filter(|(_, until)| *until > now), at.and_then(|i| PRESETS.get(i))) {
        (Some((words, _)), _) => words,
        (None, Some(p)) => tr(p.name).to_owned(),
        (None, None) => tr(if plate.astria { "ASTRIA - Own Settings" } else { "NOVA - Own Settings" }).to_owned(),
    };
    let ink = if plate.astria { Color32::from_rgb(143, 214, 255) } else { Color32::from_rgb(255, 196, 90) };
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    let size = super::fitting(&p, &words, bold(17.0 * plate.k), r.width() - 28.0 * plate.k, 7.0);
    for glow in [vec2(1.2, 0.0), vec2(-1.2, 0.0), vec2(0.0, 1.2), vec2(0.0, -1.2)] {
        p.text(r.center() + glow * plate.k, Align2::CENTER_CENTER, &words, bold(size), ink.gamma_multiply(0.10));
    }
    p.text(r.center(), Align2::CENTER_CENTER, &words, bold(size), ink);
    let open = press(ui, "display", r, tr("Presets"), None);
    if open.hovered() {
        ui.painter().rect_stroke(r, 4.0, Stroke::new(1.0, ink.gamma_multiply(0.35)), StrokeKind::Inside);
    }
    let mut picked = None;
    egui::Popup::menu(&open).show(|ui| {
        for (i, p) in PRESETS.iter().enumerate() {
            if ui.selectable_label(at == Some(i), tr(p.name)).clicked() {
                picked = Some(i);
                ui.close();
            }
        }
        if plate.cx.slot == PREAMP_SLOT {
            ui.separator();
            ui.menu_button(tr("Copy to Tracks"), |ui| copy_menu(app, ui, &plate.cx));
        }
    });
    if let Some(i) = picked {
        load(app, ui, plate, i);
    }
}

/// A value typed on the display, after a right click on its knob.
fn entry(app: &mut SoundApp, ui: &mut Ui, plate: &Plate<'_>, id: &'static str, mut words: String) {
    let Some(p) = INFO.param(id) else { return };
    let r = plate.place(DISPLAY).shrink2(vec2(40.0, 7.0) * plate.k);
    let key = plate.id("typing");
    let mut inner = within(ui, r);
    let edit = egui::TextEdit::singleline(&mut words).id(key.with(id)).font(bold(16.0 * plate.k)).text_color(INK);
    let resp = inner.add_sized(r.size(), edit.align(Align2::CENTER_CENTER)).accessible_name(tr(p.name));
    if resp.lost_focus() {
        if !ui.input(|i| i.key_pressed(egui::Key::Escape))
            && let Some(v) = typed(p, shown, &words)
        {
            let v = p.clamp(v as f32);
            plate.cx.set(app, id, v);
            app.engine.end_merge();
            plate.say_value(ui, p, v);
        }
        ui.data_mut(|d| d.remove::<Option<(&'static str, String)>>(key));
        return;
    }
    if !resp.has_focus() {
        resp.request_focus();
        let mut all = egui::TextEdit::load_state(ui.ctx(), resp.id).unwrap_or_default();
        let end = egui::text::CCursor::new(words.chars().count());
        all.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), end)));
        all.store(ui.ctx(), resp.id);
    }
    ui.data_mut(|d| d.insert_temp(key, Some((id, words))));
}

fn copy_menu(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>) {
    let s = app.engine.session();
    let takes = |t: &orion_model::Track| t.id != cx.tid && orion_engine::cmd::preamp::takes_one(t);
    let all: Vec<(TrackId, String)> = s.tracks.iter().filter(|t| takes(t)).map(|t| (t.id, t.name.clone())).collect();
    let selected: Vec<u64> = all.iter().filter(|(id, _)| s.edit.selected_tracks.contains(id)).map(|(id, _)| id.0).collect();
    let mut to = None;
    if ui.add_enabled(!selected.is_empty(), egui::Button::new(tr("Selected Tracks"))).clicked() {
        to = Some(selected);
    }
    if ui.add_enabled(!all.is_empty(), egui::Button::new(tr("All Tracks"))).clicked() {
        to = Some(all.iter().map(|(id, _)| id.0).collect());
    }
    ui.separator();
    egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
        for (id, name) in &all {
            if ui.button(name).clicked() {
                to = Some(vec![id.0]);
            }
        }
    });
    if let Some(tracks) = to {
        let on = cx.ins.active && !cx.ins.bypass;
        preamp(app, json!({"tracks": tracks, "copy_from": cx.tid.0, "on": on}));
        ui.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_value_is_in_the_units_that_are_shown() {
        let near = |id: &str, text: &str, want: f64, by: f64| {
            let v = typed(INFO.param(id).unwrap(), shown, text).unwrap();
            assert!((v - want).abs() <= by, "{id} {text}: {v}");
        };
        near("mix", "35", 0.35, 0.001);
        near("input", "-6,5 dB", -6.5, 0.01);
        near("load", "600", 600.0, 1.0);
        near("load", "1,2 k", 1200.0, 5.0);
        near("drive", "12", 12.0, 0.01);
    }

    #[test]
    fn the_needle_settles_in_a_third_of_a_second() {
        let mut n = Needle::default();
        (0..18).for_each(|_| n.go(1.0, 1.0 / 60.0));
        assert!((n.at - 1.0).abs() < 0.03, "{}", n.at);
        (0..120).for_each(|_| n.go(0.0, 1.0 / 60.0));
        assert!(n.at < 0.001);
    }
}
