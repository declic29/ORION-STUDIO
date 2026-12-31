//! The controls of each process, and the pictures of what it does.

use super::{Params, SoundApp, shape};
use crate::form;
use crate::localization::text;
use crate::theme::{Tokens, mono, regular};
use egui::{Align, Align2, Color32, Layout, Pos2, Rect, Sense, Shape, Stroke, Ui, pos2, vec2};
use orion_engine::cmd::audiosuite::Measured;
use std::ops::RangeInclusive;

fn value<'a>(params: &'a mut Params, id: &str, default: f32) -> &'a mut f32 {
    params.entry(id.to_owned()).or_insert(default)
}

/// A slider in a row of its own, with its number.
pub(super) fn slide(ui: &mut Ui, name: &str, v: &mut f32, range: RangeInclusive<f32>, default: f32) {
    slide_as(ui, name, v, range, default, false, "");
}

fn slide_as(ui: &mut Ui, name: &str, v: &mut f32, range: RangeInclusive<f32>, default: f32, logarithmic: bool, unit: &str) {
    let mut wide = f64::from(*v);
    form::row(ui, text(name), |ui, _| {
        let size = vec2(ui.available_width().min(270.0), ui.spacing().interact_size.y);
        ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
            let slider = crate::widgets::FineSlider::new(&mut wide, f64::from(*range.start())..=f64::from(*range.end()));
            let slider = slider.id_salt(name).default_value(f64::from(default)).logarithmic(logarithmic).suffix(unit);
            crate::widgets::named_slider(slider.show(ui), text(name));
        });
    });
    *v = wide as f32;
}

/// Choices side by side; `names` belong to 0, 1, 2 and so on, shifted by `first`.
fn choose(ui: &mut Ui, v: &mut f32, first: u8, names: &[&'static str]) {
    let mut now = (v.round() as i32 - i32::from(first)).clamp(0, names.len() as i32 - 1);
    form::tabs(ui, &mut now, names.iter().enumerate().map(|(i, n)| (i as i32, text(n))), |_| false);
    *v = (now + i32::from(first)) as f32;
}

fn switch(ui: &mut Ui, params: &mut Params, id: &str, default: bool, name: &str) -> bool {
    let v = value(params, id, f32::from(u8::from(default)));
    let mut on = *v >= 0.5;
    form::switch(ui, &mut on, text(name));
    *v = f32::from(u8::from(on));
    on
}

/// `None` while the clips are being measured or there are none, which it says.
fn measured(app: &SoundApp, ui: &mut Ui) -> Option<Vec<Measured>> {
    let v = &app.suite_view;
    if v.coming.is_some() {
        form::card(ui, |ui| {
            form::wide(ui, |ui| {
                ui.spinner();
                ui.label(text("Measuring…"));
            })
        });
        return None;
    }
    if v.clips.is_empty() {
        form::card(ui, |ui| form::empty(ui, text("Select one or more audio clips.")));
        return None;
    }
    Some(v.clips.clone())
}

fn db(v: f32) -> String {
    if v <= -120.0 { "−∞".to_owned() } else { format!("{v:.1}") }
}

/// The clip's outline: what it was behind, what it becomes, by `change`, in front, in red where it is over full scale.
fn picture(ui: &mut Ui, m: &Measured, change: impl Fn(f32) -> f32) {
    let t = Tokens::current();
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 96.0), Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, crate::localized_format!("Waveform of {name}", name = m.name)));
    let p = ui.painter().with_clip_rect(r);
    p.rect_filled(r, 6.0, t.counter_bg);
    let inner = r.shrink2(vec2(6.0, 8.0));
    let y = |v: f32| inner.center().y - v.clamp(-1.15, 1.15) * inner.height() / 2.0;
    for (at, strong) in [(1.0, true), (0.0, false), (-1.0, true)] {
        let color = t.border_light.gamma_multiply(if strong { 0.9 } else { 0.5 });
        p.hline(r.x_range(), y(at), Stroke::new(1.0, color));
    }
    let n = m.outline.len().max(1) as f32;
    let wide = inner.width() / n;
    let bar = |i: usize, [low, high]: [f32; 2], color: Color32| {
        let x = inner.left() + (i as f32 + 0.5) * wide;
        p.vline(x, y(high)..=(y(low).max(y(high) + 1.0)), Stroke::new(wide.max(1.0), color));
    };
    for (i, part) in m.outline.iter().enumerate() {
        bar(i, *part, t.border_light);
        let [a, b] = part.map(&change);
        let new = [a.min(b), a.max(b)];
        let over = new[0] < -1.0 || new[1] > 1.0;
        bar(i, new, if over { t.meter_red } else { t.accent });
    }
    p.text(r.left_top() + vec2(8.0, 5.0), Align2::LEFT_TOP, &m.name, regular(11.0), t.text_dim);
}

