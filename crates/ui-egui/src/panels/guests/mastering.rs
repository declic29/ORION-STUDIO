//! The mastering chain: the equalizer over the spectrum, the modules in the order the sound goes through them, the settings
//! of the one chosen, and the loudness beside them. The window of Open Mastering Studio, with Orion-Studio's logo.

use super::{Cx, DIM, GOOD, HOT, INK, Plot, WARM, bell, choices, column, falling, key, knob, list, meter, presets, press, section, shelf, tr};
use crate::SoundApp;
use crate::theme::{bold, mono, regular};
use crate::widgets::show_focus;
use egui::{Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use orion_dsp::plugins::guests::mastering::{INFO, LUFS, PRESETS, RESET};
use orion_model::{Insert, TrackId};

pub(in crate::panels) const SIZE: egui::Vec2 = vec2(1120.0, 660.0);
const BLUE: Color32 = Color32::from_rgb(78, 190, 250);
const ORANGE: Color32 = Color32::from_rgb(255, 178, 66);
/// What the presets leave alone: what is only for listening, and what the master is made for.
const KEPT: &[&str] = &["bypass", "match", "monitor", "target", "out_gain", "dither_bits", "dither_shape"];

/// The modules, in the order the sound goes through them, each with its switch.
const MODULES: [(&str, &str); 8] = [
    ("Input", ""),
    ("Equaliser", "eq_on"),
    ("Multiband", "mb_on"),
    ("Glue", "bus_on"),
    ("Saturation", "sat_on"),
    ("Stereo", "img_on"),
    ("Limiter", "lim_on"),
    ("Output", ""),
];

pub(in crate::panels) fn show(app: &mut SoundApp, ui: &mut Ui, tid: TrackId, slot: usize, ins: &Insert) {
    let cx = Cx::new((tid, slot), ins, &INFO, BLUE, super::plain);
    super::chassis(ui, &cx, SIZE, [Color32::from_rgb(28, 31, 38), Color32::from_rgb(17, 19, 24)], |ui, r| {
        header(app, ui, &cx, r.with_max_y(r.top() + 54.0));
        let right = Rect::from_min_max(pos2(r.right() - 230.0, r.top() + 56.0), r.max - vec2(10.0, 10.0));
        let left = Rect::from_min_max(r.min + vec2(10.0, 56.0), pos2(right.left() - 10.0, r.bottom() - 10.0));
        let id = egui::Id::unique(("mastering_module", tid.0, slot));
        let mut module: usize = ui.data(|d| d.get_temp(id)).unwrap_or(1);
        let plot = Plot { r: Rect::from_min_max(left.min, pos2(left.right(), left.top() + 296.0)), most: 15.0 };
        curve(app, ui, &cx, &plot, &mut module);
        let row = Rect::from_min_size(pos2(left.left(), plot.r.bottom() + 12.0), vec2(left.width(), 34.0));
        chain(app, ui, &cx, row, &mut module);
        ui.data_mut(|d| d.insert_temp(id, module));
        settings(app, ui, &cx, Rect::from_min_max(pos2(left.left(), row.bottom() + 10.0), left.max), module);
        loudness(app, ui, &cx, right);
    });
}

fn header(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let logo = Rect::from_center_size(pos2(r.left() + 34.0, r.center().y), vec2(42.0 * 513.0 / 505.0, 42.0));
    crate::dashboard::paint_picture(
        ui.painter(),
        "mastering logo",
        include_bytes!("../../../../../assets/app-icon/orion-logo.png"),
        logo,
        Color32::WHITE,
    );
    let title = ui.painter().text(pos2(logo.right() + 10.0, r.center().y), Align2::LEFT_CENTER, "MASTERING", bold(19.0), INK);
    ui.painter().text(pos2(title.right() + 7.0, r.center().y), Align2::LEFT_CENTER, "STUDIO", bold(19.0), BLUE);
    let at = |x: f32, wide: f32| Rect::from_min_size(pos2(r.left() + x, r.center().y - 14.0), vec2(wide, 28.0));
    presets(app, ui, cx, &PRESETS, KEPT, at(272.0, 280.0));
    key(app, ui, cx, "bypass", ("Compare", "The sound as it came in"), at(566.0, 96.0));
    key(app, ui, cx, "match", ("Same Level", "Compares at the same loudness"), at(668.0, 116.0));
    choices(app, ui, cx, ("monitor", "Monitor"), at(796.0, 314.0));
}

/// The bands: switch, frequency, gain, width, label, name and colour.
type Band = (&'static str, &'static str, &'static str, &'static str, &'static str, &'static str, Color32);
const BANDS: [Band; 7] = [
    ("hp_on", "hp_freq", "", "", "LC", "Low Cut", Color32::from_rgb(168, 130, 226)),
    ("", "ls_freq", "ls_gain", "", "LS", "Low Shelf", Color32::from_rgb(238, 88, 84)),
    ("", "p1_freq", "p1_gain", "p1_q", "1", "Bell 1", Color32::from_rgb(255, 170, 70)),
    ("", "p2_freq", "p2_gain", "p2_q", "2", "Bell 2", Color32::from_rgb(250, 228, 84)),
    ("", "p3_freq", "p3_gain", "p3_q", "3", "Bell 3", Color32::from_rgb(104, 200, 108)),
    ("", "hs_freq", "hs_gain", "", "HS", "High Shelf", Color32::from_rgb(86, 190, 246)),
    ("lp_on", "lp_freq", "", "", "HC", "High Cut", Color32::from_rgb(150, 160, 200)),
];

/// The gain of the whole equalizer at `hz`.
fn gain_at(cx: &Cx<'_>, hz: f32) -> f32 {
    let mut db = shelf(hz, cx.v("ls_freq"), cx.v("ls_gain"), true) + shelf(hz, cx.v("hs_freq"), cx.v("hs_gain"), false);
    for (freq, gain, q) in [("p1_freq", "p1_gain", "p1_q"), ("p2_freq", "p2_gain", "p2_q"), ("p3_freq", "p3_gain", "p3_q")] {
        db += bell(hz, cx.v(freq), cx.v(gain), cx.v(q));
    }
    let cut = |ratio: f32, order: i32| -10.0 * (1.0 + ratio.powi(2 * order)).log10();
    if cx.on("hp_on") {
        db += cut(cx.v("hp_freq") / hz.max(1.0), 2 << cx.at("hp_slope").min(2));
    }
    if cx.on("lp_on") {
        db += cut(hz / cx.v("lp_freq").max(1.0), 2);
    }
    db
}

fn curve(app: &mut SoundApp, ui: &Ui, cx: &Cx<'_>, plot: &Plot, module: &mut usize) {
    plot.grid(ui.painter(), 6.0);
    plot.spectrum(ui, cx, BLUE);
    let on = cx.on("eq_on");
    plot.curve(ui.painter(), |hz| gain_at(cx, hz), if on { ORANGE } else { DIM.gamma_multiply(0.5) });
    for (switch, freq, gain, q, label, name, tint) in BANDS {
        let used = switch.is_empty() || cx.on(switch);
        let at = (cx.v(freq), if gain.is_empty() { 0.0 } else { cx.v(gain) });
        let (resp, to) = plot.handle(ui, (freq, label, tr(name)), at, tint, on && used);
        if let Some((hz, db)) = to {
            let clamp = |id: &str, v: f32| INFO.param(id).map_or(v, |p| p.clamp(v));
            let mut all = vec![(freq, clamp(freq, hz))];
            if !gain.is_empty() {
                all.push((gain, clamp(gain, db)));
            } else if !used {
                // A cut that is moved is wanted.
                all.push((switch, 1.0));
            }
            cx.set_all(app, freq, &all);
            *module = 1;
        }
        let turned = if resp.hovered() && !q.is_empty() { ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta.y)) } else { 0.0 };
        if turned != 0.0
            && let Some(p) = INFO.param(q)
        {
            cx.set(app, q, p.clamp(cx.v(q) * (turned * 0.004).exp()));
        }
        if resp.double_clicked() {
            if gain.is_empty() {
                cx.set(app, switch, if used { 0.0 } else { 1.0 });
            } else {
                cx.set(app, gain, 0.0);
            }
        }
        if resp.drag_stopped() || resp.double_clicked() {
            app.engine.end_merge();
        }
        if !resp.dragged() {
            let read = |id: &str| INFO.param(id).map_or_else(String::new, |p| super::plain(p, cx.v(id)));
            let hint = if q.is_empty() { String::new() } else { format!("  ·  Q {}\n{}", read(q), tr("Wheel: how wide")) };
            let level = if gain.is_empty() { String::new() } else { format!("  ·  {}", read(gain)) };
            resp.on_hover_text(format!("{}  ·  {}{level}{hint}", tr(name), read(freq)));
        }
    }
}

