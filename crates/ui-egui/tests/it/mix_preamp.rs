//! The preamp on the mixer's strips: its switch, its window and what the keys held reach.

use egui::accesskit::Role;
use egui::{Event, Modifiers, PointerButton, vec2};
use egui_kittest::{Harness, kittest::Queryable};
use orion_engine::cmd::preamp::of;
use orion_model::PREAMP_SLOT;
use orion_ui_egui::{MainWindow, Services, SoundApp};
use serde_json::json;

fn harness(window: MainWindow) -> Harness<'static, SoundApp> {
    let mut app = SoundApp::new(orion_engine::Engine::default(), None, Services::default());
    for (name, kind) in [("Kick", "audio"), ("Keys", "instrument"), ("Notes", "midi"), ("Voice", "audio")] {
        app.run("track.new", json!({"name": name, "kind": kind})).unwrap();
    }
    app.ui.window = window;
    let mut h = Harness::builder()
        .with_context_setup(orion_ui_egui::framework::install_headless)
        .with_size(vec2(1500.0, 1000.0))
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(
            |ui, app: &mut SoundApp| {
                app.logic(&ui.ctx().clone());
                app.ui(ui);
            },
            app,
        );
    h.run_steps(6);
    h
}

fn click(h: &mut Harness<'_, SoundApp>, name: &str, modifiers: Modifiers) {
    let pos = h.get_by_role_and_label(Role::Button, name).rect().center();
    h.event(Event::ModifiersChanged(modifiers));
    h.hover_at(pos);
    for pressed in [true, false] {
        h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers });
        h.run_steps(2);
    }
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    h.run_steps(3);
}

fn all(h: &Harness<'_, SoundApp>) -> Vec<Option<bool>> {
    h.state().engine.session().tracks.iter().map(|t| of(t).map(|i| !i.bypass)).collect()
}

#[test]
fn every_track_with_a_sound_has_a_switch_and_no_value_in_db() {
    let mut h = harness(MainWindow::Mix);
    for name in ["Kick", "Keys", "Voice"] {
        assert!(h.query_by_role_and_label(Role::Button, &format!("Preamp of {name}")).is_some(), "{name}");
    }
    assert!(h.query_by_role_and_label(Role::Button, "Preamp of Notes").is_none(), "MIDI has no sound");
    assert_eq!(h.query_all_by_label_contains("Input Trim").count(), 0);
    click(&mut h, "Preamp of Keys", Modifiers::NONE);
    assert_eq!(all(&h), [None, Some(true), None, None]);
    click(&mut h, "Preamp of Keys", Modifiers::NONE);
    assert_eq!(all(&h)[1], Some(false));
    click(&mut h, "Preamp of Kick", Modifiers::ALT);
    assert_eq!(all(&h), [Some(true), Some(true), None, Some(true)]);
    let id = orion_ui_egui::menus::command_for_path("Options > Activate HEAT", &orion_ui_egui::menus::ui_aliases()).unwrap();
    h.state_mut().run(&id, json!({})).unwrap();
    assert_eq!(all(&h), [Some(false), Some(false), None, Some(false)]);
}

