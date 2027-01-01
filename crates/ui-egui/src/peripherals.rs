//! Setup › Peripherals: what is plugged in beside the audio device, each on a tab: control surfaces, the timecode and the
//! beat clock, external recorders, and the MIDI inputs.

use crate::SoundApp;
use crate::form;
use crate::localization::text;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Tab {
    #[default]
    Surfaces,
    Synchronization,
    Machine,
    Midi,
}

const TABS: [(Tab, &str); 4] =
    [(Tab::Surfaces, "Control Surfaces"), (Tab::Synchronization, "Synchronization"), (Tab::Machine, "Machine Control"), (Tab::Midi, "MIDI Studio")];

#[derive(Default)]
pub(crate) struct Peripherals {
    open: bool,
    tab: Tab,
    /// The MIDI outputs there are, and when they were looked for.
    outputs: (Vec<String>, f64),
    /// The output that plays a test note, until when.
    test: Option<(orion_playback::sync::MidiOut, f64)>,
    trouble: String,
}

/// How often the outputs are looked for again, in seconds.
const LOOK_AGAIN: f64 = 2.0;
const TEST_NOTE: u8 = 60;
const TEST_SECONDS: f64 = 0.4;

pub(crate) fn open(app: &mut SoundApp, value: Option<bool>) -> serde_json::Value {
    app.peripherals.open = value.unwrap_or(!app.peripherals.open);
    if app.peripherals.open {
        crate::surface::window::look(app);
        crate::machine::prepare(app);
    }
    serde_json::json!({"value": app.peripherals.open})
}

/// Opens the window on the surfaces, or closes it when it shows them already.
pub(crate) fn open_surfaces(app: &mut SoundApp, value: Option<bool>) -> serde_json::Value {
    let there = app.peripherals.open && app.peripherals.tab == Tab::Surfaces;
    app.peripherals.tab = Tab::Surfaces;
    open(app, Some(value.unwrap_or(!there)))
}

/// Opens the window on `tab`, whatever it shows now.
pub(crate) fn open_on(app: &mut SoundApp, tab: Tab) -> serde_json::Value {
    app.peripherals.tab = tab;
    open(app, Some(true))
}

pub(crate) fn show(app: &mut SoundApp, ctx: &egui::Context) {
    end_test(app, ctx);
    let mut open_now = app.peripherals.open;
    if !open_now || app.peripherals.tab != Tab::Surfaces {
        app.surface.view.stop_waiting();
    }
    if !open_now {
        return;
    }
    let heard = app.midi_inputs.as_ref().map_or(0, |m| m.ports().iter().filter(|p| p.enabled && p.open).count());
    let about =
        crate::localized_format!("Connected surfaces: {surfaces} · MIDI inputs in use: {inputs}", surfaces = app.surface.connected(), inputs = heard);
    let window = crate::banded::Banded {
        id: "Peripherals",
        title: text("Peripherals"),
        width: 720.0,
        picture: ("peripherals", include_bytes!("../../../assets/dialogs/peripherals.png"), 920.0 / 872.0),
        about: &about,
        dot: None,
    };
    // The same height on every tab, so that the window doesn't jump from one to the other.
    let room = (ctx.content_rect().height() - 270.0).clamp(140.0, 440.0);
    window.show(
        ctx,
        &mut open_now,
        app,
        |app, ui| {
            form::tabs(ui, &mut app.peripherals.tab, TABS.map(|(tab, name)| (tab, text(name))), |_| false);
            let page = egui::ScrollArea::vertical().id_salt(("peripherals", app.peripherals.tab as u8)).max_height(room).min_scrolled_height(room);
            page.auto_shrink(false).show(ui, |ui| match app.peripherals.tab {
                Tab::Surfaces => crate::surface::window::contents(app, ui),
                Tab::Synchronization => synchronization(app, ui),
                Tab::Machine => crate::machine::profile(app, ui),
                Tab::Midi => midi(app, ui),
            });
        },
        foot,
    );
    app.peripherals.open = open_now;
}

/// The foot: what the tab is for, or the keys that act on it.
fn foot(app: &mut SoundApp, ui: &mut egui::Ui) {
    let said = match app.peripherals.tab {
        Tab::Surfaces => return crate::surface::window::foot(app, ui),
        Tab::Synchronization => "Plays in time with other devices, or has them play in time with the session.",
        Tab::Machine => "Starts, stops and arms a recorder that speaks MIDI Machine Control.",
        Tab::Midi => "Devices plugged in later show up by themselves.",
    };
    ui.set_min_height(26.0);
    form::note(ui, text(said));
}