/// The modules side by side: a click shows one's settings, and its lamp turns it on or off.
fn chain(app: &mut SoundApp, ui: &Ui, cx: &Cx<'_>, r: Rect, module: &mut usize) {
    for (i, (name, switch)) in MODULES.into_iter().enumerate() {
        let at = column(r, i, MODULES.len()).shrink2(vec2(6.0, 0.0));
        let resp = ui.interact(at, ui.scope_id().with(("mastering_module", i)), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, *module == i, tr(name)));
        let p = ui.painter();
        let chosen = *module == i;
        let fill = if chosen { Color32::from_rgb(58, 68, 84) } else { Color32::from_rgb(35, 39, 47) };
        let edge = if chosen { BLUE } else { Color32::from_white_alpha(if resp.hovered() { 60 } else { 26 }) };
        p.rect(at, 6.0, fill, Stroke::new(if chosen { 1.5 } else { 1.0 }, edge), StrokeKind::Inside);
        if i > 0 {
            let x = at.left() - 6.0;
            p.line(vec![pos2(x - 2.0, at.center().y - 4.0), pos2(x + 2.0, at.center().y), pos2(x - 2.0, at.center().y + 4.0)], Stroke::new(1.3, DIM));
        }
        let room = if switch.is_empty() { at } else { at.with_min_x(at.left() + 20.0) };
        super::fitted(p, room, tr(name), 11.5, INK);
        show_focus(p, at, &resp);
        if resp.clicked() {
            *module = i;
        }
        if switch.is_empty() {
            continue;
        }
        let lamp = pos2(at.left() + 14.0, at.center().y);
        let on = cx.on(switch);
        let light = ui.interact(Rect::from_center_size(lamp, egui::Vec2::splat(22.0)), ui.scope_id().with(("mastering_lamp", i)), Sense::click());
        light.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, crate::localized_format!("{name} on", name = tr(name))));
        if on {
            p.circle_filled(lamp, 8.5, GOOD.gamma_multiply(0.25));
        }
        p.circle(lamp, 5.0, if on { GOOD } else { Color32::from_rgb(52, 56, 66) }, Stroke::new(1.0, Color32::from_white_alpha(50)));
        if light.has_focus() {
            p.circle_stroke(lamp, 9.0, Stroke::new(1.5, INK));
        }
        if light.clicked() {
            cx.set(app, switch, if on { 0.0 } else { 1.0 });
            app.engine.end_merge();
        }
    }
}