/// Before and after, side by side.
fn levels(ui: &mut Ui, rows: &[(&str, f32, f32, &str)]) {
    let t = Tokens::current();
    egui::Grid::new("audiosuite_levels").num_columns(4).min_col_width(90.0).spacing(vec2(12.0, 5.0)).show(ui, |ui| {
        ui.label("");
        for head in ["Before", "After"] {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.weak(text(head)));
        }
        ui.end_row();
        for (name, before, after, unit) in rows {
            ui.label(text(name));
            for (v, color) in [(before, t.text_dim), (after, if *after > 0.0 { t.meter_red } else { t.counter_text })] {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(egui::RichText::new(format!("{} {unit}", db(*v))).font(mono(12.5)).color(color))
                });
            }
            ui.end_row();
        }
    });
}

/// The loudest of several clips' levels, as one.
fn all_of(clips: &[Measured], gains: &[f32], pick: impl Fn(&shape::Level) -> f32) -> (f32, f32) {
    let most = |v: f32, w: f32| v.max(w);
    let before = clips.iter().map(|c| pick(&c.level)).fold(-144.0, most);
    let after = clips.iter().zip(gains).map(|(c, g)| if c.level.peak_db <= -120.0 { -144.0 } else { pick(&c.level) + g }).fold(-144.0, most);
    (before, after)
}

/// The clips as they are and with `gains`.
fn before_and_after(ui: &mut Ui, clips: &[Measured], gains: &[f32], turned: bool) {
    form::section(ui, text("Result"), |ui| {
        ui.add_space(4.0);
        if let (Some(first), Some(gain)) = (clips.first(), gains.first()) {
            let by = orion_dsp::db_to_gain(*gain) * if turned { -1.0 } else { 1.0 };
            picture(ui, first, |v| v * by);
        }
        ui.add_space(4.0);
        let of = |pick: fn(&shape::Level) -> f32| all_of(clips, gains, pick);
        let (peak, top, rms, lufs) = (of(|l| l.peak_db), of(|l| l.true_peak_db), of(|l| l.rms_db), of(|l| l.loudness));
        levels(
            ui,
            &[
                ("Peak", peak.0, peak.1, "dBFS"),
                ("True Peak", top.0, top.1, "dBTP"),
                ("RMS", rms.0, rms.1, "dBFS"),
                ("Loudness", lufs.0, lufs.1, "LUFS"),
            ],
        );
        if clips.len() > 1 {
            form::note(ui, crate::localized_format!("The loudest of {n} clips", n = clips.len()));
        }
        ui.add_space(4.0);
        if peak.1 > 0.0 {
            form::notice(ui, Tokens::current().meter_red, text("This goes over full scale: the sound will be clipped."), |_| ());
        }
    });
}

/// Buttons that put a value in `v`.
fn quick(ui: &mut Ui, v: &mut f32, choices: &[(&str, f32)], add: bool) {
    form::wide(ui, |ui| {
        ui.spacing_mut().button_padding.x = 9.0;
        for (name, to) in choices {
            if ui.button(text(name)).clicked() {
                *v = if add { *v + to } else { *to };
            }
        }
    });
}

