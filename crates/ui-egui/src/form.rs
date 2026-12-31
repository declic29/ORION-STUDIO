//! What the settings windows are made of: titled cards, rows with a name on the left and its control on the right,
//! switches, segmented tabs and notices. All of it takes the app's own colors, so a changed look and the light theme hold
//! here too.

use crate::theme::{Tokens, bold, regular};
use egui::{Align, Color32, CornerRadius, Frame, Id, Layout, Margin, Response, RichText, Sense, Stroke, Ui, pos2, vec2};

/// The least height of a row.
const ROW: f32 = 34.0;
const ROUND: u8 = 5;
/// How wide a list or a field in a row is.
pub(crate) const FIELD: f32 = 270.0;

/// A settings window titled `title`.
pub(crate) fn window(title: impl Into<RichText>) -> egui::Window<'static> {
    crate::window_style::window(title).collapsible(false).frame(crate::window_style::frame().inner_margin(Margin::same(14)))
}

/// Gives the controls in `ui` their room and round edges. First thing in a window.
pub(crate) fn dress(ui: &mut Ui) {
    let t = Tokens::current();
    let style = ui.style_mut();
    style.spacing.item_spacing = vec2(8.0, 8.0);
    style.spacing.button_padding = vec2(12.0, 5.0);
    style.spacing.interact_size.y = 26.0;
    let v = &mut style.visuals;
    let edge = Stroke::new(1.0, t.border_light);
    for (w, fill) in [(&mut v.widgets.inactive, t.button), (&mut v.widgets.hovered, t.button_hi), (&mut v.widgets.open, t.button_hi)] {
        w.weak_bg_fill = fill;
        w.bg_stroke = edge;
        w.expansion = 0.0;
        w.corner_radius = CornerRadius::same(ROUND);
    }
    v.widgets.active.corner_radius = CornerRadius::same(ROUND);
    v.widgets.noninteractive.corner_radius = CornerRadius::same(ROUND);
    v.extreme_bg_color = t.slot_bg;
}

/// The contents of a window, which scroll when the screen is too low for them.
pub(crate) fn body<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    dress(ui);
    let most = (ui.ctx().content_rect().height() - 130.0).max(160.0);
    egui::ScrollArea::vertical().max_height(most).min_scrolled_height(most).auto_shrink([false, true]).show(ui, add).inner
}

fn card_frame() -> Frame {
    let t = Tokens::current();
    Frame::NONE.fill(t.panel_bg).stroke(Stroke::new(1.0, t.border_light.gamma_multiply(0.7))).corner_radius(8).inner_margin(Margin::symmetric(14, 6))
}

/// A card, with its `title` above it.
pub(crate) fn section<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.add_space(2.0);
    ui.label(RichText::new(title).font(bold(12.5)).color(Tokens::current().text));
    card(ui, add)
}

/// A card without a title.
pub(crate) fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let shown = card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 4.0;
        add(ui)
    });
    ui.add_space(6.0);
    shown.inner
}

/// A hairline above every row of a card but its first.
fn rule(ui: &Ui) {
    let above = ui.min_rect();
    if above.height() < 2.0 {
        return;
    }
    let y = ui.cursor().top() - 2.0;
    ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0, Tokens::current().border_light.gamma_multiply(0.45)));
}

/// `name` on the left, and what `add` puts on the right, from the right edge inwards. It gets the id of the name's label.
pub(crate) fn row<R>(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui, Id) -> R) -> R {
    rule(ui);
    let size = vec2(ui.available_width(), ROW);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_height(ROW);
        let label = ui.label(name);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| add(ui, label.id)).inner
    })
    .inner
}

/// A row that says `value`.
pub(crate) fn value(ui: &mut Ui, name: &str, value: impl Into<String>) {
    let value = RichText::new(value).color(Tokens::current().text_dim);
    row(ui, name, |ui, _| ui.add(egui::Label::new(value).wrap().halign(Align::Max)));
}

/// A row across the card for what is no pair of name and control.
pub(crate) fn wide<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    rule(ui);
    let size = vec2(ui.available_width(), ROW);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_height(ROW);
        add(ui)
    })
    .inner
}

