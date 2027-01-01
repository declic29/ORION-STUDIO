//! A film on a Video track: choosing one to import there, and File › Export › Film with the Mix, which goes on behind a
//! progress window.

use crate::SoundApp;
use crate::localization::{error_text, text};
use crate::theme::{Tokens, bold};
use orion_model::{Track, TrackId, TrackKind};
use serde_json::{Value, json};

/// Asks for a film, and puts it on `track`, a Video track: at its beginning, or behind what it has.
pub(crate) fn choose(app: &mut SoundApp, track: TrackId) {
    let at = app.engine.session().track(track).and_then(|t| t.clips().iter().map(|c| c.end()).max()).unwrap_or(0);
    let Some(pick) = &app.services.pick_open else {
        let _ = app.dialogs.open_for_command(&app.engine, "file.import_video");
        return;
    };
    let Some(path) = pick("file.import_video", &[]) else { return };
    match crate::dialogs::unicode(&path) {
        Ok(path) => {
            let params = json!({"path": path, "at": at, "track": track.0});
            crate::import::start_video(app, params);
        }
        Err(e) => app.ui.say(error_text(&e.to_string())),
    }
}

/// On a Video track without a film: a button that asks for one.
pub(crate) fn invite(app: &mut SoundApp, ui: &mut egui::Ui, track: &Track, lane: egui::Rect) {
    if track.kind != TrackKind::Video || !track.clips().is_empty() || lane.height() < 26.0 {
        return;
    }
    let seen = lane.intersect(ui.clip_rect());
    let button = egui::Button::new(text("Import a Film…"));
    let at = egui::Rect::from_min_size(seen.left_center() + egui::vec2(12.0, -12.0), egui::vec2(140.0, 24.0));
    if seen.width() > 160.0 && ui.put(at, button).accessible_name(crate::localized_format!("Import a film on {track}", track = track.name)).clicked()
    {
        choose(app, track.id);
    }
}

/// What the menu of a Video track has of its own.
pub(crate) fn track_menu(app: &mut SoundApp, ui: &mut egui::Ui, track: TrackId) {
    if app.engine.session().track(track).is_none_or(|t| t.kind != TrackKind::Video) {
        return;
    }
    if ui.button(text("Import a Film…")).clicked() {
        choose(app, track);
    }
    let any = orion_engine::io::film::film_range(app.engine.session()).is_some();
    if ui.add_enabled(any, egui::Button::new(text("Export the Film with the Mix…"))).clicked() {
        crate::menus::invoke_menu(app, "file.export_film", "File > Export > Film with the Mix...");
    }
    ui.separator();
}

/// Starts `file.export_film` for `params` behind a progress window.
pub(crate) fn start(app: &mut SoundApp, params: &Value) -> Result<Value, String> {
    if app.bounce.is_some() || app.relay.bounce.is_some() || app.adm.is_some() || app.film.is_some() {
        return Err("a bounce is already running".into());
    }
    if app.engine.transport.recording {
        return Err("finish recording before bouncing".into());
    }
    app.take_editor_edits_for_export();
    app.film = Some(Box::new(orion_engine::cmd::film_job(&app.export_engine(), params).map_err(|e| e.to_string())?));
    Ok(json!({"started": true}))
}

/// Goes on with the export for a moment.
pub(crate) fn step(app: &mut SoundApp, ctx: &egui::Context) {
    let Some(job) = &mut app.film else { return };
    let said = match job.step(crate::bounce::slice()) {
        Ok(None) => {
            ctx.request_repaint();
            return;
        }
        Ok(Some(done)) => {
            let missing: Vec<(&str, &str)> = done.missing_audio.iter().map(|m| (m.audio.as_str(), m.track.as_str())).collect();
            let failed: Vec<(&str, &str)> = done.failed_plugins.iter().map(|f| (f.plugin.as_str(), f.track.as_str())).collect();
            let name = job.path().file_name().unwrap_or_default().to_string_lossy();
            let made = if done.copied {
                crate::localized_format!("Exported {name}: the film's own pictures, with the mix", name = name)
            } else {
                crate::localized_format!("Exported {name}: the edited film, with the mix", name = name)
            };
            let parts = [crate::bounce::missing_audio(&missing), crate::bounce::failed_plugins(&failed), Some(made)];
            parts.into_iter().flatten().collect::<Vec<_>>().join(" ")
        }
        Err(e) => error_text(&e.to_string()),
    };
    app.film = None;
    app.ui.say(said);
}

/// Shows how far the export got, with Cancel (or Esc).
pub(crate) fn show(app: &mut SoundApp, ctx: &egui::Context) {
    let Some(job) = &app.film else { return };
    let mut cancel = crate::framework::escape_pressed(ctx);
    egui::Modal::new(egui::Id::unique("film_progress")).show(ctx, |ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
        ui.set_width(320.0);
        let name = job.path().file_name().unwrap_or_default().to_string_lossy();
        ui.label(egui::RichText::new(crate::localized_format!("Exporting {name}", name = name)).font(bold(13.0)));
        ui.add(egui::ProgressBar::new(job.progress()));
        ui.horizontal(|ui| {
            cancel |= ui.button(text("Cancel")).clicked();
            ui.label(egui::RichText::new(format!("{:.0}%", job.progress() * 100.0)).color(Tokens::current().text_dim));
        });
    });
    if cancel {
        app.film = None;
        app.ui.say(text("Export cancelled").into());
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::Services;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn a_video_track_asks_for_its_film_and_the_film_comes_back_with_the_mix() {
        let dir = tempfile::tempdir().unwrap();
        let (film, out) = (dir.path().join("film.mp4"), dir.path().join("out.mp4"));
        std::fs::write(&film, orion_video::synth::h264_mp4(10, 10).unwrap()).unwrap();
        let services = Services { pick_open: Some(Box::new(move |_, _| Some(film.clone()))), ..Services::default() };
        let mut app = SoundApp::new(orion_engine::Engine::default(), None, services);
        let made = app.run("track.new", json!({"kind": "video", "name": "Picture"})).unwrap();
        let track = TrackId(made["tracks"][0].as_u64().unwrap());
        let builder = egui_kittest::Harness::builder().with_size(egui::vec2(1400.0, 900.0)).with_context_setup(crate::framework::install_headless);
        let mut h = builder.build_ui_state(
            |ui, app: &mut SoundApp| {
                app.logic(ui.ctx());
                app.ui(ui);
            },
            app,
        );
        h.run_steps(3);
        h.get_by_label("Import a film on Picture").click();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while h.state().engine.session().track(track).unwrap().clips().is_empty() {
            assert!(std::time::Instant::now() < until, "{}", h.state().ui.status);
            std::thread::sleep(std::time::Duration::from_millis(10));
            h.step();
        }
        h.run_steps(2);
        assert!(h.query_by_label("Import a film on Picture").is_none(), "it has one");
        h.state_mut().run("file.export_film", json!({"path": out.to_string_lossy()})).unwrap();
        while h.state().film.is_some() {
            assert!(std::time::Instant::now() < until);
            h.step();
        }
        assert!(out.exists() && h.state().ui.status.contains("out.mp4"), "{}", h.state().ui.status);
    }
}
