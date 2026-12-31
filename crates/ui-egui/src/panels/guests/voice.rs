//! This Is The Voice: its chain from left to right, as its author laid it out.

use super::{Cx, DIM, HOT, INK, choices, column, falling, key, knob, lamps, meter, presets, press, section, tr};
use crate::SoundApp;
use crate::theme::{bold, regular};
use egui::{Align2, Color32, Rect, Ui, pos2, vec2};
use orion_dsp::plugins::guests::voice::{CANCEL, CLEAR_CLIPS, INFO, LISTEN, PRESETS, SLOW};
use orion_dsp::{ParamInfo, Unit};
use orion_model::{Insert, TrackId};

pub(in crate::panels) const SIZE: egui::Vec2 = vec2(1040.0, 430.0);
const AMBER: Color32 = Color32::from_rgb(255, 176, 33);
/// What the presets leave alone.
const KEPT: &[&str] = &["input_gain_db", "voice_register", "global_bypass"];

pub(super) fn shown(p: &ParamInfo, v: f32) -> String {
    match p.unit {
        Unit::Choice if p.id == "echo_note" => p.choices.get(v.round().max(0.0) as usize).copied().unwrap_or_default().to_owned(),
        _ => super::plain(p, v),
    }
}

pub(in crate::panels) fn show(app: &mut SoundApp, ui: &mut Ui, tid: TrackId, slot: usize, ins: &Insert) {
    let cx = Cx::new((tid, slot), ins, &INFO, AMBER, shown);
    auto_level(app, ui, &cx);
    super::chassis(ui, &cx, SIZE, [Color32::from_rgb(30, 32, 37), Color32::from_rgb(18, 19, 23)], |ui, r| {
        header(app, ui, &cx, r.with_max_y(r.top() + 52.0));
        let body = Rect::from_min_max(r.min + vec2(10.0, 56.0), r.max - vec2(10.0, 10.0));
        let widths = [98.0, 128.0, 162.0, 162.0, 162.0, 162.0, 98.0];
        let gap = (body.width() - widths.iter().sum::<f32>()) / 6.0;
        let mut x = body.left();
        let mut next = |wide: f32| {
            let at = Rect::from_min_size(pos2(x, body.top()), vec2(wide, body.height()));
            x += wide + gap;
            at
        };
        input(app, ui, &cx, next(widths[0]));
        compress(app, ui, &cx, next(widths[1]));
        tone(app, ui, &cx, next(widths[2]));
        color(app, ui, &cx, next(widths[3]));
        echo(app, ui, &cx, next(widths[4]));
        space(app, ui, &cx, next(widths[5]));
        output(app, ui, &cx, next(widths[6]));
    });
}

fn header(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let p = ui.painter();
    p.text(r.left_center() + vec2(18.0, -7.0), Align2::LEFT_CENTER, "THIS IS THE VOICE", bold(17.0), INK);
    p.text(r.left_center() + vec2(18.0, 11.0), Align2::LEFT_CENTER, tr("A whole vocal chain, without delay"), regular(11.0), DIM);
    let at = |x: f32, wide: f32| Rect::from_min_size(pos2(r.left() + x, r.center().y - 13.0), vec2(wide, 26.0));
    choices(app, ui, cx, ("voice_register", "Voice"), at(236.0, 210.0));
    presets(app, ui, cx, &PRESETS, KEPT, at(462.0, 280.0));
    let bpm = cx.seen(13);
    if bpm > 0.0 {
        ui.painter().text(at(752.0, 80.0).left_center(), Align2::LEFT_CENTER, format!("{bpm:.0} BPM"), regular(12.0), DIM);
    }
    key(app, ui, cx, "hpf_enabled", ("Low Cut", "Low cut before and after the chain"), at(830.0, 92.0));
    key(app, ui, cx, "global_bypass", ("Bypass", "Bypass"), at(930.0, 92.0));
}

/// The title of a section that has a switch: its key.
fn titled(app: &mut SoundApp, ui: &Ui, cx: &Cx<'_>, r: Rect, id: Option<&str>, name: &str) -> Rect {
    let inner = section(ui.painter(), r, if id.is_some() { "" } else { name }, AMBER);
    if let Some(id) = id {
        key(app, ui, cx, id, (name, name), Rect::from_min_size(r.min + vec2(8.0, 7.0), vec2(r.width() - 16.0, 24.0)));
    }
    Rect::from_min_max(pos2(inner.left(), r.top() + 40.0), inner.max)
}

/// Knobs two in a row.
fn pairs(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect, knobs: &[(&str, &str, &str)]) {
    for (i, k) in knobs.iter().enumerate() {
        let row = Rect::from_min_size(pos2(r.left(), r.top() + 104.0 * (i / 2) as f32), vec2(r.width(), 98.0));
        knob(app, ui, cx, *k, column(row, i % 2, 2), 46.0);
    }
}

