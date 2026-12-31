//! Tube Channel: the preamplifier, the compressor with its curve, the equalizer with its own over the spectrum, and the output.

use super::{Cx, DIM, GOOD, HOT, INK, Plot, WARM, bell, column, falling, key, knob, lamps, level_tint, list, meter, presets, section, shelf, tr};
use crate::SoundApp;
use crate::theme::{bold, mono, regular};
use egui::{Align2, Color32, Pos2, Rect, Stroke, StrokeKind, Ui, pos2, vec2};
use orion_dsp::ParamInfo;
use orion_dsp::plugins::guests::tube_channel::{INFO, PRESETS};
use orion_model::{Insert, TrackId};

pub(in crate::panels) const SIZE: egui::Vec2 = vec2(1090.0, 470.0);
const CYAN: Color32 = Color32::from_rgb(64, 196, 244);
/// What the presets leave alone: how the unit is set up.
const KEPT: &[&str] = &[
    "inputtrim",
    "outputtrim",
    "alignment",
    "micz",
    "instz",
    "stereolink",
    "mains",
    "mainsvolts",
    "tolerances",
    "seed",
    "noise",
    "psumodel",
    "oversampling",
    "autogain",
    "delta",
];

/// The steps between the measured points of a knob.
fn between(points: &[(f32, f32)], x: f32) -> f32 {
    let i = points.partition_point(|(at, _)| *at < x).clamp(1, points.len() - 1);
    let ((x0, y0), (x1, y1)) = (points[i - 1], points[i]);
    y0 + (y1 - y0) * ((x - x0) / (x1 - x0)).clamp(0.0, 1.0)
}

/// The turn of a logarithmic knob.
fn taper(k: f32) -> f32 {
    (10f32.powf(2.0 * k) - 1.0) / 99.0
}

fn threshold(k: f32) -> f32 {
    -20.0 + 40.0 * k
}

/// The ratio its compressor has with the knob at `k`, as its author measured it.
fn ratio(k: f32) -> f32 {
    const OHMS: [(f32, f32); 10] = [
        (0.0, 6.71),
        (500.0, 5.61),
        (1000.0, 4.95),
        (2000.0, 4.13),
        (3000.0, 3.63),
        (5000.0, 3.06),
        (8000.0, 2.60),
        (12_000.0, 2.25),
        (20_000.0, 1.89),
        (40_000.0, 1.54),
    ];
    let measured = between(&OHMS, 25e3 * (1.0 - k.clamp(0.0, 1.0)).powi(3));
    (2.0 + 5.0 * (measured - 1.8) / (6.71 - 1.8)).clamp(2.0, 7.0)
}

fn level(v: f32, whole: f32) -> String {
    if v < 0.005 { tr("silent").to_owned() } else { format!("{:+.1} dB", 20.0 * (v / whole).log10()) }
}

fn low_mid(k: f32, times_ten: bool) -> f32 {
    let (a, b): (f32, f32) = if times_ten { (178.0, 2350.0) } else { (16.0, 214.0) };
    a * (b / a).powf(k)
}

fn high_mid(k: f32, times_ten: bool) -> f32 {
    let (a, b): (f32, f32) = if times_ten { (1800.0, 23_000.0) } else { (162.0, 2100.0) };
    a * (b / a).powf(k)
}

fn band(k: f32) -> f32 {
    (k - 0.5) * 24.0
}