/// Knobs side by side, from the left.
fn knobs(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect, wide: f32, all: &[(&str, &str, &str)]) {
    for (i, k) in all.iter().enumerate() {
        knob(app, ui, cx, *k, Rect::from_min_size(r.min + vec2(wide * i as f32, 0.0), vec2(wide, r.height())), 46.0);
    }
}

fn settings(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect, module: usize) {
    let name = MODULES.get(module).map_or("Equaliser", |(n, _)| *n);
    let r = section(ui.painter(), r, name, BLUE);
    match module {
        0 => {
            knobs(app, ui, cx, r.shrink2(vec2(10.0, 30.0)), 120.0, &[("in_gain", "Input Gain", "The level that goes into the chain")]);
            let words = tr("Modules are played from left to right. Aim for peaks near -6 dB at the input.");
            ui.painter().text(pos2(r.left() + 160.0, r.center().y), Align2::LEFT_CENTER, words, regular(12.0), DIM);
        }
        2 => multiband(app, ui, cx, r),
        3 => glue(app, ui, cx, r),
        4 => saturation(app, ui, cx, r),
        5 => stereo(app, ui, cx, r),
        6 => limiter(app, ui, cx, r),
        7 => output(app, ui, cx, r),
        _ => equalizer(app, ui, cx, r),
    }
}