fn input(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let r = titled(app, ui, cx, r, None, "Input");
    let bar = Rect::from_center_size(pos2(r.center().x, r.top() + 82.0), vec2(26.0, 138.0));
    let peaks = cx.live.as_ref().map_or([-144.0; 2], |l| l.take_input_peaks());
    let gain = cx.v("input_gain_db");
    meter(ui.painter(), bar, falling(ui, cx, "in", peaks.map(|p| p + gain)));
    clip(ui, cx, bar, cx.seen(9) > 0.5);
    let listens = cx.seen(3) > 0.5;
    let done = format!("{:.0} %", cx.seen(4) * 100.0);
    let word = if listens { done.as_str() } else { tr("Auto") };
    let place = Rect::from_center_size(pos2(r.center().x, r.top() + 172.0), vec2(66.0, 24.0));
    if press(ui, "voice_auto", place, (word, tr("Auto Level: listens to ten seconds of voice, then sets the input")), listens, AMBER)
        && let Some(live) = &cx.live
    {
        live.ask(if listens { CANCEL } else { LISTEN });
    }
    knob(
        app,
        ui,
        cx,
        ("input_gain_db", "Gain", "Input gain: the voice should reach the yellow at its loudest"),
        Rect::from_min_size(pos2(r.left(), r.bottom() - 116.0), vec2(r.width(), 108.0)),
        50.0,
    );
}

/// The lamp of a level that went over, put out by a click.
fn clip(ui: &Ui, cx: &Cx<'_>, bar: Rect, over: bool) {
    let r = Rect::from_center_size(pos2(bar.center().x, bar.top() - 9.0), vec2(26.0, 8.0));
    let resp = ui.interact(r.expand(3.0), ui.scope_id().with(("voice_clip", bar.left() as i32)), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, over, tr("Clip: click to clear")));
    ui.painter().rect_filled(r, 2.0, HOT.gamma_multiply(if over { 1.0 } else { 0.18 }));
    if resp.clicked()
        && let Some(live) = &cx.live
    {
        live.ask(CLEAR_CLIPS);
    }
}

fn compress(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let r = titled(app, ui, cx, r, None, "Compression");
    let tip = "Parallel and serial compression, then a limiter, which keep the voice in front";
    knob(app, ui, cx, ("compress_amount", "Amount", tip), Rect::from_min_size(r.min + vec2(0.0, 28.0), vec2(r.width(), 170.0)), 94.0);
    reduction(ui, Rect::from_min_size(pos2(r.left() + 6.0, r.top() + 236.0), vec2(r.width() - 12.0, 8.0)), cx.seen(0), "Gain Reduction");
}

/// How much something holds back, in dB.
fn reduction(ui: &Ui, r: Rect, db: f32, name: &str) {
    lamps(ui.painter(), r, db / 18.0, |_| AMBER);
    ui.painter().text(pos2(r.center().x, r.bottom() + 11.0), Align2::CENTER_CENTER, format!("{} {db:.1} dB", tr(name)), regular(10.0), DIM);
}

fn tone(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let r = titled(app, ui, cx, r, Some("tone_enabled"), "Tone");
    pairs(
        app,
        ui,
        cx,
        r,
        &[
            ("tone_body_db", "Body", "Low shelf, for the body of the voice"),
            ("tone_mid_db", "Mid Band", "Bell in the midrange"),
            ("tone_presence_db", "Presence", "Upper bell, for how well words are heard"),
            ("tone_air_db", "Air", "High boost that backs off on every s"),
        ],
    );
}

fn color(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let r = titled(app, ui, cx, r, Some("color_enabled"), "Color");
    pairs(
        app,
        ui,
        cx,
        r,
        &[
            ("color_deess", "De-Ess", "Softens every s"),
            ("color_saturate", "Saturation", "Harmonics beside the voice"),
            ("color_radio", "Radio", "Telephone filter"),
            ("color_double", "Double", "A second take at the sides"),
            ("color_chorus", "Chorus", "Wide copies that drift"),
        ],
    );
    let bar = Rect::from_min_size(pos2(r.center().x + 8.0, r.top() + 252.0), vec2(r.width() * 0.5 - 14.0, 7.0));
    lamps(ui.painter(), bar, cx.seen(1) / 18.0, |_| AMBER);
    let held = format!("−{:.1} dB", cx.seen(1));
    ui.painter().text(pos2(bar.center().x, bar.bottom() + 11.0), Align2::CENTER_CENTER, held, regular(10.5), DIM);
}

fn ducking(ui: &Ui, cx: &Cx<'_>, r: Rect) {
    ui.painter().text(pos2(r.left() + 2.0, r.bottom() - 10.0), Align2::LEFT_CENTER, tr("Ducking"), regular(10.5), DIM);
    let bar = Rect::from_min_max(pos2(r.left() + 62.0, r.bottom() - 13.0), pos2(r.right() - 4.0, r.bottom() - 7.0));
    lamps(ui.painter(), bar, cx.seen(2), |_| AMBER);
}