/// What the controls stand for, by the formulas of its author.
pub(super) fn shown(p: &ParamInfo, v: f32) -> String {
    match p.id {
        "gain" => format!("{:.1} dB", 40.6 * v),
        "impedance" => {
            let ohms = 150.0 + 3250.0 * taper(v);
            if ohms >= 1000.0 { format!("{:.2} kΩ", ohms / 1000.0) } else { format!("{ohms:.0} Ω") }
        }
        "lowcut" => format!("{:.0} Hz", 11.2 * (250.0f32 / 11.2).powf(v)),
        "preout" => level(v, 1.0),
        "master" => level(v, 0.8),
        "compout" => level(taper(v), taper(0.88)),
        "threshold" => format!("{:+.1} dBm", threshold(v)),
        "ratio" => format!("{:.1}:1", ratio(v)),
        "attack" => format!("{:.1} ms", 1e3 * between(&[(0.0, 4.3e-3), (5e3, 10.8e-3), (20e3, 21.3e-3), (50e3, 33.3e-3)], 50e3 * taper(v))),
        "release" => format!("{:.0} ms", 1e3 * between(&[(0.0, 0.097), (0.25, 0.137), (0.5, 0.185), (0.75, 0.267), (1.0, 1.107)], v)),
        "low" | "high" | "lmlevel" | "hmlevel" => format!("{:+.1} dB", band(v)),
        "lmfreq" => format!("{:.0} Hz", low_mid(v, false)),
        "hmfreq" => super::hertz(high_mid(v, false)),
        "micz" => format!("{v:.0} Ω"),
        "instz" => format!("{:.1} kΩ", v / 1000.0),
        "mainsvolts" => format!("{:.0} %", v * 100.0),
        "seed" => format!("{:.0}", v.round()),
        _ => super::plain(p, v),
    }
}

pub(in crate::panels) fn show(app: &mut SoundApp, ui: &mut Ui, tid: TrackId, slot: usize, ins: &Insert) {
    let cx = Cx::new((tid, slot), ins, &INFO, CYAN, shown);
    super::chassis(ui, &cx, SIZE, [Color32::from_rgb(18, 30, 48), Color32::from_rgb(8, 14, 24)], |ui, r| {
        header(app, ui, &cx, r.with_max_y(r.top() + 50.0));
        let body = Rect::from_min_max(r.min + vec2(10.0, 52.0), r.max - vec2(10.0, 10.0));
        let mut x = body.left();
        let mut next = |wide: f32| {
            let at = Rect::from_min_size(pos2(x, body.top()), vec2(wide, body.height()));
            x += wide + 8.0;
            at
        };
        input(app, ui, &cx, next(226.0));
        compressor(app, ui, &cx, next(300.0));
        equalizer(app, ui, &cx, next(398.0));
        output(app, ui, &cx, next(122.0));
    });
}

fn header(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let title = ui.painter().text(r.left_center() + vec2(18.0, 0.0), Align2::LEFT_CENTER, "TUBE", bold(20.0), CYAN);
    ui.painter().text(pos2(title.right() + 7.0, r.center().y), Align2::LEFT_CENTER, "CHANNEL", bold(20.0), INK);
    let at = |x: f32, wide: f32| Rect::from_min_size(pos2(r.left() + x, r.center().y - 13.0), vec2(wide, 26.0));
    presets(app, ui, cx, &PRESETS, KEPT, at(250.0, 320.0));
    key(app, ui, cx, "autogain", ("Match Level", "Brings what comes out to the level of what goes in"), at(600.0, 122.0));
    key(app, ui, cx, "delta", ("Delta", "Hear only what it changes"), at(730.0, 100.0));
    let mut place = super::within(ui, at(940.0, 136.0));
    let open = place.add_sized(vec2(136.0, 26.0), egui::Button::new(tr("Setup")));
    egui::Popup::menu(&open).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| setup(app, ui, cx));
}

/// How the unit is set up: what it is fed by, how finely it is worked out, and what is real about it.
fn setup(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>) {
    let (r, _) = ui.allocate_exact_size(vec2(420.0, 262.0), egui::Sense::hover());
    let row = |i: usize| Rect::from_min_size(r.min + vec2(0.0, 46.0 * i as f32), vec2(r.width(), 40.0));
    for (i, all) in [[("oversampling", "Oversampling"), ("alignment", "0 VU Level")], [("mains", "Mains"), ("", "")]].into_iter().enumerate() {
        for (k, (id, name)) in all.into_iter().enumerate().filter(|(_, (id, _))| !id.is_empty()) {
            list(app, ui, cx, (id, name), column(row(i), k, 2).shrink2(vec2(6.0, 0.0)));
        }
    }
    let keys = [
        ("stereolink", "Stereo Link", "Both sides are compressed as one"),
        ("noise", "Noise", "The noise of the circuit"),
        ("psumodel", "Power Supply", "The rails give in as it works"),
    ];
    for (k, (id, name, tip)) in keys.into_iter().enumerate() {
        key(app, ui, cx, id, (name, tip), column(row(2), k, 3).shrink2(vec2(6.0, 7.0)));
    }
    let knobs = Rect::from_min_size(r.min + vec2(0.0, 146.0), vec2(r.width(), 110.0));
    for (k, (id, name, tip)) in [
        ("micz", "Microphone", "The impedance of what feeds the microphone input"),
        ("instz", "Instrument", "The impedance of what feeds the instrument input"),
        ("mainsvolts", "Mains Voltage", ""),
        ("seed", "Unit", "Each unit differs a little. It counts from the next time the effect is loaded"),
    ]
    .into_iter()
    .enumerate()
    {
        knob(app, ui, cx, (id, name, tip), column(knobs, k, 4), 48.0);
    }
}