/// A part of a module's settings, with its name.
fn part(ui: &Ui, r: Rect, name: &str) -> Rect {
    let p = ui.painter();
    p.rect_filled(r, 5.0, Color32::from_white_alpha(7));
    p.text(r.min + vec2(9.0, 11.0), Align2::LEFT_CENTER, tr(name), bold(10.5), DIM);
    Rect::from_min_max(r.min + vec2(3.0, 18.0), r.max - vec2(3.0, 2.0))
}

/// `r` cut in columns of these parts, with a gap.
fn cut<const N: usize>(r: Rect, parts: [f32; N]) -> [Rect; N] {
    let whole: f32 = parts.iter().sum();
    let room = r.width() - 6.0 * (N as f32 - 1.0);
    let mut x = r.left();
    parts.map(|p| {
        let at = Rect::from_min_size(pos2(x, r.top()), vec2(room * p / whole, r.height()));
        x = at.right() + 6.0;
        at
    })
}

fn equalizer(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let [low, ls, b1, b2, b3, hs, high] = cut(r, [1.15, 0.8, 1.45, 1.45, 1.45, 0.8, 0.95]);
    let two = |app: &mut SoundApp, ui: &mut Ui, at: Rect, top: (&str, &str), bottom: (&str, &str)| {
        let half = at.height() * 0.5;
        knob(app, ui, cx, (top.0, top.1, ""), Rect::from_min_size(at.min, vec2(at.width(), half)), 34.0);
        knob(app, ui, cx, (bottom.0, bottom.1, ""), Rect::from_min_size(at.min + vec2(0.0, half), vec2(at.width(), half)), 34.0);
    };
    let at = part(ui, low, "Low Cut");
    key(app, ui, cx, "hp_on", ("On", "Low Cut"), Rect::from_min_size(at.min + vec2(4.0, 2.0), vec2(40.0, 22.0)));
    list(app, ui, cx, ("hp_slope", "Slope"), Rect::from_min_size(at.min + vec2(4.0, 28.0), vec2(at.width() - 8.0, 40.0)));
    knob(app, ui, cx, ("hp_freq", "Frequency", ""), Rect::from_min_max(pos2(at.left(), at.center().y), at.max), 34.0);
    let shelf = part(ui, ls, "Low Shelf");
    two(app, ui, shelf, ("ls_gain", "Gain"), ("ls_freq", "Frequency"));
    for (place, name, [gain, freq, q]) in [
        (b1, "Bell 1", ["p1_gain", "p1_freq", "p1_q"]),
        (b2, "Bell 2", ["p2_gain", "p2_freq", "p2_q"]),
        (b3, "Bell 3", ["p3_gain", "p3_freq", "p3_q"]),
    ] {
        let at = part(ui, place, name);
        two(app, ui, column(at, 0, 2), (gain, "Gain"), (freq, "Frequency"));
        knob(
            app,
            ui,
            cx,
            (q, "Q", "How narrow the band is"),
            Rect::from_min_size(pos2(at.center().x, at.top()), vec2(at.width() * 0.5, at.height() * 0.5)),
            34.0,
        );
    }
    let shelf = part(ui, hs, "High Shelf");
    two(app, ui, shelf, ("hs_gain", "Gain"), ("hs_freq", "Frequency"));
    let at = part(ui, high, "High Cut");
    key(app, ui, cx, "lp_on", ("On", "High Cut"), Rect::from_min_size(at.min + vec2(4.0, 2.0), vec2(40.0, 22.0)));
    list(app, ui, cx, ("eq_mode", "Channels"), Rect::from_min_size(at.min + vec2(4.0, 28.0), vec2(at.width() - 8.0, 40.0)));
    knob(app, ui, cx, ("lp_freq", "Frequency", ""), Rect::from_min_max(pos2(at.left(), at.center().y), at.max), 34.0);
}

