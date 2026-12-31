//! External recorders over MIDI Machine Control: their profiles (Setup › Machine Track Arming Profiles) and the window
//! that arms their tracks (Window › Machine Track Arming). With "Follow the transport" on, a machine plays, stops and
//! records with the session.

use crate::SoundApp;
use crate::form;
use crate::localization::{error_text, text};
use egui::{Button, Color32, RichText, vec2};
use orion_playback::mmc::{self, ALL_DEVICES, MOST_TRACKS, Order};
use orion_playback::sync::{CodeRate, MidiOut};
use orion_time::{FrameRate, Timecode};
use serde_json::{Value, json};
use std::collections::BTreeSet;

const ARMED: Color32 = Color32::from_rgb(200, 44, 44);
/// A port that couldn't be opened is tried again after this long.
const RETRY_SECONDS: f64 = 3.0;

/// One machine: where it is, and its tracks.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    /// The MIDI output it is on.
    pub port: String,
    /// Its device number, or 127 for any.
    pub device: u8,
    /// The names of its tracks; as many as it has.
    pub tracks: Vec<String>,
    /// It plays, stops and records with the session.
    pub follow: bool,
}

impl Default for Profile {
    fn default() -> Self {
        Profile { name: "Machine 1".into(), port: String::new(), device: ALL_DEVICES, tracks: vec![String::new(); 24], follow: false }
    }
}

/// What the machine in use was told.
#[derive(Default)]
pub(crate) struct Machine {
    pub(crate) arming: bool,
    pub(crate) profiles: bool,
    out: Option<MidiOut>,
    failed: Option<(String, String, f64)>,
    armed: BTreeSet<usize>,
    /// Playing, and recording.
    told: (bool, bool),
    ports: Vec<String>,
    /// The messages sent last, for the tests.
    #[cfg(test)]
    sent: Vec<Vec<u8>>,
}

impl SoundApp {
    fn machine_profile(&self) -> Option<&Profile> {
        self.ui.machines.get(self.ui.machine)
    }

    /// Why the machine isn't reached.
    fn machine_trouble(&self) -> Option<String> {
        let profile = self.machine_profile()?;
        if profile.port.is_empty() {
            return Some(text("Choose its MIDI output in the profiles.").into());
        }
        let (port, why, _) = self.machine.failed.as_ref()?;
        Some(crate::localized_format!("{port}: {why}", port = port, why = error_text(why)))
    }

    fn tell_machine(&mut self, messages: &[Vec<u8>]) {
        let Some(port) = self.machine_profile().map(|p| p.port.clone()).filter(|p| !p.is_empty()) else { return };
        #[cfg(test)]
        self.machine.sent.extend_from_slice(messages);
        if self.machine.out.as_ref().is_none_or(|o| o.port() != port) {
            if self.machine.failed.as_ref().is_some_and(|(p, _, at)| *p == port && self.uptime - at < RETRY_SECONDS) {
                return;
            }
            (self.machine.out, self.machine.failed) = match MidiOut::open(&port) {
                Ok(out) => (Some(out), None),
                Err(why) => (None, Some((port.clone(), why, self.uptime))),
            };
        }
        let Some(out) = &mut self.machine.out else { return };
        if let Some(why) = messages.iter().find_map(|m| out.send(m).err()) {
            // Unplugged: it is opened again for the next message.
            (self.machine.out, self.machine.failed) = (None, Some((port, why, self.uptime)));
        }
    }

    fn send_arming(&mut self) {
        let Some(p) = self.machine_profile() else { return };
        let messages = mmc::arm(p.device, p.tracks.len(), |t| self.machine.armed.contains(&t));
        self.tell_machine(&messages);
    }

    /// Sends the machine to `at` in the session.
    pub(crate) fn locate_machine(&mut self, at: orion_time::Samples) {
        let Some(device) = self.machine_profile().map(|p| p.device) else { return };
        let message = self.locate_order(device, at);
        self.tell_machine(&[message]);
    }