pub(super) fn gain(app: &SoundApp, ui: &mut Ui, params: &mut Params) {
    form::section(ui, text("Gain"), |ui| {
        let v = value(params, "db", 0.0);
        slide_as(ui, "Gain", v, -48.0..=36.0, 0.0, false, " dB");
        quick(ui, v, &[("−6", -6.0), ("−3", -3.0), ("−1", -1.0), ("+1", 1.0), ("+3", 3.0), ("+6", 6.0)], true);
        *v = v.clamp(-48.0, 36.0);
        switch(ui, params, "hold", true, "Never over full scale");
        switch(ui, params, "invert", false, "Invert the polarity");
    });
    let Some(clips) = measured(app, ui) else { return };
    let (db, hold, turned) = (params["db"], params["hold"] >= 0.5, params["invert"] >= 0.5);
    let gains: Vec<f32> = clips.iter().map(|c| shape::plain_gain(db, c.level.peak_db, hold)).collect();
    if let Some(g) = gains.iter().copied().reduce(f32::min).filter(|g| *g < db - 0.05) {
        form::note(ui, crate::localized_format!("Held at {db} dB, where the peak reaches full scale.", db = format!("{g:+.1}")));
    }
    before_and_after(ui, &clips, &gains, turned);
}

/// The targets that are asked for most, by what is aimed at.
const TARGETS: [&[(&str, f32)]; 4] = [
    &[("0", 0.0), ("−0.1", -0.1), ("−1", -1.0), ("−3", -3.0), ("−6", -6.0)],
    &[("−0.1", -0.1), ("−1", -1.0), ("−2", -2.0), ("−3", -3.0)],
    &[("−12", -12.0), ("−18", -18.0), ("−20", -20.0), ("−24", -24.0)],
    &[("Streaming −14", -14.0), ("Podcast −16", -16.0), ("Broadcast −23", -23.0), ("US TV −24", -24.0)],
];

pub(super) fn normalize(app: &SoundApp, ui: &mut Ui, params: &mut Params) {
    form::section(ui, text("Aim"), |ui| {
        let before = *value(params, "mode", 0.0);
        choose(ui, value(params, "mode", 0.0), 0, &["Peak", "True Peak", "RMS", "Loudness"]);
        let mode = params["mode"].round().clamp(0.0, 3.0) as usize;
        let usual = [-0.1, -1.0, -18.0, -14.0][mode];
        if before != params["mode"] {
            params.insert("target_db".into(), usual);
        }
        let name = ["Peak dB", "True peak (dBTP)", "RMS level (dBFS)", "Loudness (LUFS)"][mode];
        let v = value(params, "target_db", usual);
        slide(ui, name, v, if mode < 2 { -24.0..=0.0 } else { -40.0..=-3.0 }, usual);
        quick(ui, v, TARGETS[mode], false);
        if mode >= 2 {
            slide(ui, "No true peak over (dBTP)", value(params, "ceiling_db", -1.0), -12.0..=0.0, -1.0);
        } else {
            params.remove("ceiling_db");
        }
        switch(ui, params, "together", false, "One gain for all clips, to keep their balance");
    });
    let Some(clips) = measured(app, ui) else { return };
    let levels: Vec<shape::Level> = clips.iter().map(|c| c.level.clone()).collect();
    let given: Vec<(String, f32)> = params.iter().map(|(k, v)| (k.clone(), *v)).collect();
    let gains = shape::gains(&levels, &given);
    let aim = shape::Aim::from_param(params["mode"]);
    let short = levels.iter().zip(&gains).any(|(l, g)| l.peak_db > -120.0 && aim.of(l) + g < params["target_db"] - 0.1);
    if short && params["mode"] >= 2.0 && params["together"] < 0.5 {
        form::note(ui, text("The highest true peak keeps a clip below the level aimed at. A limiter would bring it there."));
    }
    before_and_after(ui, &clips, &gains, false);
}

pub(super) fn dc(app: &SoundApp, ui: &mut Ui, params: &mut Params) {
    form::section(ui, text("Method"), |ui| {
        choose(ui, value(params, "method", 0.0), 0, &["Automatic", "Subtract", "Filter"]);
        let said = [
            "Picks the one that suits each clip.",
            "Takes the offset away and nothing else. For an offset that stays the same.",
            "A high-pass filter, which also follows an offset that wanders.",
        ];
        let method = params["method"].round().clamp(0.0, 2.0) as usize;
        form::note(ui, text(said[method]));
        if method != 1 {
            slide_as(ui, "Cutoff", value(params, "cutoff", 5.0), 1.0..=40.0, 5.0, true, " Hz");
        }
        if method == 2 {
            form::row(ui, text("Slope"), |ui, name| {
                let v = value(params, "slope", 1.0);
                let list = form::list("dc-slope", format!("{} dB/oct", 6.0 * v.round())).width(120.0).show_ui(ui, |ui| {
                    for n in [1.0, 2.0, 3.0, 4.0] {
                        ui.selectable_value(v, n, format!("{} dB/oct", 6.0 * n));
                    }
                });
                list.response.labelled_by(name);
            });
        }
    });
    let Some(clips) = measured(app, ui) else { return };
    form::section(ui, text("Offset found"), |ui| {
        ui.add_space(4.0);
        if let Some(first) = clips.first() {
            let dc = first.level.dc.iter().sum::<f32>() / first.level.dc.len().max(1) as f32;
            picture(ui, first, |v| v - dc);
        }
        for c in &clips {
            offsets(ui, c, params["method"]);
        }
    });
}