fn multiband(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let [cross, low, mid, high] = cut(r, [0.75, 1.6, 1.6, 1.6]);
    let at = part(ui, cross, "Crossover");
    let half = at.height() * 0.36;
    knob(app, ui, cx, ("mb_low", "Low Band", ""), Rect::from_min_size(at.min, vec2(at.width(), half)), 32.0);
    knob(app, ui, cx, ("mb_high", "High Band", ""), Rect::from_min_size(at.min + vec2(0.0, half), vec2(at.width(), half)), 32.0);
    let keys = Rect::from_min_max(pos2(at.left() + 3.0, at.top() + 2.0 * half + 2.0), at.max - vec2(3.0, 1.0));
    let row = |i: usize| Rect::from_min_size(keys.min + vec2(0.0, keys.height() * 0.5 * i as f32), vec2(keys.width(), keys.height() * 0.5 - 3.0));
    key(app, ui, cx, "mb_linear", ("Linear", "Linear phase: the bands add up without a turn, later"), row(0));
    key(app, ui, cx, "mb_auto", ("Auto Release", "The release follows the sound"), row(1));
    for (i, (place, name)) in [(low, "Low Band"), (mid, "Mid Band"), (high, "High Band")].into_iter().enumerate() {
        let at = part(ui, place, name);
        let id = |what: &str| format!("mb{i}_{what}");
        let keys = Rect::from_min_size(pos2(place.right() - 110.0, place.top() + 2.0), vec2(106.0, 17.0));
        key(app, ui, cx, &id("byp"), ("Bypass", &format!("{} : {}", tr(name), tr("Bypass"))), column(keys, 0, 2).shrink2(vec2(1.0, 0.0)));
        key(app, ui, cx, &id("solo"), ("Solo", &format!("{} : {}", tr(name), tr("Solo"))), column(keys, 1, 2).shrink2(vec2(1.0, 0.0)));
        let half = (at.height() - 8.0) * 0.5;
        let top = Rect::from_min_size(at.min, vec2(at.width(), half));
        for (k, (what, name)) in [("thr", "Threshold"), ("ratio", "Ratio"), ("gain", "Gain")].into_iter().enumerate() {
            knob(app, ui, cx, (&id(what), name, ""), column(top, k, 3), 34.0);
        }
        let under = top.translate(vec2(0.0, half));
        for (k, (what, name)) in [("att", "Attack"), ("rel", "Release")].into_iter().enumerate() {
            knob(app, ui, cx, (&id(what), name, ""), column(under, k, 2), 34.0);
        }
        let bar = Rect::from_min_max(pos2(at.left() + 5.0, at.bottom() - 6.0), pos2(at.right() - 5.0, at.bottom() - 1.0));
        super::lamps(ui.painter(), bar, cx.seen(i) / 12.0, |_| WARM);
    }
}

/// A row of knobs in the middle, and what goes under it.
fn rows(r: Rect) -> (Rect, Rect) {
    let top = Rect::from_min_size(r.min + vec2(6.0, 8.0), vec2(r.width() - 12.0, 112.0));
    (top, Rect::from_min_max(pos2(r.left() + 10.0, top.bottom() + 8.0), r.max))
}

fn glue(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let (top, under) = rows(r);
    knobs(
        app,
        ui,
        cx,
        top,
        108.0,
        &[
            ("bus_thr", "Threshold", ""),
            ("bus_ratio", "Ratio", ""),
            ("bus_att", "Attack", ""),
            ("bus_rel", "Release", ""),
            ("bus_makeup", "Makeup", ""),
            ("bus_mix", "Mix", "How much of the compressed sound and how much of the untouched one"),
            ("bus_hpf", "Sidechain Low Cut", "The compressor doesn't hear what is below"),
        ],
    );
    let bar = Rect::from_min_size(under.min + vec2(0.0, 18.0), vec2(under.width() * 0.6, 8.0));
    ui.painter().text(under.min + vec2(0.0, 6.0), Align2::LEFT_CENTER, format!("{}  {:.1} dB", tr("Gain Reduction"), cx.seen(3)), regular(11.0), DIM);
    super::lamps(ui.painter(), bar, cx.seen(3) / 12.0, |_| WARM);
}

