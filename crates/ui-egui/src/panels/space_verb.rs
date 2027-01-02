//! Space Verb's window: its nine spaces, the picture of the decay, the ten settings they share and those of the space in
//! use. The same dark chassis in every theme, lit in the colours of the space, as its author drew it.
//!
//! Every change goes through `mix.insert_param` and `mix.insert_params`, so it undoes, automates and scripts like any edit.

use super::chassis::within;
use crate::SoundApp;
use crate::localization::text as tr;
use crate::theme::{bold, mono, regular};
use crate::widgets::{rounded_vgradient, show_focus};
use egui::{Align2, Color32, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use orion_dsp::ParamInfo;
use orion_dsp::plugins::live::{Live, live};
use orion_dsp::plugins::space_verb::space::view::canvas::{Canvas, Rgb, mix};
use orion_dsp::plugins::space_verb::space::view::visual::{F_MAX, F_MIN, NF, VisParams, Visual, palette};
use orion_dsp::plugins::space_verb::space::{Mode, ParamId, Preset, params, presets};
use orion_dsp::plugins::space_verb::{ID, MODES, PARAMS};
use orion_model::{Insert, TrackId};
use serde_json::json;
use std::sync::{Arc, Mutex, PoisonError};

pub(super) const SIZE: egui::Vec2 = vec2(940.0, 614.0);
const HEADER: f32 = 48.0;
const PICTURE: f32 = 282.0;
const INK: Color32 = Color32::from_rgb(233, 238, 247);
const DIM: Color32 = Color32::from_rgb(139, 150, 173);
const DARK: Color32 = Color32::from_rgb(7, 16, 28);
const VIEWS: [&str; 3] = ["Surface", "Ocean", "Orbit"];
/// Pictures a second while it plays.
const RATE: u64 = 30;

const SHARED: [(ParamId, &str); 10] = [
    (ParamId::Mix, "Mix"),
    (ParamId::Predelay, "Predelay"),
    (ParamId::Diffusion, "Diffusion"),
    (ParamId::Shape, "Shape"),
    (ParamId::ReverbTime, "Decay"),
    (ParamId::BassXover, "Bass Freq"),
    (ParamId::BassRt, "Bass Decay"),
    (ParamId::HfDamp, "High Damping"),
    (ParamId::Width, "Width"),
    (ParamId::Level, "Level"),
];

fn color([r, g, b]: Rgb) -> Color32 {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u8;
    Color32::from_rgb(q(r), q(g), q(b))
}

/// What the picture remembers from one frame to the next.
struct Look {
    visual: Visual,
    pixels: Vec<u32>,
    texture: Option<egui::TextureHandle>,
    drawn: f64,
    view: usize,
    peaks: [f32; 2],
}

struct Cx<'a> {
    tid: TrackId,
    slot: usize,
    ins: &'a Insert,
    mode: Mode,
    pal: [Color32; 3],
    live: Option<Arc<Live>>,
}

fn info(id: ParamId) -> &'static ParamInfo {
    &PARAMS[id.index()]
}

impl Cx<'_> {
    fn v(&self, id: ParamId) -> f32 {
        let p = info(id);
        self.ins.params.get(p.id).copied().unwrap_or(p.default)
    }

    fn has(&self, id: ParamId) -> bool {
        params::extras(self.mode).iter().any(|s| s.id == id)
    }

    /// The preset whose settings these are.
    fn preset(&self) -> Option<usize> {
        let same = |p: &Preset| params::specs(p.mode).all(|s| (self.v(s.id) - p.values[s.id.index()]).abs() <= 1e-4 * (1.0 + s.max.abs()));
        presets().iter().position(same)
    }
}

