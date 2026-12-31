//! Setup › Click/Countoff: how the metronome sounds and when, and the bars it counts before playback or a take.

use crate::SoundApp;
use crate::form;
use crate::localization::text;
use egui::DragValue;
use serde_json::{Value, json};

/// What each click may last, besides the meter's own beat.
const NOTES: [u64; 7] = [1, 2, 4, 8, 16, 32, 64];

pub(crate) fn show(app: &mut SoundApp, ctx: &egui::Context) {
    let mut open = app.click_window;
    if !open {
        return;
    }
    let window = form::window(text("Click/Countoff"))
        .id(egui::Id::unique("Click/Countoff"))
        .default_pos(ctx.content_rect().center() - egui::vec2(200.0, 200.0));
    let shown = window.open(&mut open).default_width(460.0).resizable(false).show(ctx, |ui| form::body(ui, |ui| contents(app, ui)));
    crate::panels::escape_window(ctx, &shown, &mut open);
    app.click_window = open;
}

fn contents(app: &mut SoundApp, ui: &mut egui::Ui) {
    let Ok(now) = app.engine.execute("setup.click_countoff", &json!({})) else { return };
    let mut set = Value::Null;
    form::section(ui, text("Metronome"), |ui| {
        let mut click = app.engine.session().edit.click;
        if form::switch(ui, &mut click, text("Click")).changed() {
            let _ = app.run("options.click", json!({"value": click}));
        }
        let mut only = now["only_during_record"] == true;
        if ui.add_enabled_ui(click, |ui| form::switch(ui, &mut only, text("Only during record"))).inner.changed() {
            set["only_during_record"] = json!(only);
        }
        every(ui, &now, &mut set);
    });
    form::section(ui, text("Sound"), |ui| {
        let mut number = |ui: &mut egui::Ui, name: &str, key: &str, range: std::ops::RangeInclusive<f64>, unit: &str| {
            form::row(ui, text(name), |ui, label| {
                let mut value = now[key].as_f64().unwrap_or(*range.start());
                if ui.add(DragValue::new(&mut value).range(range).max_decimals(0).suffix(unit)).labelled_by(label).changed() {
                    set[key] = json!(value);
                }
            });
        };
        number(ui, "Volume", "volume_db", -60.0..=12.0, " dB");
        number(ui, "Accented note", "accent_note", 0.0..=127.0, "");
        number(ui, "Accent velocity", "accent_velocity", 1.0..=127.0, "");
        number(ui, "Other notes", "normal_note", 0.0..=127.0, "");
        number(ui, "Velocity", "normal_velocity", 1.0..=127.0, "");
    });
    form::section(ui, text("Countoff"), |ui| {
        let mut counts = now["countoff"] == true;
        if form::switch(ui, &mut counts, text("Count off before playback and recording")).changed() {
            set["countoff"] = json!(counts);
        }
        form::row(ui, text("Bars"), |ui, label| {
            let mut bars = now["countoff_bars"].as_u64().unwrap_or(2);
            if ui.add_enabled(counts, DragValue::new(&mut bars).range(1..=16)).labelled_by(label).changed() {
                set["countoff_bars"] = json!(bars);
            }
        });
    });
    if !set.is_null() {
        let _ = app.run("setup.click_countoff", set);
    }
}

/// How far apart the clicks are.
fn every(ui: &mut egui::Ui, now: &Value, set: &mut Value) {
    let chosen = now["note_value"].as_f64().map(|n| n as u64);
    let name = |n: Option<u64>| n.map_or_else(|| text("Beat of the meter").to_owned(), |n| format!("1/{n}"));
    form::row(ui, text("A click every"), |ui, label| {
        let mut dotted = now["dotted"] == true;
        if ui.add_enabled(chosen.is_some(), egui::Checkbox::new(&mut dotted, text("Dotted"))).changed() {
            set["dotted"] = json!(dotted);
        }
        let combo = form::list("click_note", name(chosen)).width(170.0).show_ui(ui, |ui| {
            for n in std::iter::once(None).chain(NOTES.map(Some)) {
                if ui.selectable_label(n == chosen, name(n)).clicked() {
                    set["note_value"] = json!(n);
                }
            }
        });
        combo.response.labelled_by(label);
    });
}