/// Keys with their names, side by side.
fn keys(app: &mut SoundApp, ui: &Ui, cx: &Cx<'_>, r: Rect, all: &[(&str, &str, &str)]) {
    for (i, (id, name, tip)) in all.iter().enumerate() {
        key(app, ui, cx, id, (name, tip), column(r, i, all.len()).shrink2(vec2(2.0, 0.0)));
    }
}

/// A row of lamps with its name above it.
fn bar(ui: &Ui, r: Rect, name: &str, at: f32, tint: impl Fn(f32) -> Color32) {
    ui.painter().text(r.min + vec2(0.0, 6.0), Align2::LEFT_CENTER, tr(name), regular(10.5), DIM);
    lamps(ui.painter(), Rect::from_min_size(r.min + vec2(0.0, 15.0), vec2(r.width(), 7.0)), at, tint);
}

fn input(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let r = section(ui.painter(), r, "Preamp", CYAN);
    let row = |i: usize| Rect::from_min_size(r.min + vec2(0.0, 112.0 * i as f32), vec2(r.width(), 108.0));
    knob(app, ui, cx, ("gain", "Gain", "How hard the sound drives the tube"), column(row(0), 0, 2), 64.0);
    knob(app, ui, cx, ("inputtrim", "Input Trim", "The level that goes into the unit"), column(row(0), 1, 2), 48.0);
    knob(app, ui, cx, ("impedance", "Impedance", "What the microphone is loaded with"), column(row(1), 0, 3), 42.0);
    knob(app, ui, cx, ("lowcut", "Low Cut", ""), column(row(1), 1, 3), 42.0);
    knob(app, ui, cx, ("preout", "Output", "What goes on to the compressor"), column(row(1), 2, 3), 42.0);
    let low = Rect::from_min_size(r.min + vec2(2.0, 236.0), vec2(r.width() - 4.0, 24.0));
    bar(ui, low, "Tube Warmth", cx.seen(1) / 60.0, |k| {
        if k > 0.8 {
            HOT
        } else if k > 0.5 {
            WARM
        } else {
            GOOD
        }
    });
    let first = Rect::from_min_size(r.min + vec2(0.0, 278.0), vec2(r.width(), 26.0));
    keys(
        app,
        ui,
        cx,
        first,
        &[("instrument", "Instrument", "The instrument input instead of the microphone's"), ("gain20", "+20 dB", "20 dB more in the tube stage")],
    );
    keys(
        app,
        ui,
        cx,
        first.translate(vec2(0.0, 34.0)),
        &[
            ("phantom", "48 V", "Phantom power"),
            ("invert", "Phase", "Turns the polarity over"),
            ("platehigh", "High Plate", "The high plate voltage: cleaner. The low one is warmer"),
        ],
    );
}