fn set(app: &mut SoundApp, cx: &Cx<'_>, id: ParamId, value: f32) {
    let id = info(id).id;
    let p = json!({"track": cx.tid.0, "slot": cx.slot, "param": id, "value": value});
    if let Err(e) = app.engine.execute_merged("mix.insert_param", &p, &format!("{ID}:{}:{}:{id}", cx.tid.0, cx.slot)) {
        app.ui.say(crate::localization::error_text(&e.to_string()));
    }
}

fn load(app: &mut SoundApp, cx: &Cx<'_>, p: &Preset) {
    let all: serde_json::Map<String, serde_json::Value> =
        params::specs(p.mode).map(|s| (info(s.id).id.to_owned(), json!(p.values[s.id.index()]))).collect();
    if let Err(e) = app.run("mix.insert_params", json!({"track": cx.tid.0, "slot": cx.slot, "params": all})) {
        app.ui.say(crate::localization::error_text(&e));
    }
}

pub(super) fn show(app: &mut SoundApp, ui: &mut Ui, tid: TrackId, slot: usize, ins: &Insert) {
    let at = ins.params.get(info(ParamId::Mode).id).copied().unwrap_or(info(ParamId::Mode).default);
    let mode = Mode::from_index(at.round().max(0.0) as usize);
    let cx = Cx { tid, slot, ins, mode, pal: palette(mode.index()).map(color), live: live(ID, tid.0, slot) };
    egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
        super::chassis::dress(ui);
        ui.visuals_mut().selection.bg_fill = cx.pal[1].gamma_multiply(0.45);
        let (r, _) = ui.allocate_exact_size(SIZE, Sense::hover());
        rounded_vgradient(ui.painter(), r, 8.0, Color32::from_rgb(12, 16, 32), Color32::from_rgb(4, 5, 11));
        header(app, ui, &cx, r.with_max_y(r.top() + HEADER));
        let picture = Rect::from_min_size(r.min + vec2(0.0, HEADER), vec2(r.width(), PICTURE));
        show_picture(app, ui, &cx, picture);
        let deck = Rect::from_min_max(pos2(r.left() + 10.0, picture.bottom() + 8.0), pos2(r.right() - 10.0, picture.bottom() + 146.0));
        shared(app, ui, &cx, deck);
        own(app, ui, &cx, Rect::from_min_max(pos2(deck.left(), deck.bottom() + 8.0), r.max - vec2(10.0, 10.0)));
    });
    if cx.live.is_some() {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(1000 / RATE));
    }
}

fn header(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    ui.painter().hline(r.x_range(), r.bottom(), Stroke::new(1.0, cx.pal[0].gamma_multiply(0.6)));
    let name = ui.painter().text(r.left_center() + vec2(18.0, 0.0), Align2::LEFT_CENTER, "SPACE", bold(20.0), INK);
    ui.painter().text(pos2(name.right() + 6.0, r.center().y), Align2::LEFT_CENTER, "VERB", bold(20.0), cx.pal[1]);
    let track = Rect::from_min_max(pos2(r.left() + 176.0, r.top() + 7.0), r.max - vec2(12.0, 7.0));
    channel(ui.painter(), track);
    let wide = track.width() / MODES.len() as f32;
    // Short enough for their keys.
    let names = ["Room", "Hall", "Plate", "Chamber", "Concert Hall", "Random", "Vintage", "Ambience", "Chaos"];
    for (i, (name, short)) in MODES.iter().zip(names).enumerate() {
        let key = Rect::from_min_size(pos2(track.left() + wide * i as f32, track.top()), vec2(wide, track.height())).shrink(4.0);
        let lit = i == cx.mode.index();
        if pill(ui, key, ("space", i), (tr(short), tr(name)), lit, color(palette(i)[1])) && !lit {
            set(app, cx, ParamId::Mode, i as f32);
            app.engine.end_merge();
        }
    }
}

/// The dark channel that keys sit in.
fn channel(p: &Painter, r: Rect) {
    let round = r.height() * 0.5;
    p.rect(r, round, Color32::from_rgb(5, 8, 17), Stroke::new(1.0, Color32::from_rgb(29, 37, 64)), StrokeKind::Inside);
}

