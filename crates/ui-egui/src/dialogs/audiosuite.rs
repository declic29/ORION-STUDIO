//! The windows of the AudioSuite menu: what a process does to the selected clips, with their levels before and after it, and
//! a way to hear it first.

mod view;

use super::{SoundApp, Value, json};
use crate::form;
use crate::localization::text;
use crate::theme::Tokens;
use orion_engine::cmd::audiosuite::{Measured, listen, measure, shape};
use orion_model::{ClipId, Session};
use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, mpsc};

/// The speed ramp's choices in the AudioSuite window: param id, label, default, and (value, name) pairs.
pub(super) const SPEED_RAMP_CHOICES: [(&str, &str, f32, &[(f32, &str)]); 3] = [
    ("change", "Change", 0.0, &[(0.0, "Slow Down"), (1.0, "Speed Up")]),
    ("selection", "Selection", 0.0, &[(0.0, "Fit To"), (1.0, "Extend")]),
    ("fades", "Fades", 1.0, &[(1.0, "On"), (0.0, "Off")]),
];

type Params = BTreeMap<String, f32>;

/// More clips than this aren't measured one by one.
const MOST_MEASURED: usize = 40;

/// What the windows know of the selected clips.
#[derive(Default)]
pub(crate) struct Suite {
    /// The clips measured, and the revision of the session they were measured in.
    of: Option<(u64, Vec<ClipId>)>,
    coming: Option<Receiver<Vec<Measured>>>,
    clips: Vec<Measured>,
    /// A sound is being heard: whether it is the clip as it was.
    listening: Option<bool>,
    said: Option<String>,
}

/// Runs `work` beside the interface; in the web build, where there are no threads, at once.
fn beside(work: impl FnOnce() + Send + 'static) {
    #[cfg(target_arch = "wasm32")]
    work();
    #[cfg(not(target_arch = "wasm32"))]
    if let Err(e) = std::thread::Builder::new().name("audiosuite".into()).spawn(work) {
        log::warn!("the clips can't be measured: {e}");
    }
}

fn selected(app: &SoundApp) -> Vec<ClipId> {
    let s = app.engine.session();
    s.edit.selected_clips.iter().copied().filter(|c| s.find_clip(*c).is_some_and(|(_, c)| c.is_audio())).collect()
}

/// Measures the selected clips again when they or the session changed.
fn follow(app: &mut SoundApp, ctx: &egui::Context) {
    let now = (app.engine.revision, selected(app));
    if app.suite_view.of.as_ref() != Some(&now) {
        let (session, clips): (Arc<Session>, _) = (app.engine.session_arc(), now.1.clone());
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        app.suite_view.of = Some(now);
        app.suite_view.coming = Some(rx);
        beside(move || {
            let done = clips.iter().take(MOST_MEASURED).filter_map(|c| measure(&session, *c).ok()).collect();
            if tx.send(done).is_ok() {
                ctx.request_repaint();
            }
        });
    }
    match app.suite_view.coming.as_ref().map(Receiver::try_recv) {
        Some(Ok(clips)) => (app.suite_view.clips, app.suite_view.coming) = (clips, None),
        Some(Err(TryRecvError::Disconnected)) => (app.suite_view.clips, app.suite_view.coming) = (Vec::new(), None),
        _ => {}
    }
}

/// Plays what `process` makes of the first selected clip, or that clip as it is.
fn hear(app: &mut SoundApp, process: &str, params: &Params, original: bool) -> Result<(), String> {
    let nothing = || text("There is no audio output to listen with").to_owned();
    if app.is_playing() {
        app.run("transport.stop", json!({}))?;
    }
    let session = app.engine.session_arc();
    let clip = selected(app).first().copied();
    let process = if original { "original".to_owned() } else { process.to_owned() };
    let params: Vec<(String, f32)> = params.iter().map(|(k, v)| (k.clone(), *v)).collect();
    let rate = session.sample_rate.hz();
    let p = app.player.as_ref().filter(|p| !p.output_stopped() && !p.output_stalled()).ok_or_else(nothing)?;
    p.set_preview(1.0, false);
    p.preview(0.0, move |_| {
        let channels = listen(&session, clip, &process, &params).map_err(|e| e.to_string())?;
        let format = orion_model::ChannelFormat::for_channels(channels.len());
        let options = craft_audio::EncodeOptions::new(craft_audio::EncodeFormat::Wav).with_bit_depth(craft_audio::BitDepth::Float32);
        let file = craft_audio::encode(&craft_audio::AudioBuffer { sample_rate: rate, channels }, &options).map_err(|e| e.to_string())?;
        let decoder = craft_audio::Decoder::open(file, None, &Default::default()).map_err(|e| e.to_string())?;
        Ok((decoder, format))
    })?;
    app.suite_view.listening = Some(original);
    Ok(())
}

fn stop(app: &mut SoundApp) {
    if app.suite_view.listening.take().is_some()
        && let Some(p) = &app.player
    {
        p.stop_preview();
    }
}