/// One clip's offset, channel by channel, and what is done about it.
fn offsets(ui: &mut Ui, c: &Measured, method: f32) {
    let t = Tokens::current();
    let worst = c.level.dc.iter().fold(0.0f32, |m, d| m.max(d.abs()));
    let used = shape::Dc::from_param(method).for_level(&c.level);
    form::row(ui, &c.name, |ui, _| {
        if worst < 0.001 && used != shape::Dc::Filter {
            form::state(ui, t.meter_green, text("No offset"));
            return;
        }
        form::state(ui, t.meter_yellow, text(if used == shape::Dc::Filter { "Filter" } else { "Subtract" }));
        let several = c.level.dc.len() > 1;
        for (i, dc) in c.level.dc.iter().enumerate().rev() {
            let channel = match i {
                _ if !several => String::new(),
                0 => "L ".to_owned(),
                1 => "R ".to_owned(),
                n => format!("{} ", n + 1),
            };
            ui.label(egui::RichText::new(format!("{channel}{:+.2} %", dc * 100.0)).font(mono(12.5)).color(t.counter_text));
        }
    });
}

fn clock(seconds: f64) -> String {
    let minutes = (seconds / 60.0).floor();
    format!("{minutes:.0}:{:06.3}", seconds - minutes * 60.0)
}

pub(super) fn stretch(app: &SoundApp, ui: &mut Ui, params: &mut Params) {
    form::section(ui, text("Kind of sound"), |ui| {
        choose(ui, value(params, "method", 3.0), 1, &["Rhythmic", "Monophonic", "Polyphonic"]);
        let said = [
            "Drums and percussion: every attack stays sharp.",
            "One voice or one instrument at a time: speech, singing, bass.",
            "Chords, several instruments and whole songs.",
        ];
        form::note(ui, text(said[(params["method"].round() as usize).clamp(1, 3) - 1]));
    });
    let seconds = app.suite_view.clips.first().map(|c| c.seconds).filter(|s| *s > 0.0);
    let s = app.engine.session();
    let selection = s.sample_rate.seconds(s.edit.selection.len());
    let tempo = s.tempo.tempo_at_tick(s.tempo.samples_to_ticks(s.edit.selection.start, s.sample_rate)) as f32;
    form::section(ui, text("Length"), |ui| {
        let from = *value(params, "bpm_from", tempo);
        let ratio = value(params, "ratio", 1.0);
        slide_as(ui, "Length ratio", ratio, 0.25..=4.0, 1.0, true, "");
        quick(ui, ratio, &[("Half", 0.5), ("×0.75", 0.75), ("Unchanged", 1.0), ("×1.5", 1.5), ("Double", 2.0)], false);
        if let Some(seconds) = seconds {
            form::row(ui, text("New length"), |ui, name| {
                if selection > 0.0 && ui.button(text("Selection")).on_hover_text(text("As long as the selection")).clicked() {
                    *ratio = (selection / seconds) as f32;
                }
                let mut to = seconds * f64::from(*ratio);
                let field = egui::DragValue::new(&mut to).range(seconds * 0.25..=seconds * 4.0).speed(seconds * 0.002).max_decimals(3).suffix(" s");
                if ui.add(field).labelled_by(name).changed() {
                    *ratio = (to / seconds) as f32;
                }
                ui.weak(crate::localized_format!("was {length}", length = clock(seconds)));
            });
        }
        let mut to = from / ratio.max(0.01);
        let mut was = from;
        form::row(ui, text("Tempo"), |ui, _| {
            let new = ui.add(egui::DragValue::new(&mut to).range(from * 0.25..=from * 4.0).speed(0.2).max_decimals(2).suffix(" BPM"));
            let new = crate::widgets::named_text_field(new, text("New tempo"));
            ui.weak("→");
            let old = ui.add(egui::DragValue::new(&mut was).range(20.0..=400.0).speed(0.2).max_decimals(2).suffix(" BPM"));
            let old = crate::widgets::named_text_field(old, text("Tempo of the clip"));
            if new.changed() || old.changed() {
                *ratio = was / to.max(1.0);
            }
        });
        *ratio = ratio.clamp(0.25, 4.0);
        params.insert("bpm_from".into(), was);
    });
    form::section(ui, text("Pitch"), |ui| {
        slide(ui, "Semitones", value(params, "semitones", 0.0), -12.0..=12.0, 0.0);
        form::note(ui, text("The pitch stays as it is at 0, whatever the length."));
    });
    if app.suite_view.coming.is_none() && app.suite_view.clips.is_empty() {
        form::card(ui, |ui| form::empty(ui, text("Select one or more audio clips.")));
    }
}