fn saturation(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let (top, under) = rows(r);
    choices(app, ui, cx, ("sat_type", "Type"), Rect::from_min_size(under.min + vec2(0.0, 8.0), vec2(620.0, 28.0)));
    knobs(app, ui, cx, top, 120.0, &[("sat_drive", "Drive", ""), ("sat_mix", "Mix", "")]);
}

fn stereo(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let (top, under) = rows(r);
    knobs(
        app,
        ui,
        cx,
        top,
        112.0,
        &[
            ("img_xlow", "Low Crossover", ""),
            ("img_xhigh", "High Crossover", ""),
            ("img_low", "Low Width", "0 % is mono, 100 % as it is"),
            ("img_mid", "Mid Width", "0 % is mono, 100 % as it is"),
            ("img_high", "High Width", "0 % is mono, 100 % as it is"),
            ("img_mono_freq", "Mono Below", ""),
        ],
    );
    let row = Rect::from_min_size(under.min + vec2(0.0, 8.0), vec2(620.0, 28.0));
    for (i, (id, name, tip)) in [
        ("img_mono", "Mono Bass", "What is below the frequency goes to the middle"),
        ("img_safe", "Mono-Safe", "Holds the width back where mono would lose sound"),
        ("img_linear", "Linear", "Linear phase: the bands add up without a turn, later"),
    ]
    .into_iter()
    .enumerate()
    {
        key(app, ui, cx, id, (name, tip), column(row, i, 3).shrink2(vec2(3.0, 0.0)));
    }
}

fn limiter(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let (top, under) = rows(r);
    knobs(
        app,
        ui,
        cx,
        top,
        120.0,
        &[
            ("lim_gain", "Gain", "How much louder the master gets"),
            ("lim_ceiling", "Ceiling", "No peak goes over it"),
            ("lim_release", "Release", ""),
        ],
    );
    let row = Rect::from_min_size(under.min + vec2(0.0, 8.0), vec2(520.0, 28.0));
    key(app, ui, cx, "lim_tp", ("True Peak", "Also holds the peaks between the samples"), column(row, 0, 3).shrink2(vec2(3.0, 0.0)));
    choices(app, ui, cx, ("lim_style", "Style"), Rect::from_min_max(pos2(column(row, 1, 3).left() + 8.0, row.top()), row.max));
}

fn output(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let (top, under) = rows(r);
    knobs(app, ui, cx, top, 120.0, &[("out_gain", "Output Gain", "After the limiter: down only, so that nothing goes over")]);
    let row = Rect::from_min_size(under.min + vec2(0.0, 8.0), vec2(520.0, 28.0));
    choices(app, ui, cx, ("dither_bits", "Dither"), Rect::from_min_size(row.min, vec2(330.0, 28.0)));
    key(app, ui, cx, "dither_shape", ("Noise Shaping", "Puts the dither where the ear hears it least"), row.with_min_x(row.left() + 342.0));
    ui.painter().text(
        row.left_bottom() + vec2(2.0, 14.0),
        Align2::LEFT_CENTER,
        tr("Dither: the last step of a master of 16 or 24 bits"),
        regular(11.0),
        DIM,
    );
}

