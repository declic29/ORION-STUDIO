//! The VU meter of the mixer's master strip: what goes out after the master fader, without the metronome. Its settings are
//! values of the session's edit state, one under [`KEYS`] for each.

pub use orion_dsp::ross_vu::{CALIBRATIONS, MODES, PEAKS, Reading, RossVu, Settings};

use crate::pan::itu_stereo_fold;
use orion_model::{EditState, Speaker};

/// The calibration, the response, the mode, the lamp's threshold and the input.
pub const KEYS: [&str; 5] = ["master_vu.calibration", "master_vu.response", "master_vu.mode", "master_vu.peak", "master_vu.input"];

pub fn settings(edit: &EditState) -> Settings {
    let plain = Settings::default();
    let [calibration, response, mode, peak, input] = KEYS;
    let value = |key: &str, default: f32| edit.value(key, f64::from(default)) as f32;
    let at = |key: &str, default: usize, n: usize| (value(key, default as f32).round().max(0.0) as usize).min(n - 1);
    Settings {
        calibration: at(calibration, plain.calibration, CALIBRATIONS.len()),
        response: value(response, plain.response).clamp(0.0, 1.0),
        mode: at(mode, plain.mode, MODES.len()),
        peak: at(peak, plain.peak, PEAKS.len()),
        input: value(input, plain.input).clamp(-24.0, 24.0),
    }
}

/// Measures the first `frames` of `main`, whose channels are `speakers`, folded to stereo when there are more. A mono mix
/// reads alike on both sides.
pub(crate) fn measure(vu: &mut RossVu, speakers: &[Speaker], main: &[Vec<f32>], frames: usize) {
    let at = |c: usize, i: usize| main.get(c).and_then(|m| m.get(i)).copied().unwrap_or(0.0);
    match speakers.len() {
        0 | 1 => vu.process(frames, |i| [at(0, i); 2]),
        2 => vu.process(frames, |i| [at(0, i), at(1, i)]),
        _ => vu.process(frames, |i| {
            speakers.iter().enumerate().fold([0.0; 2], |[l, r], (c, sp)| {
                let (to_l, to_r) = itu_stereo_fold(*sp);
                [l + to_l * at(c, i), r + to_r * at(c, i)]
            })
        }),
    }
}