    fn locate_order(&self, device: u8, at: orion_time::Samples) -> Vec<u8> {
        let s = self.engine.session();
        let rate = match s.frame_rate {
            FrameRate::Fps23_976 | FrameRate::Fps24 => CodeRate::Fps24,
            FrameRate::Fps25 => CodeRate::Fps25,
            FrameRate::Fps29_97Drop => CodeRate::Fps30Drop,
            _ => CodeRate::Fps30,
        };
        mmc::locate(device, Timecode::from_samples(at.saturating_add(s.timecode_start), s.frame_rate, s.sample_rate), rate)
    }

    /// Runs the machine with the session, once a frame.
    pub(crate) fn follow_machine(&mut self) {
        let now = (self.is_playing(), self.engine.transport.recording);
        let before = std::mem::replace(&mut self.machine.told, now);
        if now == before {
            return;
        }
        let Some((device, follow)) = self.machine_profile().map(|p| (p.device, p.follow)) else { return };
        if !follow {
            return;
        }
        let mut messages = Vec::new();
        if now.0 && !before.0 {
            messages.push(self.locate_order(device, self.engine.transport.position));
            messages.push(mmc::order(device, Order::Play));
        }
        if now.1 != before.1 && !self.machine.armed.is_empty() {
            messages.push(mmc::order(device, if now.1 { Order::RecordStrobe } else { Order::RecordExit }));
        }
        if before.0 && !now.0 {
            messages.push(mmc::order(device, Order::Stop));
        }
        self.tell_machine(&messages);
    }
}

/// `ui.machine_arm`: `{track: from 1, value?: bool}` or `{all: bool}` arms tracks of the machine in use → the armed ones.
pub(crate) fn command(app: &mut SoundApp, p: &Value) -> Result<Value, String> {
    let count = app.machine_profile().ok_or("no machine profile is chosen")?.tracks.len();
    if let Some(all) = p.get("all").and_then(Value::as_bool) {
        app.machine.armed = if all { (0..count).collect() } else { BTreeSet::new() };
    } else if let Some(track) = p.get("track") {
        let track =
            track.as_u64().and_then(|t| usize::try_from(t).ok()).filter(|t| (1..=count).contains(t)).ok_or("the machine has no such track")? - 1;
        if p.get("value").and_then(Value::as_bool).unwrap_or(!app.machine.armed.contains(&track)) {
            app.machine.armed.insert(track);
        } else {
            app.machine.armed.remove(&track);
        }
    }
    app.send_arming();
    Ok(json!({"armed": app.machine.armed.iter().map(|t| t + 1).collect::<Vec<_>>()}))
}

/// A first machine is there to begin with.
pub(crate) fn prepare(app: &mut SoundApp) {
    if app.ui.machines.is_empty() {
        app.ui.machines.push(Profile { name: crate::localized_format!("Machine {n}", n = 1), ..Profile::default() });
        app.ui.machine = 0;
    }
    app.machine.ports = orion_playback::sync::output_ports().unwrap_or_default();
}

/// Opens one of the windows.
pub(crate) fn open(app: &mut SoundApp, profiles: bool, value: Option<bool>) -> Value {
    prepare(app);
    let shown = if profiles { &mut app.machine.profiles } else { &mut app.machine.arming };
    *shown = value.unwrap_or(!*shown);
    json!({"value": *shown})
}

pub(crate) fn show(app: &mut SoundApp, ctx: &egui::Context) {
    app.follow_machine();
    arming(app, ctx);
    profiles(app, ctx);
}

/// The choice of the machine in use.
fn choose(app: &mut SoundApp, ui: &mut egui::Ui) {
    let label = ui.label(text("Machine"));
    let now = app.machine_profile().map(|p| p.name.clone()).unwrap_or_default();
    let names: Vec<String> = app.ui.machines.iter().map(|m| m.name.clone()).collect();
    let mut chosen = app.ui.machine;
    let combo = form::list("machine_in_use", now).width(180.0).show_ui(ui, |ui| {
        for (i, name) in names.into_iter().enumerate() {
            ui.selectable_value(&mut chosen, i, name);
        }
    });
    combo.response.labelled_by(label.id);
    if chosen != app.ui.machine {
        // Nothing on the one before is left armed unseen.
        app.machine.armed.clear();
        app.send_arming();
        app.ui.machine = chosen;
    }
}

