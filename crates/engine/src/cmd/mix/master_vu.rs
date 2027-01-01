//! `mix.master_vu`: how the VU meter of the master strip reads.

use super::{Engine, Result, Value, bad, json};
use orion_mix::master_vu::{CALIBRATIONS, KEYS, MODES, PEAKS, settings};

const CMD: &str = "mix.master_vu";

pub(super) fn set(e: &mut Engine, p: &Value) -> Result<Value> {
    let most = [CALIBRATIONS.len() - 1, 1, MODES.len() - 1, PEAKS.len() - 1, 24].map(|n| n as f64);
    let mut given = Vec::new();
    for ((name, key), most) in ["calibration", "response", "mode", "peak", "input_db"].into_iter().zip(KEYS).zip(most) {
        let Some(v) = p.get(name) else { continue };
        let least = if name == "input_db" { -most } else { 0.0 };
        let whole = !matches!(name, "response" | "input_db");
        let v = v.as_f64().filter(|v| (least..=most).contains(v) && (!whole || v.fract() == 0.0));
        given.push((key, v.ok_or_else(|| bad(CMD, format!("`{name}` must be from {least} to {most}")))?));
    }
    for (key, v) in given {
        e.session_mut().edit.values.insert(key.to_owned(), v);
    }
    let s = settings(&e.session().edit);
    Ok(json!({"calibration": s.calibration, "response": s.response, "mode": s.mode, "peak": s.peak, "input_db": s.input}))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use crate::Engine;
    use serde_json::json;

    #[test]
    fn the_settings_are_kept_with_the_session_and_what_is_out_of_range_changes_nothing() {
        let mut e = Engine::default();
        let plain = e.execute("mix.master_vu", &json!({})).unwrap();
        assert_eq!(plain, json!({"calibration": 1, "response": 0.5, "mode": 0, "peak": 2, "input_db": 0.0}));
        e.execute("mix.master_vu", &json!({"calibration": 5, "mode": 4, "input_db": -3.0})).unwrap();
        for wrong in [json!({"mode": 1, "peak": 6}), json!({"mode": 1.5}), json!({"response": 2}), json!({"input_db": "x"})] {
            assert!(e.execute("mix.master_vu", &wrong).is_err(), "{wrong}");
        }
        let now = e.execute("mix.master_vu", &json!({})).unwrap();
        assert_eq!(now, json!({"calibration": 5, "response": 0.5, "mode": 4, "peak": 2, "input_db": -3.0}));
    }
}