fn compressor(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let r = section(ui.painter(), r, "Compressor", CYAN);
    let plot = Rect::from_min_size(r.min + vec2(2.0, 0.0), vec2(168.0, 150.0));
    transfer(ui, cx, plot);
    let side = Rect::from_min_max(pos2(plot.right() + 6.0, r.top() - 6.0), pos2(r.right(), plot.bottom() + 4.0));
    knob(app, ui, cx, ("threshold", "Threshold", ""), Rect::from_min_size(side.min, vec2(side.width(), side.height() * 0.5)), 38.0);
    knob(
        app,
        ui,
        cx,
        ("ratio", "Ratio", ""),
        Rect::from_min_size(side.min + vec2(0.0, side.height() * 0.5), vec2(side.width(), side.height() * 0.5)),
        38.0,
    );
    let row = Rect::from_min_size(r.min + vec2(0.0, 156.0), vec2(r.width(), 104.0));
    for (i, k) in
        [("attack", "Attack", ""), ("release", "Release", ""), ("compout", "Output", "Makes up for what is held back")].into_iter().enumerate()
    {
        knob(app, ui, cx, k, column(row, i, 3), 44.0);
    }
    let reduced = cx.seen(0).abs();
    bar(ui, Rect::from_min_size(r.min + vec2(2.0, 260.0), vec2(r.width() - 4.0, 22.0)), "Gain Reduction", reduced / 20.0, |_| WARM);
    let first = Rect::from_min_size(r.min + vec2(0.0, 292.0), vec2(r.width(), 26.0));
    keys(
        app,
        ui,
        cx,
        first,
        &[("comp", "Compressor", "Turns the compressor on or off"), ("autodetect", "Auto", "The detector follows the sound by itself")],
    );
    keys(
        app,
        ui,
        cx,
        first.translate(vec2(0.0, 32.0)),
        &[
            ("extsc", "Sidechain", "The compressor listens to the insert's sidechain"),
            ("ratiolimit", "Limiter", "A brickwall limiter in place of the compressor"),
        ],
    );
}

/// How loud comes out what goes in, with where the sound is now.
fn transfer(ui: &Ui, cx: &Cx<'_>, r: Rect) {
    let p = ui.painter();
    p.rect(r, 5.0, Color32::from_rgb(9, 11, 15), Stroke::new(1.0, Color32::from_white_alpha(22)), StrokeKind::Inside);
    let at = |x: f32, y: f32| pos2(r.left() + (x + 40.0) / 60.0 * r.width(), r.bottom() - (y + 40.0) / 60.0 * r.height());
    for db in [-30.0, -20.0, -10.0, 0.0, 10.0] {
        let faint = Stroke::new(1.0, Color32::from_white_alpha(if db == 0.0 { 34 } else { 14 }));
        p.vline(at(db, 0.0).x, r.y_range(), faint);
        p.hline(r.x_range(), at(0.0, db).y, faint);
        p.text(pos2(r.left() + 4.0, at(0.0, db).y), Align2::LEFT_CENTER, format!("{db:+.0}"), regular(8.5), DIM.gamma_multiply(0.8));
    }
    p.line_segment([at(-40.0, -40.0), at(20.0, 20.0)], Stroke::new(1.0, Color32::from_white_alpha(28)));
    let (knee, limit) = (threshold(cx.v("threshold")), cx.on("ratiolimit"));
    let slope = if limit { 0.0 } else { 1.0 / ratio(cx.v("ratio")) };
    let made = if limit { 0.0 } else { 20.0 * (taper(cx.v("compout")) / taper(0.88)).max(1e-3).log10() };
    let out = |x: f32| x.min(knee) + (x - knee).max(0.0) * slope + made;
    let curve: Vec<Pos2> = [-40.0, knee, 20.0].map(|x| at(x, out(x))).to_vec();
    let on = cx.on("comp") || limit;
    let clip = p.with_clip_rect(r.shrink(1.0));
    clip.add(egui::Shape::line(curve, Stroke::new(2.0, if on { CYAN } else { DIM.gamma_multiply(0.6) })));
    clip.circle_filled(at(knee, out(knee)), 4.5, if on { INK } else { DIM });
}

const BANDS: [(&str, &str, &str, Color32); 4] = [
    ("low", "L", "Low Band", Color32::from_rgb(255, 106, 90)),
    ("lmlevel", "LM", "Low Mid", Color32::from_rgb(90, 224, 122)),
    ("hmlevel", "HM", "High Mid", Color32::from_rgb(90, 180, 255)),
    ("high", "H", "High Band", Color32::from_rgb(255, 192, 74)),
];