/// A key: `short` on it, `name` for who can't see it.
fn pill(ui: &Ui, r: Rect, id: (&str, usize), (short, name): (&str, &str), lit: bool, glow: Color32) -> bool {
    let resp = ui.interact(r, ui.scope_id().with(("space_verb", id)), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, lit, name));
    let p = ui.painter();
    let round = r.height() * 0.5;
    if lit {
        for (grow, a) in [(3.0, 0.10), (1.5, 0.18)] {
            p.rect_filled(r.expand(grow), round + grow, glow.gamma_multiply(a));
        }
        rounded_vgradient(p, r, round, glow.lerp_to_gamma(Color32::WHITE, 0.3), glow.lerp_to_gamma(Color32::BLACK, 0.2));
    } else if resp.hovered() {
        p.rect(r, round, glow.gamma_multiply(0.14), Stroke::new(1.0, glow.gamma_multiply(0.5)), StrokeKind::Inside);
    }
    let ink = if lit { DARK } else { glow.lerp_to_gamma(Color32::WHITE, if resp.hovered() { 0.5 } else { 0.25 }) };
    p.text(r.center(), Align2::CENTER_CENTER, short, bold(11.0), ink);
    show_focus(p, r, &resp);
    resp.clicked()
}

fn show_picture(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let look = ui.ctx().memory_mut(|m| {
        let fresh = || {
            Arc::new(Mutex::new(Look {
                visual: Visual::new(),
                pixels: Vec::new(),
                texture: None,
                drawn: f64::NEG_INFINITY,
                view: 0,
                peaks: [-144.0; 2],
            }))
        };
        m.data.get_temp_mut_or_insert_with(egui::Id::unique(("space_verb_look", cx.tid.0, cx.slot)), fresh).clone()
    });
    let mut look = look.lock().unwrap_or_else(PoisonError::into_inner);
    draw(ui, cx, &mut look, r);
    let p = ui.painter();
    if let Some(t) = &look.texture {
        p.image(t.id(), r, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
    }
    p.text(r.min + vec2(22.0, 24.0), Align2::LEFT_CENTER, tr(MODES[cx.mode.index()]).to_uppercase(), bold(20.0), cx.pal[2]);
    let held = cx.has(ParamId::Infinite) && cx.v(ParamId::Infinite) > 0.5;
    let decay = if held { tr("held").to_owned() } else { value(ParamId::ReverbTime, cx.v(ParamId::ReverbTime)) };
    p.text(r.min + vec2(23.0, 44.0), Align2::LEFT_CENTER, format!("{}  {decay}", tr("Decay")), regular(12.0), DIM);
    choose_preset(app, ui, cx, Rect::from_min_size(r.min + vec2(306.0, 12.0), vec2(288.0, 28.0)));
    let views = Rect::from_min_size(pos2(r.right() - 296.0, r.top() + 12.0), vec2(230.0, 28.0));
    channel(ui.painter(), views);
    for (i, name) in VIEWS.iter().enumerate() {
        let key = Rect::from_min_size(views.min + vec2(230.0 / 3.0 * i as f32, 0.0), vec2(230.0 / 3.0, 28.0)).shrink(3.0);
        if pill(ui, key, ("view", i), (tr(name), tr(name)), look.view == i, cx.pal[1]) {
            look.view = i;
            look.drawn = f64::NEG_INFINITY;
        }
    }
    meter(ui, look.peaks, Rect::from_min_max(pos2(r.right() - 44.0, r.top() + 16.0), r.max - vec2(14.0, 28.0)));
}

/// Draws the picture again when its time has come: always the first time, then while it plays.
fn draw(ui: &Ui, cx: &Cx<'_>, look: &mut Look, r: Rect) {
    let scale = ui.ctx().pixels_per_point().clamp(1.0, 1.5);
    let [w, h] = [(r.width() * scale) as usize, (r.height() * scale) as usize];
    let now = ui.input(|i| i.time);
    let vis = settings(cx);
    let first = look.drawn == f64::NEG_INFINITY || look.pixels.len() != w * h;
    let still = cx.live.is_none();
    if !first && now - look.drawn < 0.8 / RATE as f64 && !still {
        return;
    }
    let dt = if first { 0.03 } else { ((now - look.drawn) as f32).clamp(0.0, 0.2) };
    look.drawn = now;
    let heard = cx.live.as_ref().map_or([-144.0; NF], |l| l.spectrum::<NF>([F_MIN, F_MAX], 3.0));
    look.visual.tick(dt, &heard, &vis);
    let peaks = cx.live.as_ref().map_or([-144.0; 2], |l| l.take_peaks());
    for (shown, now) in look.peaks.iter_mut().zip(peaks) {
        *shown = now.max(*shown - 30.0 * dt);
    }
    look.pixels.resize(w * h, 0);
    let Look { visual, pixels, view, texture, .. } = look;
    visual.draw(&mut Canvas::new(pixels, w, h), 0.0, 0.0, w as f32, h as f32, scale, &vis, *view);
    let image = egui::ColorImage::new([w, h], pixels.iter().map(|p| Color32::from_rgb((p >> 16) as u8, (p >> 8) as u8, *p as u8)).collect());
    match texture {
        Some(t) => t.set(image, egui::TextureOptions::LINEAR),
        None => *texture = Some(ui.ctx().load_texture("space verb", image, egui::TextureOptions::LINEAR)),
    }
}

fn settings(cx: &Cx<'_>) -> VisParams {
    let motion = match cx.mode {
        Mode::Hall | Mode::RandomHall | Mode::Chaos | Mode::Ambience => (cx.v(ParamId::Spin) + cx.v(ParamId::Wander)).min(1.5),
        Mode::ConcertHall => cx.v(ParamId::Chorus) * cx.v(ParamId::ChorusDepth) * 1.5,
        _ => 0.0,
    };
    let room = cx.mode == Mode::Room;
    VisParams {
        mode: cx.mode.index(),
        rt: cx.v(ParamId::ReverbTime),
        bass_rt: cx.v(ParamId::BassRt),
        bass_xover: cx.v(ParamId::BassXover),
        hf_damp: cx.v(ParamId::HfDamp),
        predelay: cx.v(ParamId::Predelay) + if room { cx.v(ParamId::TailPredelay) } else { 0.0 },
        diffusion: cx.v(ParamId::Diffusion),
        shape: cx.v(ParamId::Shape),
        width: cx.v(ParamId::Width),
        motion,
        chaos: if cx.mode == Mode::Chaos { cx.v(ParamId::Chaos) } else { 0.0 },
        infinite: cx.has(ParamId::Infinite) && cx.v(ParamId::Infinite) > 0.5,
        reverse: room && cx.v(ParamId::Reverse) > 0.5,
    }
}

/// The presets: the one before, the list of all by space, the one after.
fn choose_preset(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let all = presets();
    let now = cx.preset();
    let n = all.len();
    channel(ui.painter(), r);
    let mut picked = None;
    let step = |at: usize| if now.is_none() { all.iter().position(|p| p.mode == cx.mode) } else { Some(at % n.max(1)) };
    let side = vec2(30.0, r.height());
    for (left, name) in [(true, "Previous preset"), (false, "Next preset")] {
        let key = if left { Rect::from_min_size(r.min, side) } else { Rect::from_min_size(pos2(r.right() - side.x, r.top()), side) };
        let resp = ui.interact(key, ui.scope_id().with(("space_verb_step", left)), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr(name)));
        let (c, d) = (key.center(), if left { -3.0 } else { 3.0 });
        let ink = Stroke::new(1.6, if resp.hovered() { INK } else { DIM });
        ui.painter().line(vec![c + vec2(-d, -5.0), c + vec2(d, 0.0), c + vec2(-d, 5.0)], ink);
        show_focus(ui.painter(), key, &resp);
        if resp.clicked() {
            picked = step(now.unwrap_or(0) + if left { n - 1 } else { 1 });
        }
    }
    let mut middle = within(ui, r.shrink2(vec2(32.0, 2.0)));
    let shown = now.and_then(|i| all.get(i)).map_or(tr("Presets"), |p| tr(&p.name));
    let name = egui::Button::new(egui::RichText::new(shown).font(bold(12.0)).color(INK)).frame(false).min_size(middle.available_size());
    let open = middle.add_sized(middle.available_size(), name);
    egui::Popup::menu(&open).show(|ui| {
        ui.horizontal_top(|ui| {
            for modes in Mode::ALL.chunks(3) {
                ui.vertical(|ui| {
                    ui.set_min_width(150.0);
                    for mode in modes {
                        ui.label(egui::RichText::new(tr(MODES[mode.index()])).color(color(palette(mode.index())[1])).strong());
                        for (i, p) in all.iter().enumerate().filter(|(_, p)| p.mode == *mode) {
                            if ui.selectable_label(now == Some(i), tr(&p.name)).clicked() {
                                picked = Some(i);
                                ui.close();
                            }
                        }
                        ui.add_space(6.0);
                    }
                });
            }
        });
    });
    if let Some(p) = picked.and_then(|i| all.get(i)) {
        load(app, cx, p);
    }
}