fn echo(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let r = titled(app, ui, cx, r, Some("echo_enabled"), "Echo");
    pairs(
        app,
        ui,
        cx,
        r,
        &[
            ("echo_send", "Send", "How much goes to the echo, in time with the session"),
            ("echo_repeats", "Repeats", "From one repeat to an almost endless tail"),
            ("echo_lofi", "Lofi", "Telephone filter on the repeats alone"),
            ("echo_note", "Note", "The time between repeats: T is a triplet, D dotted"),
        ],
    );
    let place = Rect::from_center_size(pos2(r.center().x, r.top() + 236.0), vec2(110.0, 24.0));
    key(app, ui, cx, "echo_bounce", ("Bounce", "Repeats go from side to side"), place);
    ducking(ui, cx, r);
}

fn space(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let r = titled(app, ui, cx, r, Some("space_enabled"), "Space");
    let rooms = [("space_room", "Room"), ("space_plate", "Plate"), ("space_hall", "Hall"), ("space_ambient", "Ambient")];
    pairs(app, ui, cx, r, &rooms.map(|(id, name)| (id, name, "")));
    // Each has a switch of its own.
    for (i, (id, name)) in rooms.into_iter().enumerate() {
        let id = format!("{id}_enabled");
        let at = pos2(r.left() + r.width() * 0.5 * (i % 2) as f32 + r.width() * 0.5 - 10.0, r.top() + 104.0 * (i / 2) as f32 + 24.0);
        let on = cx.on(&id);
        let resp = ui.interact(Rect::from_center_size(at, egui::Vec2::splat(18.0)), ui.scope_id().with(("voice_room", i)), egui::Sense::click());
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, crate::localized_format!("{name} on", name = tr(name))));
        ui.painter().circle(at, 5.0, if on { AMBER } else { Color32::from_rgb(48, 50, 57) }, egui::Stroke::new(1.0, Color32::from_white_alpha(40)));
        if resp.has_focus() {
            ui.painter().circle_stroke(at, 8.0, egui::Stroke::new(1.5, INK));
        }
        if resp.clicked() {
            cx.set(app, &id, if on { 0.0 } else { 1.0 });
            app.engine.end_merge();
        }
    }
    ducking(ui, cx, r);
}

fn output(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let r = titled(app, ui, cx, r, None, "Output");
    let bar = Rect::from_center_size(pos2(r.center().x, r.top() + 82.0), vec2(26.0, 138.0));
    let peaks = cx.live.as_ref().map_or([-144.0; 2], |l| l.take_peaks());
    meter(ui.painter(), bar, falling(ui, cx, "out", peaks));
    clip(ui, cx, bar, cx.seen(12) > 0.5);
    knob(app, ui, cx, ("output_gain_db", "Level", ""), Rect::from_min_size(pos2(r.left(), r.bottom() - 116.0), vec2(r.width(), 108.0)), 50.0);
}

/// Sets the input when Auto Level has heard enough.
fn auto_level(app: &mut SoundApp, ui: &Ui, cx: &Cx<'_>) {
    let Some(live) = &cx.live else { return };
    let id = egui::Id::unique(("voice_auto_level", cx.tid.0, cx.slot, Arc::as_ptr(live) as usize));
    let times = live.value(6);
    let before: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(times);
    if times > before {
        live.ask(SLOW);
        cx.set(app, "input_gain_db", live.value(5));
        app.engine.end_merge();
        app.ui.say(crate::localized_format!("Auto Level set the input to {db} dB", db = format!("{:+.1}", live.value(5))));
    }
    ui.data_mut(|d| d.insert_temp(id, times));
}

use std::sync::Arc;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::tests::{value, window};
    use super::*;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn its_keys_and_presets_work_and_a_preset_leaves_the_singer_alone() {
        let (mut h, track) = window(INFO.id, SIZE, show);
        let names = [
            ("Voice : Female", "voice_register", 2.0),
            ("Tone", "tone_enabled", 0.0),
            ("Bypass", "global_bypass", 1.0),
            ("Plate on", "space_plate_enabled", 0.0),
        ];
        for (name, id, to) in names {
            h.get_by_label(name).click();
            h.run_steps(3);
            assert_eq!(value(&h, track, id), to, "{name}");
        }
        for _ in 0..2 {
            h.get_by_label("Next preset").click();
            h.run_steps(3);
        }
        assert_eq!((value(&h, track, "compress_amount"), value(&h, track, "voice_register")), (45.0, 2.0));
        assert!(h.query_by_label("Natural Voice").is_some());
        h.state_mut().run("edit.undo", serde_json::json!({})).unwrap();
        assert_eq!(value(&h, track, "compress_amount"), 70.0);
    }
}