fn equalizer(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let r = section(ui.painter(), r, "Equaliser", CYAN);
    let plot = Plot { r: Rect::from_min_size(r.min + vec2(2.0, 0.0), vec2(r.width() - 4.0, 178.0)), most: 15.0 };
    plot.grid(ui.painter(), 6.0);
    plot.spectrum(ui, cx, CYAN);
    let places = [
        (if cx.on("loshift") { 40.0 } else { 120.0 }, band(cx.v("low"))),
        (low_mid(cx.v("lmfreq"), cx.on("lmx10")), band(cx.v("lmlevel"))),
        (high_mid(cx.v("hmfreq"), cx.on("hmx10")), band(cx.v("hmlevel"))),
        (if cx.on("hishift") { 6000.0 } else { 18_000.0 }, band(cx.v("high"))),
    ];
    let wide = |id: &str| if cx.on(id) { 2.5 } else { 0.7 };
    let whole = |hz: f32| {
        shelf(hz, places[0].0, places[0].1, true)
            + bell(hz, places[1].0, places[1].1, wide("lmnarrow"))
            + bell(hz, places[2].0, places[2].1, wide("hmnarrow"))
            + shelf(hz, places[3].0, places[3].1, false)
    };
    let on = cx.on("eq");
    plot.curve(ui.painter(), whole, if on { INK } else { DIM.gamma_multiply(0.5) });
    for ((id, label, name, tint), at) in BANDS.into_iter().zip(places) {
        let (resp, to) = plot.handle(ui, (id, label, tr(name)), at, tint, on);
        if let Some((hz, db)) = to {
            let gain = (db / 24.0 + 0.5).clamp(0.0, 1.0);
            let turn = |low: f32, high: f32| ((hz / low).ln() / (high / low).ln()).clamp(0.0, 1.0);
            match id {
                "lmlevel" => cx.set_all(app, id, &[(id, gain), ("lmfreq", if cx.on("lmx10") { turn(178.0, 2350.0) } else { turn(16.0, 214.0) })]),
                "hmlevel" => {
                    cx.set_all(app, id, &[(id, gain), ("hmfreq", if cx.on("hmx10") { turn(1800.0, 23_000.0) } else { turn(162.0, 2100.0) })])
                }
                _ => cx.set(app, id, gain),
            }
        }
        if resp.double_clicked() {
            cx.set(app, id, 0.5);
        }
        if resp.drag_stopped() || resp.double_clicked() {
            app.engine.end_merge();
        }
    }
    let row = Rect::from_min_size(r.min + vec2(0.0, 184.0), vec2(r.width(), 100.0));
    let all = [
        ("low", "Low Band"),
        ("lmlevel", "Low Mid"),
        ("lmfreq", "Frequency"),
        ("hmlevel", "High Mid"),
        ("hmfreq", "Frequency"),
        ("high", "High Band"),
    ];
    for (i, (id, name)) in all.into_iter().enumerate() {
        knob(app, ui, cx, (id, name, ""), column(row, i, 6), 42.0);
    }
    let first = Rect::from_min_size(r.min + vec2(0.0, 292.0), vec2(r.width(), 26.0));
    keys(
        app,
        ui,
        cx,
        first,
        &[
            ("loshift", "40 Hz", "The low band works at 40 Hz instead of 120"),
            ("lmx10", "×10", "Low mid: ten times the frequency"),
            ("lmnarrow", "Narrow", "Low mid: a narrow band"),
            ("hmx10", "×10", "High mid: ten times the frequency"),
            ("hmnarrow", "Narrow", "High mid: a narrow band"),
            ("hishift", "6 kHz", "The high band works at 6 kHz instead of 18"),
        ],
    );
    key(app, ui, cx, "eq", ("Equaliser", "Turns the equalizer on or off"), first.translate(vec2(0.0, 32.0)).shrink2(vec2(2.0, 0.0)));
}

