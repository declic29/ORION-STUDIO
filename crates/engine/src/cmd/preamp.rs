//! The preamp of a mixer strip: `mix.preamp` puts ORION Vintage Preamp ahead of a track's inserts, turns it on or off or takes it away, for
//! one track or many, and `mix.preamp_all` does it for all the tracks that have one, to compare.
//!
//! It is kept in a slot of its own beside the inserts (`PREAMP_SLOT`), so it is saved, automated, copied and bounced with the
//! track, and `mix.insert_param`, `mix.insert_params` and `mix.insert_bypass` take it as slot "preamp".

use super::{CommandSpec, always, bad, bool_or, tracks_required};
use crate::{Engine, Result, cmd};
use orion_dsp::plugins::vintage_preamp::{ID, INFO, KEPT, PRESETS};
use orion_model::{Insert, PREAMP_SLOT, Session, Track, TrackId};
use serde_json::{Value, json};

const CMD: &str = "mix.preamp";
const ALL: &str = "mix.preamp_all";
const NONE: &str = "no track has a preamp yet: turn it on in a Mix strip";

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(
            "mix.preamp",
            "Preamp",
            [],
            None,
            "{track? | tracks?: [ids] (absent: the selected tracks), on?: bool (absent: flips it), copy_from?: track whose preamp settings they take, preset?: name of one of its own presets, remove?: true takes it off the tracks} — the circuits of NOVA or ASTRIA (parameter `model`), ahead of the inserts of each track; its settings are those of slot \"preamp\" → {on, slot, tracks: [ids], skipped: [ids of tracks without a sound of their own]}",
            always,
            preamp
        ),
        cmd!(
            "mix.preamp_all",
            "Activate Preamps",
            ["Options"],
            None,
            "{value?: bool} (flips when omitted) — turns the preamp of all the tracks that have one on or off, to compare; settings are kept → {value, tracks}",
            |e| if e.session().tracks.iter().any(|t| of(t).is_some()) { Ok(()) } else { Err(NONE.into()) },
            all_on_or_off
        ),
    ]
}

/// A track's preamp.
pub fn of(track: &Track) -> Option<&Insert> {
    track.mixer.inserts.get(PREAMP_SLOT)?.as_ref()
}

/// Whether `track` plays through its preamp.
pub fn is_on(track: &Track) -> bool {
    of(track).is_some_and(|i| i.active && !i.bypass)
}

/// Whether any track plays through one.
pub fn any_on(s: &Session) -> bool {
    s.tracks.iter().any(is_on)
}

/// Whether a track of this kind has a sound to amplify.
pub fn takes_one(track: &Track) -> bool {
    track.kind.is_audio_path()
}

fn preamp(e: &mut Engine, p: &Value) -> Result<Value> {
    let tracks = tracks_required(e, CMD, p)?;
    let takes = |e: &Engine, t: &TrackId| e.session().track(*t).is_some_and(takes_one);
    let (tracks, skipped): (Vec<TrackId>, Vec<TrackId>) = tracks.into_iter().partition(|t| takes(e, t));
    if tracks.is_empty() {
        return Err(bad(CMD, "no track with a sound of its own"));
    }
    if bool_or(p, "remove", false) {
        for t in &tracks {
            super::mix::insert_remove(e, &json!({"track": t.0, "slot": PREAMP_SLOT}))?;
        }
        return Ok(json!({"on": false, "slot": PREAMP_SLOT, "tracks": tracks, "skipped": skipped}));
    }
    let copied = match p.get("copy_from").and_then(Value::as_u64) {
        Some(from) => Some(e.session().track(TrackId(from)).and_then(of).cloned().ok_or_else(|| bad(CMD, "`copy_from` has no preamp"))?),
        None => None,
    };
    let preset = match p.get("preset").and_then(Value::as_str) {
        Some(name) => Some(PRESETS.iter().find(|p| p.name.eq_ignore_ascii_case(name)).ok_or_else(|| bad(CMD, format!("no preset `{name}`")))?),
        None => None,
    };
    let was = tracks.iter().any(|t| e.session().track(*t).is_some_and(is_on));
    let on = p.get("on").and_then(Value::as_bool).unwrap_or(if copied.is_some() || preset.is_some() { true } else { !was });
    for t in &tracks {
        if e.session().track(*t).and_then(of).is_none() {
            put(e, *t);
        }
        if let Some(from) = &copied {
            let all = from.params.iter().map(|(id, v)| (id.clone(), json!(v))).collect::<serde_json::Map<_, _>>();
            set(e, *t, &Value::Object(all))?;
        }
        if let Some(p) = preset {
            let value = |id: &str, default: f32| p.values.iter().find(|(of, _)| *of == id).map_or(default, |(_, v)| *v);
            let theirs = INFO.params.iter().filter(|i| !KEPT.contains(&i.id));
            let values: serde_json::Map<String, Value> = theirs.map(|i| (i.id.to_owned(), json!(value(i.id, i.default)))).collect();
            set(e, *t, &Value::Object(values))?;
        }
        if let Some(ins) = insert_of(e, *t) {
            ins.bypass = !on;
            ins.active |= on;
            if let Some(p) = preset {
                ins.preset = p.name.into();
            }
        }
    }
    Ok(json!({"on": on, "slot": PREAMP_SLOT, "tracks": tracks, "skipped": skipped}))
}