/// The levels, what each compressor holds back, and the loudness of the master against its target.
fn loudness(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let r = section(ui.painter(), r, "Loudness", BLUE);
    let (input, out) = cx.live.as_ref().map_or(([-144.0; 2], [-144.0; 2]), |l| (l.take_input_peaks(), l.take_peaks()));
    for (i, (name, peaks)) in [("Input", falling(ui, cx, "in", input)), ("Output", falling(ui, cx, "out", out))].into_iter().enumerate() {
        let at = column(Rect::from_min_size(r.min, vec2(r.width(), 168.0)), i, 2);
        ui.painter().text(pos2(at.center().x, at.top() + 5.0), Align2::CENTER_CENTER, tr(name), bold(10.5), DIM);
        meter(ui.painter(), Rect::from_center_size(at.center() + vec2(0.0, 2.0), vec2(40.0, 134.0)), peaks);
        let peak = peaks[0].max(peaks[1]);
        let words = if peak <= -100.0 { "−∞".to_owned() } else { format!("{peak:.1}") };
        ui.painter().text(pos2(at.center().x, at.bottom() - 7.0), Align2::CENTER_CENTER, words, mono(10.5), if peak > 0.0 { HOT } else { INK });
    }
    let p = ui.painter();
    let mut y = r.top() + 180.0;
    for (i, name) in ["Low Band", "Mid Band", "High Band", "Glue", "Limiter"].into_iter().enumerate() {
        let held = cx.seen(i);
        p.text(pos2(r.left() + 2.0, y), Align2::LEFT_CENTER, tr(name), regular(10.5), DIM);
        let bar = Rect::from_min_size(pos2(r.left() + 62.0, y - 3.5), vec2(r.width() - 104.0, 7.0));
        p.rect_filled(bar, 2.0, Color32::from_black_alpha(110));
        p.rect_filled(bar.with_min_x(bar.right() - bar.width() * (held / 12.0).clamp(0.0, 1.0)), 2.0, ORANGE);
        p.text(pos2(r.right() - 2.0, y), Align2::RIGHT_CENTER, format!("{:.1}", -held), mono(10.0), INK);
        y += 16.0;
    }
    figures(app, ui, cx, Rect::from_min_max(pos2(r.left(), y + 2.0), r.max));
}

fn lufs(v: f32) -> String {
    if v <= -99.0 { "−∞".to_owned() } else { format!("{v:.1}") }
}

fn figures(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let target = LUFS.get(cx.at("target")).copied().unwrap_or(-14.0);
    let whole = if cx.live.is_some() { cx.seen(5) } else { -100.0 };
    let off = whole - target;
    let tint = match off.abs() {
        _ if whole <= -99.0 => DIM,
        o if o <= 0.5 => GOOD,
        o if o <= 2.0 => WARM,
        _ => HOT,
    };
    let p = ui.painter();
    p.text(r.min + vec2(2.0, 8.0), Align2::LEFT_CENTER, tr("Integrated LUFS"), bold(10.5), DIM);
    p.text(r.min + vec2(2.0, 34.0), Align2::LEFT_CENTER, lufs(whole), bold(28.0), tint);
    if whole > -99.0 {
        p.text(pos2(r.right() - 2.0, r.top() + 36.0), Align2::RIGHT_CENTER, format!("{off:+.1} LU"), mono(11.0), tint);
    }
    let known = cx.live.is_some();
    let read = |i: usize, unit: &str| if known { format!("{} {unit}", lufs(cx.seen(i))) } else { "—".to_owned() };
    let lines = [
        ("Momentary", read(6, "LUFS")),
        ("Short-term", read(7, "LUFS")),
        ("Loudness Range", if known { format!("{:.1} LU", cx.seen(8)) } else { "—".to_owned() }),
        ("True Peak", read(9, "dBTP")),
        ("Input", read(10, "LUFS")),
    ];
    for (i, (name, value)) in lines.into_iter().enumerate() {
        let y = r.top() + 62.0 + 16.0 * i as f32;
        p.text(pos2(r.left() + 2.0, y), Align2::LEFT_CENTER, tr(name), regular(10.5), DIM);
        let hot = name == "True Peak" && known && cx.seen(9) > cx.v("lim_ceiling") + 0.1;
        p.text(pos2(r.right() - 2.0, y), Align2::RIGHT_CENTER, value, mono(10.5), if hot { HOT } else { INK });
    }
    correlation(ui, Rect::from_min_size(r.min + vec2(2.0, 148.0), vec2(r.width() - 4.0, 24.0)), if known { cx.seen(12) } else { 1.0 });
    list(app, ui, cx, ("target", "Target"), Rect::from_min_size(r.min + vec2(0.0, 176.0), vec2(r.width(), 40.0)));
    let keys = Rect::from_min_size(r.min + vec2(0.0, 224.0), vec2(r.width(), 26.0));
    if press(
        ui,
        "mastering_target",
        column(keys, 0, 2).shrink2(vec2(2.0, 0.0)),
        (tr("Reach It"), tr("Sets the limiter's gain so that the master reaches the target")),
        false,
        BLUE,
    ) && whole > -99.0
        && let Some(gain) = INFO.param("lim_gain")
    {
        cx.set_all(app, "target", &[("lim_gain", gain.clamp(cx.v("lim_gain") - off)), ("lim_on", 1.0)]);
        app.engine.end_merge();
        restart(cx);
    }
    if press(
        ui,
        "mastering_reset",
        column(keys, 1, 2).shrink2(vec2(2.0, 0.0)),
        (tr("Start Over"), tr("Measures the loudness from here on")),
        false,
        BLUE,
    ) {
        restart(cx);
    }
}