/// The signals, by the number the engine knows them by.
const SIGNALS: [(u8, &str); 9] = [
    (0, "Sine"),
    (1, "Square"),
    (3, "Triangle"),
    (2, "Saw"),
    (6, "Sine Sweep"),
    (7, "Pulses"),
    (4, "White Noise"),
    (5, "Pink Noise"),
    (8, "Brown Noise"),
];

/// Test signals as they are used most.
const PRESETS: [(&str, &[(&str, f32)]); 5] = [
    ("Line-up 1 kHz", &[("waveform", 0.0), ("freq", 1000.0), ("level", -18.0), ("rms", 0.0)]),
    ("Tuning A 440", &[("waveform", 0.0), ("freq", 440.0), ("level", -20.0), ("rms", 0.0)]),
    ("Room, pink noise", &[("waveform", 5.0), ("level", -20.0), ("rms", 1.0)]),
    ("Room, sweep", &[("waveform", 6.0), ("freq", 20.0), ("end_freq", 20_000.0), ("level", -12.0), ("rms", 0.0)]),
    ("Latency, pulses", &[("waveform", 7.0), ("rate", 1.0), ("level", -6.0), ("rms", 0.0)]),
];

/// The outline of signal `n` in `r`.
fn wave(n: u8, r: Rect) -> Vec<Pos2> {
    const STEPS: usize = 48;
    let mut seed = u32::from(n) * 7919 + 1;
    let mut noise = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) as f32 / 32_768.0 - 1.0
    };
    let mut slow = 0.0f32;
    (0..=STEPS)
        .map(|i| {
            let x = i as f32 / STEPS as f32;
            let phase = (x * 2.0).fract();
            let y = match n {
                1 => {
                    if phase < 0.5 {
                        0.9
                    } else {
                        -0.9
                    }
                }
                2 => 0.9 - phase * 1.8,
                3 => 0.9 - (phase * 2.0 - 1.0).abs() * 1.8,
                4 => noise() * 0.95,
                5 => {
                    slow = slow * 0.7 + noise() * 0.5;
                    slow
                }
                6 => (std::f32::consts::TAU * (x + 5.0 * x * x)).sin() * 0.9,
                7 => {
                    if i % 16 == 8 {
                        0.95
                    } else {
                        -0.6
                    }
                }
                8 => {
                    slow = slow * 0.93 + noise() * 0.3;
                    slow
                }
                _ => (std::f32::consts::TAU * 2.0 * x).sin() * 0.9,
            };
            pos2(egui::lerp(r.x_range(), x), r.center().y - y.clamp(-1.0, 1.0) * r.height() / 2.0)
        })
        .collect()
}