fn set(e: &mut Engine, t: TrackId, values: &Value) -> Result<()> {
    let params = json!({"track": t.0, "slot": PREAMP_SLOT, "params": values});
    super::mix::insert_params(e, &params).map(drop)
}

fn insert_of(e: &mut Engine, t: TrackId) -> Option<&mut Insert> {
    e.session_mut().track_mut(t)?.mixer.inserts.get_mut(PREAMP_SLOT)?.as_mut()
}

fn put(e: &mut Engine, t: TrackId) {
    let mut ins = Insert::new(ID);
    for param in INFO.params {
        ins.params.insert(param.id.to_string(), param.default);
    }
    if let Some(tr) = e.session_mut().track_mut(t) {
        tr.mixer.inserts.resize(PREAMP_SLOT + 1, None);
        if let Some(place) = tr.mixer.inserts.get_mut(PREAMP_SLOT) {
            *place = Some(ins);
        }
    }
    e.replace_plugin_state(t, PREAMP_SLOT);
    e.retake_insert(t, PREAMP_SLOT);
}

fn all_on_or_off(e: &mut Engine, p: &Value) -> Result<Value> {
    let value = bool_or(p, "value", !any_on(e.session()));
    let have: Vec<TrackId> = e.session().tracks.iter().filter(|t| of(t).is_some()).map(|t| t.id).collect();
    if have.is_empty() {
        return Err(bad(ALL, NONE));
    }
    for t in &have {
        if let Some(ins) = insert_of(e, *t) {
            ins.bypass = !value;
        }
    }
    Ok(json!({"value": value, "tracks": have}))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn session() -> (Engine, Vec<TrackId>) {
        let mut e = Engine::default();
        let mut made = |kind: &str| TrackId(e.execute("track.new", &json!({"kind": kind})).unwrap()["tracks"][0].as_u64().unwrap());
        let tracks = ["audio", "aux", "instrument", "midi"].map(&mut made).to_vec();
        (e, tracks)
    }

    fn state(e: &Engine, t: TrackId) -> Option<bool> {
        of(e.session().track(t).unwrap()).map(|i| !i.bypass)
    }

    #[test]
    fn the_switch_puts_it_ahead_of_the_inserts_and_keeps_its_settings() {
        let (mut e, t) = session();
        e.execute(CMD, &json!({"track": t[0].0})).unwrap();
        assert_eq!(state(&e, t[0]), Some(true));
        e.execute("mix.insert_param", &json!({"track": t[0].0, "slot": "preamp", "param": "drive", "value": 2.0})).unwrap();
        e.execute(CMD, &json!({"track": t[0].0})).unwrap();
        assert_eq!(state(&e, t[0]), Some(false));
        let tr = e.session().track(t[0]).unwrap();
        assert_eq!(of(tr).unwrap().params["drive"], 2.0);
        assert!(tr.mixer.inserts[..PREAMP_SLOT].iter().all(Option::is_none), "no insert is taken");
        // A new insert goes in a real one.
        let made = e.execute("mix.insert", &json!({"track": t[0].0, "plugin": "gain"})).unwrap();
        assert_eq!(made["slot"], 0);
        e.execute(CMD, &json!({"track": t[0].0, "remove": true})).unwrap();
        assert_eq!((state(&e, t[0]), e.session().track(t[0]).unwrap().mixer.inserts.len()), (None, PREAMP_SLOT));
        assert!(e.undo());
        assert_eq!(state(&e, t[0]), Some(false));
    }

    #[test]
    fn many_tracks_take_one_and_one_switch_compares_them() {
        let (mut e, t) = session();
        assert!(e.execute(ALL, &json!({})).is_err(), "none has it yet");
        let ids: Vec<u64> = t.iter().map(|t| t.0).collect();
        let r = e.execute(CMD, &json!({"tracks": ids, "on": true})).unwrap();
        assert_eq!(r["skipped"], json!([ids[3]]), "MIDI has no sound");
        assert_eq!(e.execute(ALL, &json!({})).unwrap()["value"], false);
        assert!(!any_on(e.session()));
        assert!(e.execute(CMD, &json!({"track": ids[3]})).is_err());
        e.execute("mix.insert_param", &json!({"track": ids[0], "slot": "preamp", "param": "model", "value": 1})).unwrap();
        e.execute(CMD, &json!({"tracks": [ids[1]], "copy_from": ids[0]})).unwrap();
        let copy = of(e.session().track(t[1]).unwrap()).unwrap();
        assert_eq!((copy.params["model"], copy.bypass), (1.0, false));
        e.execute(CMD, &json!({"track": ids[0], "preset": "nova - parallel"})).unwrap();
        let first = &of(e.session().track(t[0]).unwrap()).unwrap().params;
        assert_eq!((first["model"], first["drive"], first["mix"]), (0.0, 30.0, 0.35));
        assert!(e.execute(CMD, &json!({"track": ids[0], "preset": "x"})).is_err());
    }

    #[test]
    fn a_saved_session_has_it_when_it_is_opened() {
        let (mut e, t) = session();
        e.execute(CMD, &json!({"track": t[0].0})).unwrap();
        let dir = std::env::temp_dir().join(format!("orion-preamp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.orion");
        e.execute("session.save_as", &json!({"path": path.to_string_lossy()})).unwrap();
        let mut e = Engine::default();
        e.execute("session.open", &json!({"path": path.to_string_lossy()})).unwrap();
        assert_eq!(state(&e, t[0]), Some(true));
        assert_eq!(state(&e, t[1]), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_session_with_the_preamp_there_was_opens_with_this_one() {
        let (mut e, t) = session();
        e.execute(CMD, &json!({"tracks": [t[0].0, t[1].0], "on": true})).unwrap();
        e.execute(CMD, &json!({"track": t[1].0, "on": false})).unwrap();
        for t in &t[..2] {
            let tr = e.session_mut().track_mut(*t).unwrap();
            let ins = tr.mixer.inserts[PREAMP_SLOT].as_mut().unwrap();
            (ins.plugin, ins.preset) = ("valvra".into(), "Punchy Kick".into());
            ins.params = [("drive".to_owned(), 2.0), ("seed".to_owned(), 5.0)].into();
            let param = orion_model::AutoParam::Plugin { slot: PREAMP_SLOT as u8, param: "drive".into() };
            tr.automation.push(orion_model::AutomationLane::new(param));
        }
        let s = Session::from_json(&e.session().to_json().unwrap()).unwrap();
        for (t, on) in [(t[0], true), (t[1], false)] {
            let tr = s.track(t).unwrap();
            let now = of(tr).unwrap();
            assert_eq!((now.plugin.as_str(), is_on(tr), now.params.len()), (ID, on, 0));
            assert!(tr.automation.iter().all(|l| !matches!(l.param, orion_model::AutoParam::Plugin { .. })));
        }
    }
}
