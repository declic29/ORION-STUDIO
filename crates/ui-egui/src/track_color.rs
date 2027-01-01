//! The track colour picker: a flower of colours with an arc of shades, the palette's swatches and the user's
//! own colours. It opens beside a track's colour, at the end of its header in the Edit window or on its strip in the Mix
//! window, renames the track, and colours the track, or all the selected ones when it is one of them, while the pointer moves.

use crate::SoundApp;
use crate::blossom::Tone;
use crate::localization::text;
use crate::panels::{palette_outline, palette_swatch};
use crate::theme::{Tokens, rgb};
use egui::{Key, Modifiers, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use orion_model::{PALETTE_COLUMNS, PALETTE_ROWS, Session, Track, TrackId, palette_color};
use serde_json::{Value, json};

const SWATCH: f32 = 14.0;
const GAP: f32 = 2.0;
/// The most colours a user keeps.
const MOST: usize = 46;

/// The picker while it is open.
pub(crate) struct Picker {
    tracks: Vec<TrackId>,
    /// The window it is in: Mix can have one of its own.
    viewport: egui::ViewportId,
    /// What it opened beside.
    beside: Rect,
    color: Tone,
    /// When the flower began to open.
    opened: f64,
    /// What is typed as its code, while it is.
    code: Option<String>,
    /// What is typed as the track's name, while it is.
    name: Option<String>,
    /// The first track's colour when the picker opened.
    was: [u8; 3],
    /// Counts the gestures: what one does is one undo step.
    gesture: u64,
    /// Just opened: it goes beside the track.
    new: bool,
}

fn code_of(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

/// `#RRGGBB`, with or without the `#`.
fn parse(code: &str) -> Option<[u8; 3]> {
    let code = code.trim().trim_start_matches('#');
    if code.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(code, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

/// Opens the picker for `tracks`, beside `beside`.
pub(crate) fn open(app: &mut SoundApp, ctx: &egui::Context, tracks: Vec<TrackId>, beside: Rect) {
    let Some(was) = tracks.first().and_then(|t| app.engine.session().track(*t)).map(|t| t.color) else { return };
    let gesture = app.track_color.as_ref().map_or(0, |p| p.gesture) + 1;
    // Open already, it stays where it was put, for the next track.
    let new = app.track_color.as_ref().is_none_or(|p| p.viewport != ctx.viewport_id());
    app.track_color = Some(Picker {
        tracks,
        viewport: ctx.viewport_id(),
        beside,
        color: Tone::new(was),
        opened: f64::NEG_INFINITY,
        code: None,
        name: None,
        was,
        gesture,
        new,
    });
}

/// A click on a track's colour: selects the track as its name does, and, without a key held, opens the picker. A track that is
/// one of several selected keeps them, and they are coloured together.
pub(crate) fn clicked(app: &mut SoundApp, ui: &Ui, id: TrackId, beside: Rect, shown: impl Fn(&Session, &Track) -> bool) {
    let mods = ui.input(|i| i.modifiers);
    let selected = app.engine.session().edit.selected_tracks.contains(&id);
    if !(selected && mods.is_none()) {
        crate::edit_window::click_track(app, id, mods, shown);
    }
    if mods.is_none() {
        let mut tracks = vec![id];
        tracks.extend(app.engine.session().edit.selected_tracks.iter().copied().filter(|t| *t != id));
        open(app, ui.ctx(), tracks, beside);
    }
}

/// Draws the picker in the window it was opened in.
pub(crate) fn show(app: &mut SoundApp, ctx: &egui::Context) {
    let Some(mut p) = app.track_color.take_if(|p| p.viewport == ctx.viewport_id()) else { return };
    p.tracks.retain(|t| app.engine.session().track(*t).is_some());
    let Some(first) = p.tracks.first().and_then(|t| app.engine.session().track(*t)) else { return };
    // Undo, or a command, changed it.
    if first.color != p.color.srgb() {
        p.color.take(first.color);
    }
    let several = p.tracks.len();
    let title = (several > 1).then(|| crate::localized_format!("{n} tracks take this color", n = several));
    if ctx.input(|i| i.pointer.any_pressed()) {
        p.gesture += 1;
    }
    let mut open = true;
    let mut window = crate::window_style::window(egui::RichText::new(text("Track Color")).font(crate::theme::bold(13.0)))
        .id(egui::Id::unique("track-color"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .constrain_to(ctx.content_rect());
    // It opens beside the track; from there the user drags it by its title.
    if p.new {
        p.opened = ctx.input(|i| i.time);
        window = window.current_pos(p.beside.right_top() + vec2(6.0, 0.0));
    }
    let shown = window.show(ctx, |ui| contents(app, ui, &mut p, title.as_deref()));
    crate::panels::escape_window(ctx, &shown, &mut open);
    // The floating windows' Escape is the main window's; the Mix window can have one of its own.
    if ctx.viewport_id() != egui::ViewportId::ROOT && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        open = false;
    }
    if open {
        p.new = false;
        app.track_color = Some(p);
    }
}

fn contents(app: &mut SoundApp, ui: &mut Ui, p: &mut Picker, title: Option<&str>) {
    ui.set_width(PALETTE_COLUMNS as f32 * (SWATCH + GAP) - GAP);
    // The track that was clicked is the one renamed, also when others take the colour with it.
    if let Some((track, name)) = p.tracks.first().and_then(|t| Some((*t, app.engine.session().track(*t)?.name.clone()))) {
        name_field(app, ui, &mut p.name, track, &name);
    }
    if let Some(title) = title {
        ui.add(egui::Label::new(egui::RichText::new(title).small()).truncate());
    }
    ui.horizontal(|ui| {
        if crate::blossom::show(ui, &mut p.color, p.opened) {
            paint(app, p);
        }
        ui.add_space(6.0);
        ui.vertical(|ui| side(app, ui, p));
    });
    ui.add_space(4.0);
    if let Some(c) = ui.scope(|ui| swatches(ui, p.color.srgb())).inner {
        p.color.take(c);
        paint(app, p);
    }
    ui.add_space(4.0);
    own_colors(app, ui, p);
}

/// The track's name, written over to rename it: Enter or a click elsewhere takes it, Escape leaves it.
fn name_field(app: &mut SoundApp, ui: &mut Ui, typed: &mut Option<String>, track: TrackId, name: &str) {
    ui.horizontal(|ui| {
        let label = ui.label(text("Name"));
        let mut shown = typed.clone().unwrap_or_else(|| name.to_owned());
        let field = ui.add(egui::TextEdit::singleline(&mut shown).desired_width(ui.available_width() - 8.0)).labelled_by(label.id);
        if field.changed() {
            *typed = Some(shown);
        }
        if field.lost_focus() {
            let left = ui.input(|i| i.key_pressed(Key::Escape));
            if let Some(new) = typed.take()
                && !left
                && !new.trim().is_empty()
                && new.trim() != name
            {
                let _ = app.run("track.rename", json!({"track": track.0, "name": new.trim()}));
            }
        }
    });
}

/// Colours the tracks as the picker is.
fn paint(app: &mut SoundApp, p: &mut Picker) {
    p.code = None;
    let tracks: Vec<u64> = p.tracks.iter().map(|t| t.0).collect();
    let _ = app.engine.execute_merged("track.color", &json!({"tracks": tracks, "color": p.color.srgb()}), &format!("track_color:{}", p.gesture));
}

/// Beside the flower: the colour it was, its hue and saturation for the colours between the petals, and its code.
fn side(app: &mut SoundApp, ui: &mut Ui, p: &mut Picker) {
    let t = Tokens::current();
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    let half = pos2(r.center().x, r.max.y);
    ui.painter().rect_filled(Rect::from_min_max(r.min, half), 0.0, rgb(p.was));
    ui.painter().rect_filled(Rect::from_min_max(pos2(half.x, r.min.y), r.max), 0.0, rgb(p.color.srgb()));
    ui.painter().rect_stroke(r, 0.0, Stroke::new(1.0, palette_outline(&t)), StrokeKind::Inside);
    ui.label(egui::RichText::new(text("Before / now")).small());
    ui.spacing_mut().slider_width = 92.0;
    let (mut hue, mut saturation) = (f64::from(p.color.hue()).round(), f64::from(p.color.saturation() * 100.0).round());
    let id = ui.label(text("Hue")).id;
    let mut turned = crate::widgets::FineSlider::new(&mut hue, 0.0..=360.0).integer().show(ui).labelled_by(id).changed();
    let id = ui.label(text("Saturation (%)")).id;
    turned |= crate::widgets::FineSlider::new(&mut saturation, 0.0..=100.0).integer().show(ui).labelled_by(id).changed();
    if turned {
        p.color.tint(hue as f32, (saturation / 100.0) as f32);
        paint(app, p);
    }
    ui.horizontal(|ui| {
        let id = ui.label(text("Code")).id;
        let mut code = p.code.clone().unwrap_or_else(|| code_of(p.color.srgb()));
        let field = ui.add(egui::TextEdit::singleline(&mut code).desired_width(76.0).char_limit(7)).labelled_by(id);
        if field.changed() {
            if let Some(c) = parse(&code) {
                p.color.take(c);
                paint(app, p);
            }
            p.code = Some(code);
        } else if !field.has_focus() {
            p.code = None;
        }
    });
    if ui.button(text("Default")).on_hover_text(text("The color a new track in its place would get")).clicked() {
        p.gesture += 1;
        let tracks: Vec<u64> = p.tracks.iter().map(|t| t.0).collect();
        let _ = app.run("track.color", json!({"tracks": tracks, "color": "default"}));
        if let Some(t) = p.tracks.first().and_then(|t| app.engine.session().track(*t)) {
            p.color.take(t.color);
        }
    }
}

/// The palette's swatches; the colour of the one clicked.
fn swatches(ui: &mut Ui, now: [u8; 3]) -> Option<[u8; 3]> {
    let mut picked = None;
    ui.spacing_mut().item_spacing = vec2(GAP, GAP);
    ui.spacing_mut().interact_size.y = SWATCH;
    for row in 0..PALETTE_ROWS {
        ui.horizontal(|ui| {
            for column in 0..PALETTE_COLUMNS {
                let Some(c) = palette_color(row, column) else { continue };
                let id = egui::Id::unique(("track-color-swatch", row, column));
                if palette_swatch(ui, id, (row, column), c, SWATCH, c == now).clicked() {
                    picked = Some(c);
                }
            }
        });
    }
    picked
}

/// The user's own colours: a click takes one, a right click forgets it, and + keeps the colour shown.
fn own_colors(app: &mut SoundApp, ui: &mut Ui, p: &mut Picker) {
    let now = p.color.srgb();
    ui.label(egui::RichText::new(text("My Colors")).small());
    ui.horizontal_wrapped(|ui| {
        let (mut take, mut forget) = (None, None);
        for (i, c) in app.ui.my_colors.iter().enumerate() {
            let (r, resp) = ui.allocate_exact_size(vec2(SWATCH, SWATCH), Sense::click());
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, *c == now, format!("{} {}", text("My Colors"), code_of(*c))));
            ui.painter().rect_filled(r, 3.0, rgb(*c));
            let t = Tokens::current();
            let on = *c == now || resp.has_focus();
            ui.painter().rect_stroke(
                r,
                3.0,
                Stroke::new(if on { 2.0 } else { 1.0 }, if on { t.text } else { palette_outline(&t) }),
                StrokeKind::Inside,
            );
            if resp.clicked() {
                take = Some(*c);
            }
            if resp.secondary_clicked() {
                forget = Some(i);
            }
            resp.on_hover_text(text("Click: use it; right-click: remove it"));
        }
        let full = app.ui.my_colors.len() >= MOST || app.ui.my_colors.contains(&now);
        if ui.add_enabled(!full, egui::Button::new("+").small()).on_hover_text(text("Keep this color")).clicked() {
            app.ui.my_colors.push(now);
        }
        if let Some(i) = forget {
            app.ui.my_colors.remove(i);
        }
        if let Some(c) = take {
            p.color.take(c);
            paint(app, p);
        }
    });
}

/// `ui.track_color`: `{track?: id, open?: false closes it}` → what it shows. Without `track`, the selected tracks.
pub(crate) fn command(app: &mut SoundApp, p: &Value) -> Result<Value, String> {
    let asked = p.get("track").and_then(Value::as_u64).map(TrackId);
    match p.get("open").and_then(Value::as_bool) {
        Some(false) => app.track_color = None,
        opening if opening.is_some() || asked.is_some() => {
            let s = app.engine.session();
            let tracks = asked.map_or_else(|| s.edit.selected_tracks.clone(), |t| vec![t]);
            let ctx = app.docking_context.clone().unwrap_or_default();
            let [x, y, _, _] = app.edit_layout.timeline;
            open(app, &ctx, tracks, Rect::from_min_size(pos2(x, y), egui::Vec2::ZERO));
            if app.track_color.is_none() {
                return Err(text("Select a track first").into());
            }
        }
        _ => {}
    }
    let shown = app.track_color.as_ref();
    Ok(json!({"open": shown.is_some(), "tracks": shown.map(|p| p.tracks.clone()), "color": shown.map(|p| p.color.srgb())}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_color_has_one_code() {
        for c in [[255, 0, 0], [12, 200, 90], [80, 80, 255], [201, 199, 3]] {
            assert_eq!(parse(&code_of(c)), Some(c));
        }
        for wrong in ["", "#12", "12345g", "#1234567", "é1234"] {
            assert_eq!(parse(wrong), None, "{wrong}");
        }
    }
}