fn synchronization(app: &mut SoundApp, ui: &mut egui::Ui) {
    form::section(ui, text("Timecode"), |ui| {
        let mut online = app.engine.session().edit.flag("options.transport_online");
        if form::switch(ui, &mut online, text("Online")).changed() {
            let _ = app.run("options.transport_online", serde_json::json!({}));
        }
        form::value(ui, text("Status"), app.sync_status());
        form::note(ui, text("With Online on, playback follows the MIDI timecode that comes in."));
    });
    form::section(ui, text("MIDI Beat Clock"), |ui| {
        let mut clock = app.engine.session().edit.flag("midi.beat_clock");
        if form::switch(ui, &mut clock, text("Send the clock")).changed() {
            let _ = app.run("setup.midi_beat_clock", serde_json::json!({"enabled": clock}));
        }
        form::row(ui, text("MIDI output"), |ui, name| {
            let to = app.clock_destination();
            let shown = to.clone().unwrap_or_else(|| text("Choose an output").into());
            let list = form::list("beat_clock_output", shown).show_ui(ui, |ui| {
                let ports = orion_playback::sync::output_ports().unwrap_or_default();
                if ports.is_empty() {
                    ui.label(text("No MIDI output"));
                }
                for port in ports {
                    if ui.selectable_label(to.as_ref() == Some(&port), &port).clicked() {
                        let _ = app.run("setup.midi_beat_clock", serde_json::json!({"destination": port}));
                    }
                }
            });
            list.response.labelled_by(name);
        });
        form::row(ui, text("Clock offset"), |ui, name| {
            let s = app.engine.session();
            let rate = s.sample_rate.as_f64();
            let mut ms = s.edit.value("midi.beat_clock.offset", 0.0) / rate * 1_000.0;
            let field = egui::DragValue::new(&mut ms).range(-500.0..=500.0).max_decimals(1).suffix(" ms");
            let hint = text("Makes up for the delay of the connected device: a positive offset sends the clock earlier");
            if ui.add(field).labelled_by(name).on_hover_text(hint).changed() {
                let _ = app.run("setup.midi_beat_clock", serde_json::json!({"offset": (ms / 1_000.0 * rate).round()}));
            }
        });
        if let Some(why) = app.clock_trouble() {
            ui.colored_label(crate::theme::Tokens::current().meter_red, why);
        }
    });
}

/// Lets the test note go.
fn end_test(app: &mut SoundApp, ctx: &egui::Context) {
    let now = ctx.input(|i| i.time);
    let Some((out, until)) = app.peripherals.test.as_mut() else { return };
    if now < *until {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(*until - now));
        return;
    }
    let _ = out.send(&[0x80, TEST_NOTE, 0]);
    app.peripherals.test = None;
}

fn outputs(app: &mut SoundApp, ui: &mut egui::Ui) {
    let now = ui.input(|i| i.time);
    if app.peripherals.outputs.1 <= now {
        app.peripherals.outputs = (orion_playback::sync::output_ports().unwrap_or_default(), now + LOOK_AGAIN);
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(LOOK_AGAIN));
    if app.peripherals.outputs.0.is_empty() {
        form::empty(ui, text("No MIDI output"));
    }
    for name in app.peripherals.outputs.0.clone() {
        form::row(ui, &name, |ui, _| {
            let free = app.peripherals.test.is_none();
            let test = ui.add_enabled(free, egui::Button::new(text("Test")));
            if test.on_hover_text(text("Plays a note on this output")).clicked() {
                app.peripherals.trouble.clear();
                let sent = orion_playback::sync::MidiOut::open(&name).and_then(|mut out| out.send(&[0x90, TEST_NOTE, 100]).map(|()| out));
                match sent {
                    Ok(out) => app.peripherals.test = Some((out, now + TEST_SECONDS)),
                    Err(why) => app.peripherals.trouble = format!("{name}: {}", crate::localization::error_text(&why)),
                }
            }
        });
    }
    if !app.peripherals.trouble.is_empty() {
        ui.colored_label(crate::theme::Tokens::current().meter_red, &app.peripherals.trouble);
    }
}

fn midi(app: &mut SoundApp, ui: &mut egui::Ui) {
    let ports: Vec<(String, bool, bool)> =
        app.midi_inputs.as_ref().map(|m| m.ports().iter().map(|p| (p.name.clone(), p.enabled, p.open)).collect()).unwrap_or_default();
    form::section(ui, text("Inputs"), |ui| {
        if ports.is_empty() {
            form::empty(ui, text("No MIDI input"));
        }
        for (name, mut on, heard) in ports {
            let surface = app.ui.surfaces.units.iter().any(|u| u.input == name);
            if ui.add_enabled_ui(!surface, |ui| form::switch(ui, &mut on, &name)).inner.changed() {
                let _ = app.run("setup.midi_input_devices", serde_json::json!({ if on { "enable" } else { "disable" }: [name] }));
            }
            if surface {
                form::note(ui, text("control surface"));
            } else if on && !heard {
                form::note(ui, text("in use by another program"));
            }
        }
        form::note(ui, text("The MIDI devices heard on armed tracks. A device plugged in later joins the list."));
    });
    form::section(ui, text("Outputs"), |ui| {
        outputs(app, ui);
        form::note(ui, text("The devices that the clock, control surfaces and external recorders can use."));
    });
}
