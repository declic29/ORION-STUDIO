//! The dialog that makes a group of tracks or changes one, in the look of New Tracks: a band with its picture, the tracks on
//! the left, what the group does on the right, and the foot.

use super::{attribute_flags, focus_is_in_dialog, foot_buttons, group_attribute_presets, group_plays};
use crate::localization::text;
use crate::theme::{Tokens, bold, regular, rgb};
use crate::widgets::{checkbox, checkbox_enabled, named_text_field};
use crate::{SoundApp, dashboard, form};
use egui::{RichText, Sense, Stroke, Ui, vec2};
use orion_model::{GroupId, TrackId};

const SIDE: f32 = 16.0;
/// The two columns, and the room between them.
const TRACKS: f32 = 264.0;
const SETTINGS: f32 = 400.0;
const GAP: f32 = 18.0;
/// The list of tracks beside the settings.
const LIST: f32 = 318.0;

pub(super) struct Form<'a> {
    pub id: Option<GroupId>,
    pub name: &'a mut String,
    pub edit: &'a mut bool,
    pub mix: &'a mut bool,
    pub members: &'a mut Vec<(u64, String, bool)>,
    pub attributes: &'a mut Vec<bool>,
    /// Whether the group gets a track of its own; `None` where that isn't asked.
    pub track: Option<&'a mut bool>,
}

impl Form<'_> {
    /// Whether OK was pressed.
    pub(super) fn show(mut self, app: &mut SoundApp, ui: &mut Ui, title: &str, enter: bool) -> bool {
        form::dress(ui);
        let width = TRACKS + GAP + SETTINGS + 2.0 * SIDE;
        ui.set_width(width.min(ui.ctx().content_rect().width() - 24.0));
        ui.spacing_mut().item_spacing.y = 0.0;
        let (band, _) = ui.allocate_exact_size(vec2(ui.available_width(), dashboard::PICTURE_BAND), Sense::hover());
        dashboard::hold_still(ui, band);
        // A window too low for the form scrolls it: the band and the foot stay in view.
        let most = (ui.ctx().content_rect().height() - dashboard::PICTURE_BAND - 90.0).max(100.0);
        egui::ScrollArea::vertical().id_salt("group_form").max_height(most).min_scrolled_height(most).auto_shrink([false, true]).show(ui, |ui| {
            egui::Frame::NONE.inner_margin(SIDE).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(GAP, 0.0);
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(vec2(TRACKS, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| self.tracks(app, ui));
                    ui.allocate_ui_with_layout(vec2(SETTINGS, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| self.settings(app, ui));
                });
            });
            // egui doesn't scroll to a control Tab moves the focus to: bring one of the form's into view, so Space never
            // toggles a box the user can't see.
            let ctx = ui.ctx().clone();
            let gained = ctx.memory(|m| m.focused().filter(|id| !m.had_focus_last_frame(*id)));
            if let Some(rect) = gained.and_then(|id| ctx.read_response(id)).map(|r| r.rect).filter(|r| ui.min_rect().contains(r.center())) {
                ui.scroll_to_rect(rect, None);
            }
        });
        let done = self.foot(ui, enter);
        let picture = ("group", include_bytes!("../../../../assets/dialogs/group.png").as_slice(), 1193.0 / 935.0);
        if dashboard::picture_band(ui, band, picture, title, text("Tracks that are edited and mixed together"), None) {
            ui.ctx().memory_mut(|m| m.data.insert_temp(egui::Id::unique("dlg_cancel"), true));
        }
        done
    }

    fn picked(&self) -> usize {
        self.members.iter().filter(|m| m.2).count()
    }

    /// The name, and the tracks with their colors.
    fn tracks(&mut self, app: &SoundApp, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
        let t = Tokens::current();
        heading(ui, "Name");
        let field = ui.add(egui::TextEdit::singleline(self.name).desired_width(TRACKS - 10.0).margin(vec2(8.0, 6.0)).font(regular(14.0)));
        // The form starts on its name, so Space can't confirm it by accident as on a focused OK.
        if !focus_is_in_dialog(ui.ctx(), ui.layer_id()) {
            field.request_focus();
        }
        named_text_field(field, text("Name"));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            heading(ui, "Tracks");
            ui.label(RichText::new(format!("{} / {}", self.picked(), self.members.len())).font(regular(12.0)).color(t.text_dim));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().button_padding = vec2(8.0, 2.0);
                ui.spacing_mut().interact_size.y = 20.0;
                for (label, tip, on) in [("None", "Takes every track out of the group", false), ("All", "Puts every track in the group", true)] {
                    let key = ui.button(RichText::new(text(label)).font(regular(12.0))).on_hover_text(text(tip));
                    if key.accessible_name(text(tip)).clicked() {
                        self.members.iter_mut().for_each(|m| m.2 = on);
                    }
                }
            });
        });
        let well = egui::Frame::NONE.fill(t.playlist_bg).stroke(Stroke::new(1.0, t.border)).corner_radius(4).inner_margin(8.0);
        well.show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
            egui::ScrollArea::vertical().id_salt("group_tracks").max_height(LIST).min_scrolled_height(LIST).auto_shrink(false).show(ui, |ui| {
                for (id, name, on) in self.members.iter_mut() {
                    let color = app.engine.session().track(TrackId(*id)).map_or(t.text_dim, |track| rgb(track.color));
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(4.0, 16.0), Sense::hover());
                        ui.painter().rect_filled(r, 1.0, color);
                        checkbox(ui, on, name.as_str());
                    });
                }
            });
        });
    }

    /// What the group does for its tracks.
    fn settings(&mut self, app: &mut SoundApp, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
        heading(ui, "What it does");
        form::card(ui, |ui| {
            form::switch(ui, self.edit, text("Edit group"))
                .on_hover_text(text("What is done to a clip or a selection on one of the tracks is done on all of them"));
            form::switch(ui, self.mix, text("Mix group")).on_hover_text(text("The mixer's controls ticked below move together"));
            let (id, members) = (self.id, &*self.members);
            if let Some(track) = self.track.as_deref_mut() {
                track_switch(app, ui, id, members, track, self.attributes);
            }
        });
        heading(ui, "Linked controls");
        form::card(ui, |ui| {
            ui.add_space(4.0);
            controls(ui, self.attributes, *self.mix);
            ui.add_space(6.0);
            group_attribute_presets(app, ui, self.attributes);
            ui.add_space(4.0);
        });
    }

    fn foot(&self, ui: &mut Ui, enter: bool) -> bool {
        let t = Tokens::current();
        let round = egui::CornerRadius { nw: 0, ne: 0, sw: dashboard::ROUND, se: dashboard::ROUND };
        let foot = egui::Frame::NONE.fill(t.toolbar_bg).corner_radius(round).inner_margin(egui::Margin::symmetric(SIDE as i8, 10));
        // Both commands refuse an empty group, so no OK is offered that can only fail.
        let any = self.picked() > 0;
        let foot = foot.show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.horizontal(|ui| {
                if !any {
                    ui.label(RichText::new(text("Tick at least one track.")).color(t.text_dim));
                }
                foot_buttons(ui, "OK", enter, any)
            })
            .inner
        });
        ui.painter().hline(foot.response.rect.x_range(), foot.response.rect.min.y, Stroke::new(1.0, t.border));
        foot.inner
    }
}