/// Whether the process has a window of its own, which shows levels and lets it be heard.
fn own(process: &str) -> bool {
    matches!(process, "gain" | "normalize" | "dc_offset_removal" | "time_stretch" | "signal_generator")
}

/// Process-parameter window for the chosen AudioSuite process, with its controls and Render action.
pub(super) fn audiosuite_window(app: &mut SoundApp, ctx: &egui::Context) {
    let Some(process) = app.ui.audiosuite.clone() else {
        stop(app);
        return;
    };
    let mut open = true;
    let title = match process.as_str() {
        "normalize" => "Normalize".to_owned(),
        "time_stretch" => "Time Compression Expansion".to_owned(),
        other => orion_dsp::plugin_info(other).map_or_else(|| other.replace('_', " "), |p| p.name.to_string()),
    };
    if own(&process) {
        follow(app, ctx);
    }
    let shown = form::window(crate::localized_format!("AudioSuite · {title}", title = text(&title)))
        .id(egui::Id::unique("AudioSuite process"))
        .open(&mut open)
        .default_width(480.0)
        .show(ctx, |ui| form::body(ui, |ui| contents(app, ui, &process)));
    crate::panels::escape_window(ctx, &shown, &mut open);
    if !open {
        app.ui.audiosuite = None;
        stop(app);
    }
}

fn contents(app: &mut SoundApp, ui: &mut egui::Ui, process: &str) {
    let key = egui::Id::unique(("as_params", process.to_owned()));
    let mut params: Params = ui.ctx().memory(|m| m.data.get_temp(key)).unwrap_or_default();
    ui.spacing_mut().slider_width = 170.0;
    match process {
        "gain" => view::gain(app, ui, &mut params),
        "normalize" => view::normalize(app, ui, &mut params),
        "dc_offset_removal" => view::dc(app, ui, &mut params),
        "time_stretch" => view::stretch(app, ui, &mut params),
        "signal_generator" => view::signal(app, ui, &mut params),
        other => {
            form::card(ui, |ui| plain(ui, other, &mut params));
        }
    }
    ui.ctx().memory_mut(|m| m.data.insert_temp(key, params.clone()));
    let generator = orion_dsp::is_generator(process);
    form::note(
        ui,
        if generator {
            text("Fills the selection on the selected tracks with a new clip.")
        } else {
            text("Processes the selected clips and replaces them with rendered audio.")
        },
    );
    if let Some(said) = &app.suite_view.said {
        ui.colored_label(Tokens::current().meter_red, said);
    }
    form::foot(ui, |ui| {
        if ui.add(crate::widgets::primary_button(text("Render"))).clicked() {
            stop(app);
            let p: serde_json::Map<String, Value> = params.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
            app.suite_view.said = app
                .run("audiosuite.process", json!({"process": process, "params": p}))
                .err()
                .map(|e| crate::localization::error_text(e.rsplit_once("`: ").map_or(e.as_str(), |(_, why)| why)));
        }
        if own(process) {
            listening(app, ui, process, &params);
        }
    });
}

/// The keys that let the process, and the clip as it is, be heard.
fn listening(app: &mut SoundApp, ui: &mut egui::Ui, process: &str, params: &Params) {
    if app.suite_view.listening.is_some() {
        if app.player.as_ref().is_none_or(|p| p.preview_status().is_none()) {
            app.suite_view.said = app.player.as_ref().and_then(|p| p.take_preview_error());
            app.suite_view.listening = None;
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
    }
    let generator = orion_dsp::is_generator(process);
    let free = generator || !selected(app).is_empty();
    for (original, name) in [(false, "Listen"), (true, "Original")] {
        if original && generator {
            continue;
        }
        let on = app.suite_view.listening == Some(original);
        let key = egui::Button::new(text(if on { "Stop" } else { name })).selected(on);
        if ui.add_enabled(free, key).on_hover_text(text("The first 30 seconds of the first selected clip")).clicked() {
            stop(app);
            app.suite_view.said = if on { None } else { hear(app, process, params, original).err() };
        }
    }
}

/// The controls of a process without a window of its own.
fn plain(ui: &mut egui::Ui, process: &str, params: &mut Params) {
    if let Some(info) = orion_dsp::plugin_info(process) {
        for p in info.params {
            let v = params.entry(p.id.to_string()).or_insert(p.default);
            view::slide(ui, p.name, v, p.min..=p.max, p.default);
        }
        return;
    }
    match process {
        "pitch_shift" => view::slide(ui, "Semitones", params.entry("semitones".into()).or_insert(0.0), -24.0..=24.0, 0.0),
        "speed_ramp" => {
            for (id, label, default, choices) in SPEED_RAMP_CHOICES {
                let v = params.entry(id.to_string()).or_insert(default);
                form::row(ui, text(label), |ui, _| {
                    for &(value, name) in choices.iter().rev() {
                        crate::widgets::radio_value(ui, v, value, text(name));
                    }
                });
            }
        }
        _ => form::empty(ui, text("No parameters.")),
    }
}