#[test]
fn a_click_opens_it_on_that_track_without_turning_it_on() {
    let mut h = harness(MainWindow::Mix);
    click(&mut h, "Preamp, preamp settings of Voice", Modifiers::NONE);
    let voice = h.state().engine.session().tracks.iter().find(|t| t.name == "Voice").unwrap().id;
    assert_eq!(h.state().ui.plugin_windows, [(voice, PREAMP_SLOT)]);
    assert_eq!(all(&h)[3], Some(false));
    h.run_steps(4);
    let now = |h: &Harness<'_, SoundApp>, id: &str| of(h.state().engine.session().track(voice).unwrap()).unwrap().params[id];
    click(&mut h, "Model", Modifiers::NONE);
    assert_eq!(now(&h, "model"), 1.0);
    assert!(h.query_by_role_and_label(Role::Button, "ASTRIA, preamp settings of Voice").is_some(), "the strip names it");
    let at = h.get_by_role_and_label(Role::Slider, "Preamp Drive").rect().center();
    h.hover_at(at);
    h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.run_steps(1);
    for k in 1..=5 {
        h.hover_at(at - vec2(0.0, 8.0 * k as f32));
        h.run_steps(1);
    }
    h.event(Event::PointerButton { pos: at - vec2(0.0, 40.0), button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.run_steps(2);
    assert!(now(&h, "drive") > 4.0, "{}", now(&h, "drive"));
    // The whole turn is one step.
    h.state_mut().run("edit.undo", json!({})).unwrap();
    assert_eq!(now(&h, "drive"), 0.0);
    // A click goes to the next place of the selector.
    h.run_steps(2);
    let at = h.get_by_role_and_label(Role::Slider, "Oversampling").rect().center();
    h.hover_at(at);
    for pressed in [true, false] {
        h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
        h.run_steps(2);
    }
    assert_eq!(now(&h, "oversampling"), 3.0);
    // Its own bypass is the strip's switch.
    click(&mut h, "Preamp Bypass", Modifiers::NONE);
    assert_eq!(all(&h)[3], Some(true));
}

#[test]
fn its_window_steps_through_the_presets_and_compares_two_settings() {
    let mut h = harness(MainWindow::Mix);
    click(&mut h, "Preamp, preamp settings of Kick", Modifiers::NONE);
    h.run_steps(4);
    let now = |h: &Harness<'_, SoundApp>| {
        let of_kick = of(&h.state().engine.session().tracks[0]).unwrap();
        (of_kick.params["model"], of_kick.params["drive"])
    };
    click(&mut h, "Next preset", Modifiers::NONE);
    assert_eq!(now(&h), (0.0, 15.0));
    click(&mut h, "Settings B", Modifiers::NONE);
    assert_eq!(now(&h), (0.0, 15.0), "the other set starts as the one heard");
    for _ in 0..4 {
        click(&mut h, "Next preset", Modifiers::NONE);
    }
    assert_eq!(now(&h), (1.0, 20.0));
    click(&mut h, "Settings A", Modifiers::NONE);
    assert_eq!(now(&h), (0.0, 15.0));
    click(&mut h, "Settings B", Modifiers::NONE);
    assert_eq!(now(&h), (1.0, 20.0));
    // A value typed after a right click on its knob.
    let at = h.get_by_role_and_label(Role::Slider, "Mix").rect().center();
    h.hover_at(at);
    for pressed in [true, false] {
        h.event(Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE });
        h.run_steps(2);
    }
    h.event(Event::Text("40".into()));
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(of(&h.state().engine.session().tracks[0]).unwrap().params["mix"], 0.4);
}

#[test]
fn the_edit_window_has_it_as_a_column() {
    let mut h = harness(MainWindow::Edit);
    h.state_mut().run("view.edit_mic_preamps", json!({})).unwrap();
    h.run_steps(3);
    click(&mut h, "Preamp of Kick", Modifiers::NONE);
    assert_eq!(all(&h)[0], Some(true));
}

/// Settings saved before the strips had one show the section once; hidden after that, it stays hidden.
#[test]
fn older_settings_show_the_section_once() {
    let mut h = harness(MainWindow::Mix);
    let ui = &mut h.state_mut().ui;
    (ui.mix_views, ui.preamp_shown) = (vec!["io".into(), "console".into()], false);
    h.run_steps(2);
    assert_eq!(h.state().ui.mix_views, ["io", "mic_preamps"]);
    h.state_mut().run("view.mix_section", json!({"section": "mic_preamps"})).unwrap();
    h.run_steps(2);
    assert!(h.query_by_role_and_label(Role::Button, "Preamp of Kick").is_none());
}