/// The signals as drawn keys, three in a row.
fn signals(ui: &mut Ui, now: &mut f32) {
    let t = Tokens::current();
    let gap = 6.0;
    let wide = (ui.available_width() - 2.0 * gap) / 3.0;
    ui.spacing_mut().item_spacing = vec2(gap, gap);
    for row in SIGNALS.chunks(3) {
        ui.horizontal(|ui| {
            for (n, name) in row {
                let on = now.round() as u8 == *n;
                let (r, resp) = ui.allocate_exact_size(vec2(wide, 50.0), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, text(name)));
                let fill = if on {
                    t.accent
                } else if resp.hovered() {
                    t.button_hi
                } else {
                    t.button
                };
                let ink = if on { t.text_on(t.accent) } else { t.text };
                let p = ui.painter();
                p.rect(r, 6.0, fill, Stroke::new(1.0, t.border_light), egui::StrokeKind::Inside);
                let drawn = Rect::from_min_max(r.min + vec2(16.0, 7.0), pos2(r.right() - 16.0, r.bottom() - 21.0));
                p.add(Shape::line(wave(*n, drawn), Stroke::new(1.5, if on { ink } else { t.counter_text })));
                p.text(pos2(r.center().x, r.bottom() - 11.0), Align2::CENTER_CENTER, text(name), regular(11.5), ink);
                if resp.has_focus() {
                    crate::widgets::focus_ring(p, r);
                }
                if resp.clicked() {
                    *now = f32::from(*n);
                }
            }
        });
    }
}

/// `hz` as the nearest note.
fn note(hz: f32) -> String {
    let n = 69.0 + 12.0 * (hz / 440.0).log2();
    let cents = ((n - n.round()) * 100.0).round();
    let name = orion_midi::note_name(n.round().clamp(0.0, 127.0) as u8);
    if cents == 0.0 { name } else { format!("{name} {cents:+.0} ct") }
}

pub(super) fn signal(app: &SoundApp, ui: &mut Ui, params: &mut Params) {
    form::section(ui, text("Signal"), |ui| {
        ui.add_space(4.0);
        signals(ui, value(params, "waveform", 0.0));
        ui.add_space(2.0);
        form::row(ui, text("Presets"), |ui, name| {
            let list = form::list("signal-presets", text("Choose…")).width(190.0).show_ui(ui, |ui| {
                for (name, values) in PRESETS {
                    if ui.selectable_label(false, text(name)).clicked() {
                        params.extend(values.iter().map(|(k, v)| ((*k).to_owned(), *v)));
                    }
                }
            });
            list.response.labelled_by(name);
        });
    });
    form::section(ui, text("Settings"), |ui| {
        let wave = params["waveform"].round() as u8;
        match wave {
            0..=3 => {
                let v = value(params, "freq", 1000.0);
                slide_as(ui, "Frequency", v, 20.0..=20_000.0, 1000.0, true, " Hz");
                form::value(ui, text("Note"), note(*v));
            }
            6 => {
                slide_as(ui, "From", value(params, "freq", 20.0), 20.0..=20_000.0, 20.0, true, " Hz");
                slide_as(ui, "To", value(params, "end_freq", 20_000.0), 20.0..=20_000.0, 20_000.0, true, " Hz");
            }
            7 => slide_as(ui, "Pulses per second", value(params, "rate", 1.0), 0.1..=100.0, 1.0, true, ""),
            _ => {}
        }
        slide_as(ui, "Level", value(params, "level", -20.0), -80.0..=0.0, -20.0, false, " dB");
        switch(ui, params, "rms", false, "The level is the RMS level, not the peak");
        slide_as(ui, "Fades", value(params, "fade_ms", 10.0), 0.0..=500.0, 10.0, false, " ms");
        form::row(ui, text("Channels"), |ui, name| {
            let v = value(params, "channel", 0.0);
            let names = [text("All"), text("Left only"), text("Right only")];
            let list = form::list("signal-channel", names[(v.round() as usize).min(2)]).width(150.0).show_ui(ui, |ui| {
                for (i, name) in names.into_iter().enumerate() {
                    ui.selectable_value(v, i as f32, name);
                }
            });
            list.response.labelled_by(name);
        });
        switch(ui, params, "opposite", false, "The right channel in opposite polarity");
        let s = app.engine.session();
        let selected = s.sample_rate.seconds(s.edit.selection.len());
        if selected > 0.0 {
            params.remove("seconds");
            form::value(ui, text("Length"), crate::localized_format!("{length}, the selection", length = clock(selected)));
        } else {
            let v = value(params, "seconds", 10.0);
            form::row(ui, text("Length"), |ui, name| {
                ui.add(egui::DragValue::new(v).range(0.1..=3600.0).speed(0.1).max_decimals(2).suffix(" s")).labelled_by(name);
                ui.weak(text("from the cursor"));
            });
        }
    });
}