fn arming(app: &mut SoundApp, ctx: &egui::Context) {
    let mut open_now = app.machine.arming;
    if !open_now {
        return;
    }
    let window = crate::window_style::window(text("Machine Track Arming"))
        .id(egui::Id::unique("Machine Track Arming"))
        .default_pos(ctx.content_rect().center() - egui::vec2(220.0, -20.0));
    let shown = window.open(&mut open_now).default_width(420.0).show(ctx, |ui| {
        ui.horizontal(|ui| {
            choose(app, ui);
            if ui.button(text("Profiles…")).clicked() {
                open(app, true, Some(true));
            }
        });
        ui.separator();
        let tracks = app.machine_profile().map(|p| p.tracks.clone()).unwrap_or_default();
        let mut run = None;
        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            egui::Grid::new("machine_tracks").num_columns(8).spacing(vec2(4.0, 4.0)).show(ui, |ui| {
                for (i, name) in tracks.iter().enumerate() {
                    let on = app.machine.armed.contains(&i);
                    let label = if name.is_empty() { (i + 1).to_string() } else { format!("{} {name}", i + 1) };
                    let mut button = Button::new(RichText::new(&label).small()).min_size(vec2(46.0, 24.0)).selected(on);
                    if on {
                        button = button.fill(ARMED);
                    }
                    let said = crate::localized_format!("Arm track {name} of the machine", name = label);
                    if ui.add(button).accessible_name(said).clicked() {
                        run = Some(json!({"track": i + 1}));
                    }
                    if i % 8 == 7 {
                        ui.end_row();
                    }
                }
            });
        });
        ui.horizontal(|ui| {
            if ui.button(text("Arm All")).clicked() {
                run = Some(json!({"all": true}));
            }
            if ui.button(text("Disarm All")).clicked() {
                run = Some(json!({"all": false}));
            }
        });
        if let Some(p) = run {
            let _ = app.run("ui.machine_arm", p);
        }
        if let Some(why) = app.machine_trouble() {
            ui.label(RichText::new(why).small());
        }
    });
    crate::panels::escape_window(ctx, &shown, &mut open_now);
    app.machine.arming = open_now;
}

fn profiles(app: &mut SoundApp, ctx: &egui::Context) {
    let mut open_now = app.machine.profiles;
    if !open_now {
        return;
    }
    let window = form::window(text("Machine Track Arming Profiles"))
        .id(egui::Id::unique("Machine Track Arming Profiles"))
        .default_pos(ctx.content_rect().center() - egui::vec2(220.0, 280.0));
    let shown = window.open(&mut open_now).default_width(520.0).show(ctx, |ui| form::body(ui, |ui| profile(app, ui)));
    crate::panels::escape_window(ctx, &shown, &mut open_now);
    app.machine.profiles = open_now;
}

/// The machine in use, to choose and to set.
pub(crate) fn profile(app: &mut SoundApp, ui: &mut egui::Ui) {
    form::card(ui, |ui| {
        form::wide(ui, |ui| {
            choose(app, ui);
            if ui.button(text("New")).clicked() {
                let name = crate::localized_format!("Machine {n}", n = app.ui.machines.len() + 1);
                app.machine.armed.clear();
                app.send_arming();
                app.ui.machines.push(Profile { name, ..Profile::default() });
                app.ui.machine = app.ui.machines.len() - 1;
            }
            if ui.add_enabled(app.ui.machines.len() > 1, Button::new(text("Delete"))).clicked() {
                app.machine.armed.clear();
                app.send_arming();
                app.ui.machines.remove(app.ui.machine);
                app.ui.machine = 0;
            }
        });
    });
    let ports = app.machine.ports.clone();
    let Some(p) = app.ui.machines.get_mut(app.ui.machine) else { return };
    let look = form::section(ui, text("Settings"), |ui| fields(p, &ports, ui));
    form::section(ui, text("Track names"), |ui| track_names(p, ui));
    app.machine.armed.retain(|t| *t < p.tracks.len());
    if look {
        app.machine.ports = orion_playback::sync::output_ports().unwrap_or_default();
    }
}