fn meter(ui: &Ui, peaks: [f32; 2], r: Rect) {
    const MARKS: usize = 40;
    let p = ui.painter();
    let step = r.height() / MARKS as f32;
    for (side, peak) in peaks.iter().enumerate() {
        let x = if side == 0 { r.left() } else { r.right() - 5.0 };
        for i in 0..MARKS {
            let db = 3.0 - 54.0 * i as f32 / MARKS as f32;
            let on = *peak >= db;
            let tint = if db > -1.0 {
                Color32::from_rgb(255, 80, 70)
            } else if db > -9.0 {
                Color32::from_rgb(240, 190, 60)
            } else {
                Color32::from_rgb(90, 225, 120)
            };
            let mark = Rect::from_min_size(pos2(x, r.top() + step * i as f32), vec2(5.0, step - 2.0));
            p.rect_filled(mark, 1.0, tint.gamma_multiply(if on { 1.0 } else { 0.16 }));
        }
        p.text(pos2(x + 2.5, r.bottom() + 8.0), Align2::CENTER_CENTER, ["L", "R"][side], regular(9.5), DIM);
    }
    for db in [0, -12, -24, -36, -48] {
        let y = r.top() + step * MARKS as f32 * (3.0 - db as f32) / 54.0;
        p.text(pos2(r.center().x, y), Align2::CENTER_CENTER, db, mono(8.0), DIM);
    }
}