/// Turns `on` with a switch at the end of the row; a click anywhere on the row does.
pub(crate) fn switch(ui: &mut Ui, on: &mut bool, name: &str) -> Response {
    rule(ui);
    let t = Tokens::current();
    let (track, gap) = (vec2(36.0, 20.0), 14.0);
    let color = if ui.is_enabled() { t.text } else { t.text_dim.gamma_multiply(0.6) };
    let words = ui.painter().layout(name.to_owned(), regular(13.0), color, (ui.available_width() - track.x - gap).max(80.0));
    let height = (words.size().y + 10.0).max(ROW);
    let (r, mut resp) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    if let Some(to) = if resp.clicked() { Some(!*on) } else { swept(ui, r, *on) } {
        *on = to;
        resp.mark_changed();
    }
    let (enabled, now) = (ui.is_enabled(), *on);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, now, name));
    let p = ui.painter();
    p.galley(pos2(r.left(), r.center().y - words.size().y / 2.0), words, color);
    let r = egui::Rect::from_center_size(pos2(r.right() - track.x / 2.0, r.center().y), track);
    let slide = ui.ctx().animate_bool_responsive(resp.id, now);
    let dim = |c: Color32| if enabled { c } else { c.gamma_multiply(0.45) };
    let off = if resp.hovered() { t.button_hi } else { t.button };
    p.rect(r, track.y / 2.0, dim(off.lerp_to_gamma(t.accent, slide)), Stroke::new(1.0, dim(t.border_light)), egui::StrokeKind::Inside);
    let x = egui::lerp(r.left() + 10.0..=r.right() - 10.0, slide);
    p.circle_filled(pos2(x, r.center().y), 7.0, dim(Color32::from_gray(236)));
    if resp.has_focus() {
        crate::widgets::focus_ring(p, r.expand(2.0));
    }
    resp
}

/// A drag from one switch over others sets them all as it sets the first: what it makes of the one at `r`, if it changes it.
fn swept(ui: &Ui, r: egui::Rect, on: bool) -> Option<bool> {
    let (down, from, at) = ui.input(|i| (i.pointer.primary_down(), i.pointer.press_origin(), i.pointer.latest_pos()));
    let id = egui::Id::unique("form-switch-sweep");
    let (Some(from), Some(at), true) = (from, at, down && ui.is_enabled()) else { return None };
    let mine = (ui.layer_id(), from);
    let begun = ui.data(|d| d.get_temp::<((egui::LayerId, egui::Pos2), bool)>(id)).filter(|(of, _)| *of == mine).map(|(_, to)| to);
    let to = match begun {
        Some(to) => to,
        None if r.contains(from) && !r.contains(at) && ui.clip_rect().contains(from) => {
            ui.data_mut(|d| d.insert_temp(id, (mine, !on)));
            // Those above it were asked before it knew.
            ui.ctx().request_repaint();
            !on
        }
        None => return None,
    };
    let crossed = r.y_range().intersects(egui::Rangef::new(from.y.min(at.y), from.y.max(at.y))) && r.x_range().contains(at.x);
    (crossed && to != on).then_some(to)
}

/// Small words that explain what is above or below them.
pub(crate) fn note(ui: &mut Ui, words: impl Into<String>) -> Response {
    ui.add(egui::Label::new(RichText::new(words).font(regular(12.0)).color(Tokens::current().text_dim)).wrap())
}

/// Says that a list is empty.
pub(crate) fn empty(ui: &mut Ui, words: &str) {
    wide(ui, |ui| ui.add(egui::Label::new(RichText::new(words).color(Tokens::current().text_dim)).wrap()));
}