fn restart(cx: &Cx<'_>) {
    if let Some(live) = &cx.live {
        live.ask(RESET);
    }
}

/// How alike both sides are: 1 is mono, below 0 mono loses sound.
fn correlation(ui: &Ui, r: Rect, v: f32) {
    let p = ui.painter();
    p.text(r.min + vec2(0.0, 6.0), Align2::LEFT_CENTER, tr("Correlation"), regular(10.5), DIM);
    p.text(pos2(r.right(), r.top() + 6.0), Align2::RIGHT_CENTER, format!("{v:+.2}"), mono(10.5), INK);
    let bar = Rect::from_min_size(r.min + vec2(0.0, 15.0), vec2(r.width(), 6.0));
    p.rect_filled(bar, 2.0, Color32::from_black_alpha(110));
    let x = egui::lerp(bar.x_range(), (v.clamp(-1.0, 1.0) + 1.0) * 0.5);
    let middle: Pos2 = bar.center();
    p.rect_filled(Rect::from_x_y_ranges(x.min(middle.x)..=x.max(middle.x), bar.y_range()), 2.0, if v < 0.0 { HOT } else { GOOD });
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::tests::{value, window};
    use super::*;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn every_module_opens_and_turns_on() {
        let (mut h, track) = window(INFO.id, SIZE, show);
        for (i, (name, switch)) in MODULES.into_iter().enumerate() {
            h.get_by_label(name).click();
            h.run_steps(3);
            let module: usize = h.ctx.data(|d| d.get_temp(egui::Id::unique(("mastering_module", track.0, 1usize)))).unwrap();
            assert_eq!(module, i, "{name}");
            if !switch.is_empty() {
                let before = value(&h, track, switch);
                h.get_by_label(&format!("{name} on")).click();
                h.run_steps(3);
                assert_eq!(value(&h, track, switch), 1.0 - before, "{name}");
            }
        }
    }

    #[test]
    fn a_band_is_dragged_and_its_wheel_makes_it_narrower() {
        let (mut h, track) = window(INFO.id, SIZE, show);
        let from = h.get_by_label("Bell 2, on the curve").rect().center();
        h.drag_at(from);
        h.run_steps(2);
        for k in 1..=5 {
            h.hover_at(from + vec2(10.0 * k as f32, -10.0 * k as f32));
            h.run_steps(1);
        }
        h.drop_at(from + vec2(50.0, -50.0));
        h.run_steps(3);
        assert!(value(&h, track, "p2_freq") > 1300.0 && value(&h, track, "p2_gain") > 3.0);
        h.state_mut().run("edit.undo", serde_json::json!({})).unwrap();
        assert_eq!((value(&h, track, "p2_freq"), value(&h, track, "p2_gain")), (1000.0, 0.0), "one step");
    }

    #[test]
    fn a_preset_leaves_the_delivery_alone() {
        let (mut h, track) = window(INFO.id, SIZE, show);
        h.state_mut().run("mix.insert_param", serde_json::json!({"track": track.0, "slot": 1, "param": "target", "value": 6})).unwrap();
        h.run_steps(2);
        for _ in 0..2 {
            h.get_by_label("Next preset").click();
            h.run_steps(3);
        }
        assert_eq!((value(&h, track, "lim_gain"), value(&h, track, "mb0_thr"), value(&h, track, "target")), (9.0, -22.0, 6.0));
    }
}