fn deck(p: &Painter, r: Rect, edge: Color32) {
    rounded_vgradient(p, r, 11.0, Color32::from_rgb(15, 20, 36), Color32::from_rgb(8, 11, 21));
    p.rect_stroke(r, 11.0, Stroke::new(1.0, edge.gamma_multiply(0.55)), StrokeKind::Inside);
}

fn shared(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    deck(ui.painter(), r, cx.pal[0]);
    let wide = r.width() / SHARED.len() as f32;
    for (i, (id, name)) in SHARED.into_iter().enumerate() {
        let cell = Rect::from_min_size(r.min + vec2(wide * i as f32, 0.0), vec2(wide, r.height()));
        knob(app, ui, cx, (id, name), cell, if id == ParamId::ReverbTime { 74.0 } else { 56.0 });
    }
}

/// The names of a space's own settings, where the engine's are longer than their room.
fn short(id: ParamId) -> &'static str {
    match id {
        ParamId::Ref1Level => "Refl 1",
        ParamId::Ref2Level => "Refl 2",
        ParamId::Ref3Level => "Refl 3",
        ParamId::Ref4Level => "Refl 4",
        ParamId::Ref1Delay => "Delay 1",
        ParamId::Ref2Delay => "Delay 2",
        ParamId::Ref3Delay => "Delay 3",
        ParamId::Ref4Delay => "Delay 4",
        ParamId::EchoLTime => "Echo L",
        ParamId::EchoRTime => "Echo R",
        ParamId::EchoLFb => "Feedback L",
        ParamId::EchoRFb => "Feedback R",
        ParamId::RefLDelay => "Refl L",
        ParamId::RefRDelay => "Refl R",
        ParamId::RefLGain => "Gain L",
        ParamId::RefRGain => "Gain R",
        ParamId::RefLMode => "Taps L",
        ParamId::RefRMode => "Taps R",
        ParamId::RefLPolarity => "Invert L",
        ParamId::RefRPolarity => "Invert R",
        ParamId::EarlyPredelay => "Early Predelay",
        ParamId::ChorusType => "Type",
        ParamId::ChorusDepth => "Depth",
        _ => info(id).name,
    }
}