/// Something to know, with a colored edge, and what can be done about it.
pub(crate) fn notice<R>(ui: &mut Ui, color: Color32, words: impl Into<String>, add: impl FnOnce(&mut Ui) -> R) -> R {
    let fill = crate::theme::composite(color.gamma_multiply(0.13), Tokens::current().panel_bg);
    let frame = Frame::NONE.fill(fill).stroke(Stroke::new(1.0, color.gamma_multiply(0.45))).corner_radius(8);
    let shown = frame.inner_margin(Margin { left: 16, right: 14, top: 10, bottom: 10 }).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.add(egui::Label::new(RichText::new(words).color(Tokens::current().text)).wrap());
        add(ui)
    });
    let r = shown.response.rect;
    ui.painter().rect_filled(egui::Rect::from_min_max(r.min + vec2(5.0, 8.0), pos2(r.left() + 8.0, r.bottom() - 8.0)), 1.5, color);
    ui.add_space(6.0);
    shown.inner
}

/// A colored dot and what it stands for.
pub(crate) fn state(ui: &mut Ui, color: Color32, words: &str) -> Response {
    let words = ui.label(RichText::new(words).color(Tokens::current().text_dim));
    let (r, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
    ui.painter().circle_filled(r.center(), 4.0, color);
    words
}

/// Tabs side by side in one groove. `lit` marks one in another color.
pub(crate) fn tabs<T: Copy + PartialEq>(ui: &mut Ui, now: &mut T, all: impl IntoIterator<Item = (T, &'static str)>, lit: impl Fn(T) -> bool) {
    let t = Tokens::current();
    Frame::NONE.fill(t.slot_bg).corner_radius(7).inner_margin(Margin::same(3)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (tab, name) in all {
                let on = *now == tab;
                let words = ui.painter().layout_no_wrap(name.to_owned(), if on { bold(12.5) } else { regular(12.5) }, Color32::PLACEHOLDER);
                let (r, resp) = ui.allocate_exact_size(vec2(words.size().x + 24.0, 26.0), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, name));
                let fill = if on { t.accent } else { t.button.gamma_multiply(if resp.hovered() { 0.8 } else { 0.0 }) };
                ui.painter().rect_filled(r, 5.0, fill);
                let ink = if on { t.text_on(t.accent) } else { t.text };
                ui.painter().galley(r.center() - words.size() / 2.0, words, if lit(tab) && !on { t.meter_yellow } else { ink });
                if resp.has_focus() {
                    crate::widgets::focus_ring(ui.painter(), r);
                }
                if resp.clicked() {
                    *now = tab;
                }
            }
        });
    });
    ui.add_space(4.0);
}

/// A list to choose from, `FIELD` wide with a thin arrow.
pub(crate) fn list(salt: impl std::hash::Hash + std::fmt::Debug, shown: impl Into<egui::WidgetText>) -> egui::ComboBox<'static> {
    egui::ComboBox::from_id_salt(salt).width(FIELD).selected_text(shown).truncate().icon(arrow)
}

fn arrow(ui: &Ui, r: egui::Rect, visuals: &egui::style::WidgetVisuals, _open: bool) {
    let c = r.center();
    let points = vec![c + vec2(-3.5, -1.8), c + vec2(0.0, 1.8), c + vec2(3.5, -1.8)];
    ui.painter().add(egui::Shape::line(points, Stroke::new(1.5, visuals.fg_stroke.color)));
}

/// The buttons at the foot of a card or a window, from the right edge inwards.
pub(crate) fn foot<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let size = vec2(ui.available_width(), ROW);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
        ui.set_min_height(ROW);
        add(ui)
    })
    .inner
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn a_switch_and_a_tab_are_clicked_by_name() {
        let mut h = Harness::builder().with_context_setup(crate::framework::install_headless).build_ui_state(
            |ui, (on, tab): &mut (bool, usize)| {
                crate::fonts::install(ui.ctx(), true);
                body(ui, |ui| {
                    tabs(ui, tab, [(0, "One"), (1, "Two")], |_| false);
                    section(ui, "Card", |ui| {
                        switch(ui, on, "Lamp");
                        row(ui, "Name", |ui, _| ui.label("value"));
                    });
                });
            },
            (false, 0),
        );
        h.get_by_label("Lamp").click();
        h.run_steps(3);
        h.get_by_label("Two").click();
        h.run_steps(3);
        assert_eq!(*h.state(), (true, 1));
    }
}