fn heading(ui: &mut Ui, title: &str) {
    ui.label(RichText::new(text(title)).font(bold(12.5)).color(Tokens::current().text));
}

/// The switch for the group's own track, which replaces the links between its members: on and fixed once it has one, as the
/// track is deleted like any other.
fn track_switch(app: &SoundApp, ui: &mut Ui, id: Option<GroupId>, members: &[(u64, String, bool)], track: &mut bool, links: &mut [bool]) {
    let has = id.is_some_and(|g| orion_engine::cmd::group_track(app.engine.session(), g).is_some());
    let plays = group_plays(app, members);
    ui.add_enabled_ui(!has && plays, |ui| {
        let mut shown = has || *track && plays;
        if form::switch(ui, &mut shown, text("Group track: one fader, inserts and sends for the whole group")).changed() {
            *track = shown;
            for (link, usual) in links.iter_mut().zip(attribute_flags(orion_engine::cmd::DEFAULT_GROUP_ATTRIBUTES)) {
                if usual {
                    *link = !shown;
                }
            }
        }
    });
}

/// A box for each control the group can link, in two columns under the heading of its section. Only a mix group links them.
fn controls(ui: &mut Ui, flags: &mut [bool], mix: bool) {
    let offered: Vec<_> = orion_engine::cmd::GROUP_ATTRIBUTES.iter().enumerate().filter(|(_, a)| a.slot.is_none()).collect();
    for section in offered.chunk_by(|(_, a), (_, b)| a.section == b.section) {
        if let Some((_, first)) = section.first() {
            // (alone, "Main" is the name of the main output, which stays as it is)
            let heading = if first.section == "Main" { "Main controls" } else { first.section };
            ui.label(RichText::new(text(heading)).font(regular(12.0)).color(Tokens::current().text_dim));
        }
        for pair in section.chunks(2) {
            ui.horizontal(|ui| {
                let half = (ui.available_width() - 8.0) * 0.5;
                for (k, a) in pair {
                    if let Some(on) = flags.get_mut(*k) {
                        ui.allocate_ui_with_layout(vec2(half, 22.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.set_min_width(half);
                            checkbox_enabled(ui, mix, on, text(a.label));
                        });
                    }
                }
            });
        }
        ui.add_space(4.0);
    }
}