fn own(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    deck(ui.painter(), r, cx.pal[1]);
    let all = params::extras(cx.mode);
    // Keys side by side need more room than a knob.
    let part = |s: &params::ParamSpec| if keys(s) { 0.65 * s.steps as f32 } else { 1.0 };
    let total: f32 = all.iter().map(part).sum();
    let unit = ((r.width() - 16.0) / total.max(1.0)).min(112.0);
    let mut x = r.center().x - unit * total * 0.5;
    for s in all {
        let wide = unit * part(s);
        let cell = Rect::from_min_size(pos2(x, r.top()), vec2(wide, r.height()));
        x += wide;
        let name = short(s.id);
        if keys(s) {
            bank(app, ui, cx, (s.id, name), cell);
        } else if s.steps == 2 {
            switch(app, ui, cx, (s.id, name), cell);
        } else {
            knob(app, ui, cx, (s.id, name), cell, 46.0);
        }
    }
}

fn keys(s: &params::ParamSpec) -> bool {
    (3..=4).contains(&s.steps)
}

fn title(ui: &Ui, cell: Rect, name: &str, lit: bool) {
    let p = ui.painter().with_clip_rect(cell);
    p.text(pos2(cell.center().x, cell.top() + 14.0), Align2::CENTER_CENTER, tr(name), regular(10.5), if lit { INK } else { DIM });
}

/// A value as it is read.
fn value(id: ParamId, v: f32) -> String {
    let p = info(id);
    match id {
        ParamId::BassRt | ParamId::RoomScale | ParamId::AmbSize => format!("× {v:.2}"),
        ParamId::ChaosShift | ParamId::TapSlope => format!("{:+.0} %", v * 100.0),
        ParamId::Shape | ParamId::Pattern => format!("{:.0}", v + 1.0),
        ParamId::BassXover | ParamId::HfDamp if v >= 1000.0 => format!("{:.1} kHz", v / 1000.0),
        ParamId::BassXover | ParamId::HfDamp => format!("{v:.0} Hz"),
        ParamId::ReverbTime => format!("{v:.2} s"),
        _ if p.unit == orion_dsp::Unit::Seconds && v < 1.0 => format!("{:.0} ms", v * 1000.0),
        _ if p.unit == orion_dsp::Unit::Seconds => format!("{v:.2} s"),
        _ => format!("{:.0} %", v * 100.0),
    }
}

