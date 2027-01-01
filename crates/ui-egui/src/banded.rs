//! Windows in the look of New Tracks: a band with a picture of their own in place of a title bar, and a foot.

use crate::theme::Tokens;
use crate::{SoundApp, dashboard, form};
use egui::{Color32, Sense, vec2};

/// A window with a band that has a picture, in the look of New Tracks.
pub(crate) struct Banded<'a> {
    pub id: &'static str,
    pub title: &'a str,
    pub width: f32,
    /// See [`crate::dashboard::picture_band`].
    pub picture: (&'static str, &'static [u8], f32),
    pub about: &'a str,
    pub dot: Option<Color32>,
}

impl Banded<'_> {
    /// Draws it around `body` and the `foot`.
    pub(crate) fn show(
        self,
        ctx: &egui::Context,
        open: &mut bool,
        app: &mut SoundApp,
        body: impl FnOnce(&mut SoundApp, &mut egui::Ui),
        foot: impl FnOnce(&mut SoundApp, &mut egui::Ui),
    ) {
        let t = Tokens::current();
        let mut closed = false;
        let window = crate::window_style::window(self.title).id(egui::Id::unique(self.id)).title_bar(false).collapsible(false).resizable(false);
        let window = window.drag_area(egui::WindowDrag::Anywhere).frame(crate::dialogs::banded_frame());
        let shown = window.show(ctx, |ui| {
            form::dress(ui);
            ui.set_width(self.width.min(ctx.content_rect().width() - 24.0));
            ui.spacing_mut().item_spacing.y = 0.0;
            let (band, _) = ui.allocate_exact_size(vec2(ui.available_width(), dashboard::PICTURE_BAND), Sense::hover());
            dashboard::hold_still(ui, band);
            egui::Frame::NONE.inner_margin(egui::Margin { left: 16, right: 16, top: 12, bottom: 4 }).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                body(app, ui);
            });
            let round = egui::CornerRadius { nw: 0, ne: 0, sw: dashboard::ROUND, se: dashboard::ROUND };
            let frame = egui::Frame::NONE.fill(t.toolbar_bg).corner_radius(round).inner_margin(egui::Margin::symmetric(16, 10));
            let at = frame
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| foot(app, ui))
                })
                .response
                .rect;
            ui.painter().hline(at.x_range(), at.min.y, egui::Stroke::new(1.0, t.border));
            closed = dashboard::picture_band(ui, band, self.picture, self.title, self.about, self.dot);
        });
        if let Some(window) = &shown {
            let _ = ctx.accesskit_node_builder(window.response.id, |node| node.set_label(self.title));
        }
        crate::panels::escape_window(ctx, &shown, open);
        *open &= !closed;
    }
}