fn output(app: &mut SoundApp, ui: &mut Ui, cx: &Cx<'_>, r: Rect) {
    let r = section(ui.painter(), r, "Output", CYAN);
    knob(app, ui, cx, ("master", "Master", ""), Rect::from_min_size(r.min - vec2(0.0, 4.0), vec2(r.width(), 106.0)), 56.0);
    knob(
        app,
        ui,
        cx,
        ("outputtrim", "Trim", "The level that comes out of the unit"),
        Rect::from_min_size(r.min + vec2(0.0, 98.0), vec2(r.width(), 92.0)),
        38.0,
    );
    let peaks = falling(ui, cx, "out", cx.live.as_ref().map_or([-144.0; 2], |l| l.take_peaks()));
    let bar = Rect::from_center_size(pos2(r.center().x, r.top() + 245.0), vec2(30.0, 92.0));
    meter(ui.painter(), bar, peaks);
    let peak = peaks[0].max(peaks[1]);
    let words = if peak <= -100.0 { "−∞".to_owned() } else { format!("{peak:.1}") };
    ui.painter().text(pos2(r.center().x, bar.bottom() + 11.0), Align2::CENTER_CENTER, words, mono(11.5), level_tint((peak + 60.0) / 60.0));
    let over = cx.seen(2) > 0.5;
    let lamp = pos2(r.right() - 14.0, bar.top() + 8.0);
    ui.painter().circle(lamp, 6.0, HOT.gamma_multiply(if over { 1.0 } else { 0.2 }), Stroke::new(1.0, Color32::from_white_alpha(50)));
    ui.painter().text(lamp + vec2(0.0, 14.0), Align2::CENTER_CENTER, tr("Clip"), regular(9.5), DIM);
    let low = Rect::from_min_size(r.min + vec2(2.0, 324.0), vec2(r.width() - 4.0, 26.0));
    key(app, ui, cx, "outlevel", (if cx.on("outlevel") { "+4 dBu" } else { "-10 dBV" }, "Level of the output: +4 dBu or -10 dBV"), low);
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::tests::{value, window};
    use super::*;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn a_band_is_dragged_over_the_curve_in_one_step() {
        let (mut h, track) = window(INFO.id, SIZE, show);
        let from = h.get_by_label("High Mid, on the curve").rect().center();
        h.drag_at(from);
        h.run_steps(2);
        for k in 1..=5 {
            h.hover_at(from + vec2(4.0 * k as f32, -8.0 * k as f32));
            h.run_steps(1);
        }
        h.drop_at(from + vec2(20.0, -40.0));
        h.run_steps(3);
        assert!(value(&h, track, "hmlevel") > 0.6 && value(&h, track, "hmfreq") > 0.52);
        h.state_mut().run("edit.undo", serde_json::json!({})).unwrap();
        assert_eq!((value(&h, track, "hmlevel"), value(&h, track, "hmfreq")), (0.5, 0.5));
    }

    #[test]
    fn its_keys_and_presets_work_and_a_preset_leaves_the_setup() {
        let (mut h, track) = window(INFO.id, SIZE, show);
        h.get_by_label("Phantom power").click();
        h.run_steps(3);
        assert_eq!(value(&h, track, "phantom"), 1.0);
        h.get_by_label("Hear only what it changes").click();
        h.run_steps(3);
        h.get_by_label("Next preset").click();
        h.run_steps(3);
        assert_eq!((value(&h, track, "phantom"), value(&h, track, "delta")), (0.0, 1.0), "back to the first one, set up as it was");
        h.get_by_label("Previous preset").click();
        h.run_steps(3);
        assert_eq!(value(&h, track, "threshold"), 0.3, "round to the last one");
    }

    #[test]
    fn the_scales_are_those_of_its_author() {
        let p = |id: &str| INFO.param(id).unwrap();
        assert_eq!(
            (shown(p("gain"), 1.0).as_str(), shown(p("lowcut"), 0.0).as_str(), shown(p("master"), 0.8).as_str()),
            ("40.6 dB", "11 Hz", "+0.0 dB")
        );
        assert_eq!(
            (shown(p("attack"), 0.0).as_str(), shown(p("release"), 1.0).as_str(), shown(p("ratio"), 1.0).as_str()),
            ("4.3 ms", "1107 ms", "7.0:1")
        );
    }
}