/// What a value typed as `text` is: in the unit it is shown in, or the one written after it.
fn typed(id: ParamId, text: &str) -> Option<f64> {
    let text = text.trim().to_lowercase().replace(',', ".");
    let number: String = text.chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | '-')).collect();
    let v: f64 = number.parse().ok()?;
    let p = info(id);
    Some(match id {
        ParamId::BassRt | ParamId::RoomScale | ParamId::AmbSize => v,
        ParamId::Shape | ParamId::Pattern => v - 1.0,
        ParamId::BassXover | ParamId::HfDamp => v * if text.contains('k') { 1000.0 } else { 1.0 },
        ParamId::ReverbTime => v / if text.contains("ms") { 1000.0 } else { 1.0 },
        _ if p.unit == orion_dsp::Unit::Seconds => v / if text.contains('s') && !text.contains("ms") { 1.0 } else { 1000.0 },
        _ => v / 100.0,
    })
}

fn knob(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, (id, name): (ParamId, &str), cell: Rect, side: f32) {
    let p = info(id);
    let round = Rect::from_center_size(pos2(cell.center().x, cell.center().y - 1.0), egui::Vec2::splat(side));
    let resp = ui.interact(round, ui.scope_id().with(("space_verb_knob", p.id)), Sense::click_and_drag());
    let v = cx.v(id);
    resp.widget_info(|| egui::WidgetInfo::slider(true, f64::from(v), tr(name)));
    crate::widgets::say_value(&resp, || value(id, v));
    title(ui, cell, name, resp.hovered() || resp.dragged());
    let mut x = super::chassis::turned(ui, p, &resp, v);
    let at = p.to_normalized(x);
    if resp.hovered() || resp.dragged() || side > 60.0 {
        ui.painter().circle_filled(round.center(), side * 0.5 + 6.0, cx.pal[1].gamma_multiply(0.10));
    }
    let glow = color(mix(palette(cx.mode.index())[0], palette(cx.mode.index())[1], 0.35 + 0.65 * at));
    super::chassis::face(ui.painter(), round, at, glow);
    show_focus(ui.painter(), round, &resp);
    let mut number = f64::from(x);
    let field = Rect::from_center_size(pos2(cell.center().x, cell.bottom() - 16.0), vec2(cell.width().min(72.0) - 2.0, 18.0));
    let drag = egui::DragValue::new(&mut number)
        .range(f64::from(p.min)..=f64::from(p.max))
        .speed(f64::from(p.max - p.min) * 0.003)
        .custom_formatter(|v, _| value(id, v as f32))
        .custom_parser(|t| typed(id, t));
    let field = within(ui, field).add_sized(field.size(), drag).accessible_name(crate::localized_format!("{name}, value", name = tr(name)));
    if field.changed() {
        x = p.clamp(number as f32);
    }
    if x != v {
        set(app, cx, id, x);
    }
    if resp.drag_stopped() || resp.double_clicked() || field.drag_stopped() || field.lost_focus() {
        app.engine.end_merge();
    }
}

fn switch(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, (id, name): (ParamId, &str), cell: Rect) {
    let on = cx.v(id) > 0.5;
    let r = Rect::from_center_size(pos2(cell.center().x, cell.center().y - 1.0), vec2(44.0, 23.0));
    let resp = ui.interact(r, ui.scope_id().with(("space_verb_switch", info(id).id)), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, tr(name)));
    title(ui, cell, name, resp.hovered());
    let p = ui.painter();
    let edge = if on { Color32::from_white_alpha(90) } else { Color32::from_rgb(40, 49, 80) };
    p.rect(r, 11.5, if on { cx.pal[1] } else { Color32::from_rgb(9, 12, 24) }, Stroke::new(1.0, edge), StrokeKind::Inside);
    let x = if on { r.right() - 11.5 } else { r.left() + 11.5 };
    p.circle_filled(pos2(x, r.center().y), 8.0, if on { Color32::WHITE } else { DIM });
    p.text(pos2(cell.center().x, cell.bottom() - 16.0), Align2::CENTER_CENTER, tr(if on { "On" } else { "Off" }), regular(12.0), INK);
    show_focus(p, r, &resp);
    if resp.clicked() {
        set(app, cx, id, if on { 0.0 } else { 1.0 });
        app.engine.end_merge();
    }
}