/// The machine's settings; whether the outputs are to be looked for again.
fn fields(p: &mut Profile, ports: &[String], ui: &mut egui::Ui) -> bool {
    form::row(ui, text("Name"), |ui, name| {
        let field = egui::TextEdit::singleline(&mut p.name).char_limit(60).desired_width(form::FIELD).margin(egui::Margin::symmetric(8, 5));
        ui.add(field).labelled_by(name);
    });
    form::row(ui, text("MIDI output"), |ui, name| {
        let now = if p.port.is_empty() { text("None").to_owned() } else { p.port.clone() };
        let combo = form::list("machine_port", now).show_ui(ui, |ui| {
            ui.selectable_value(&mut p.port, String::new(), text("None"));
            for port in ports {
                ui.selectable_value(&mut p.port, port.clone(), port);
            }
        });
        combo.response.labelled_by(name);
    });
    form::row(ui, text("Device number"), |ui, name| {
        ui.add(egui::DragValue::new(&mut p.device).range(0..=ALL_DEVICES)).labelled_by(name);
        form::note(ui, text("127: any machine"));
    });
    form::row(ui, text("Tracks"), |ui, name| {
        let mut count = p.tracks.len();
        if ui.add(egui::DragValue::new(&mut count).range(1..=MOST_TRACKS)).labelled_by(name).changed() {
            p.tracks.resize(count.clamp(1, MOST_TRACKS), String::new());
        }
    });
    form::switch(ui, &mut p.follow, text("Follow the transport: play, stop and record with the session"));
    form::foot(ui, |ui| ui.button(text("Look for MIDI outputs again")).clicked())
}

fn track_names(p: &mut Profile, ui: &mut egui::Ui) {
    egui::ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
        egui::Grid::new("machine_names").num_columns(4).spacing(vec2(12.0, 6.0)).show(ui, |ui| {
            for (i, name) in p.tracks.iter_mut().enumerate() {
                let label = ui.weak((i + 1).to_string());
                ui.add_sized(vec2(170.0, 24.0), egui::TextEdit::singleline(name).char_limit(16)).labelled_by(label.id);
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
    });
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::Services;

    #[test]
    fn a_machine_is_armed_and_runs_with_the_session() {
        let mut app = SoundApp::new(orion_engine::demo::demo_engine(), None, Services::default());
        assert!(app.run("ui.machine_arm", json!({"track": 1})).is_err(), "there is no machine yet");
        app.run("window.machine_arming", json!({})).unwrap();
        app.ui.machines[0].port = "nowhere".into();
        assert_eq!(app.run("ui.machine_arm", json!({"track": 2})).unwrap()["armed"], json!([2]));
        assert_eq!(app.machine.sent[0][4..10], [0x41, 0x04, 0x4F, 0, 0x60, 0x40]);
        assert!(app.machine_trouble().is_some(), "the output isn't there");
        app.machine.sent.clear();
        // It is told nothing of the transport unless it follows it.
        app.engine.transport.recording = true;
        app.follow_machine();
        assert!(app.machine.sent.is_empty());
        app.ui.machines[0].follow = true;
        app.engine.transport.recording = false;
        app.follow_machine();
        assert_eq!(app.machine.sent, [mmc::order(ALL_DEVICES, Order::RecordExit)]);
        assert!(app.run("ui.machine_arm", json!({"track": 25})).is_err());
        assert_eq!(app.run("ui.machine_arm", json!({"all": false})).unwrap()["armed"], json!([]));
    }
}