fn bank(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, (id, name): (ParamId, &str), cell: Rect) {
    title(ui, cell, name, false);
    let choices = info(id).choices;
    let r = Rect::from_center_size(pos2(cell.center().x, cell.center().y - 1.0), vec2(cell.width() - 12.0, 28.0));
    channel(ui.painter(), r);
    let wide = r.width() / choices.len().max(1) as f32;
    let now = cx.v(id).round().max(0.0) as usize;
    for (i, c) in choices.iter().enumerate() {
        let key = Rect::from_min_size(r.min + vec2(wide * i as f32, 0.0), vec2(wide, r.height())).shrink(3.0);
        let full = format!("{} : {}", tr(name), tr(c));
        if pill(ui, key, (info(id).id, i), (tr(c), &full), i == now, cx.pal[1]) && i != now {
            set(app, cx, id, i as f32);
            app.engine.end_merge();
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_read_back_as_it_is_shown() {
        for id in ParamId::ALL.into_iter().filter(|id| !info(*id).choices.is_empty() || info(*id).unit != orion_dsp::Unit::Toggle) {
            if matches!(id, ParamId::Mode | ParamId::ChorusType | ParamId::RefLMode | ParamId::RefRMode | ParamId::ChaosNonlin) {
                continue;
            }
            let p = info(id);
            for k in 0..=10 {
                let v = p.from_normalized(k as f32 / 10.0);
                let back = typed(id, &value(id, v)).unwrap() as f32;
                assert_eq!(value(id, back), value(id, v), "{}", p.id);
            }
        }
        assert_eq!(typed(ParamId::HfDamp, "4,5 k"), Some(4500.0));
        assert_eq!(typed(ParamId::Predelay, "0.05 s"), Some(0.05));
    }

    #[test]
    fn the_window_works_every_space_and_its_presets_undo() {
        let mut app = SoundApp::new(orion_engine::Engine::default(), None, crate::Services::default());
        let made = app.run("track.new", json!({"kind": "audio", "format": "stereo"})).unwrap();
        let track = TrackId(made["tracks"][0].as_u64().unwrap());
        app.run("mix.insert", json!({"track": track.0, "slot": 1, "plugin": ID})).unwrap();
        let mut h = egui_kittest::Harness::builder()
            .with_context_setup(crate::framework::install_headless)
            .with_size(SIZE + vec2(30.0, 30.0))
            .build_ui_state(
                move |ui, app: &mut SoundApp| {
                    crate::fonts::install(ui.ctx(), true);
                    let ins = app.engine.session().track(track).unwrap().mixer.inserts[1].clone().unwrap();
                    show(app, ui, track, 1, &ins);
                },
                app,
            );
        use egui_kittest::kittest::Queryable;
        h.run_steps(3);
        let of = |h: &egui_kittest::Harness<'_, SoundApp>, id: &str| {
            h.state().engine.session().track(track).unwrap().mixer.inserts[1].as_ref().unwrap().params.get(id).copied()
        };
        for (i, name) in MODES.iter().enumerate() {
            h.get_by_label(name).click();
            h.run_steps(3);
            assert_eq!(of(&h, "mode"), Some(i as f32), "{name}");
        }
        h.get_by_label("Next preset").click();
        h.run_steps(3);
        assert_eq!(of(&h, "chaos"), Some(presets().iter().find(|p| p.mode == Mode::Chaos).unwrap().values[ParamId::Chaos.index()]));
        h.state_mut().run("edit.undo", json!({})).unwrap();
        assert_eq!(of(&h, "chaos").unwrap_or(0.0), 0.0);
        for view in VIEWS {
            h.get_by_label(view).click();
            h.run_steps(3);
        }
    }
}
