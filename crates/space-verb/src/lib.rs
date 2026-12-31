//! Space Verb: a reverb with nine spaces on one engine, by Marcos Quirino Deida (MIT licence, see `README.md`).
//!
//! The engine allocates and locks nothing while it plays.
#![allow(clippy::too_many_arguments, clippy::cognitive_complexity, clippy::needless_range_loop, clippy::manual_memcpy)]

pub mod engine;
pub mod params;
pub mod preset;
pub mod view;

pub use engine::Engine;
pub use params::{Mode, ParamId, ParamSpec};
pub use preset::Preset;

use std::sync::LazyLock;

/// The files of the presets, by space.
const FILES: [&str; 38] = [
    include_str!("../presets/Room/Classroom.preset"),
    include_str!("../presets/Room/Drum Room.preset"),
    include_str!("../presets/Room/Large Live Room.preset"),
    include_str!("../presets/Room/Reverse Swell.preset"),
    include_str!("../presets/Room/Snare Room.preset"),
    include_str!("../presets/Room/Vocal Booth.preset"),
    include_str!("../presets/Hall/Cathedral.preset"),
    include_str!("../presets/Hall/Lecture Hall.preset"),
    include_str!("../presets/Hall/Medium Hall.preset"),
    include_str!("../presets/Hall/Recital Hall.preset"),
    include_str!("../presets/Hall/Stone Church.preset"),
    include_str!("../presets/Hall/Vocal Hall.preset"),
    include_str!("../presets/Plate/Open Plate.preset"),
    include_str!("../presets/Plate/Plate Slap.preset"),
    include_str!("../presets/Plate/Snare Plate.preset"),
    include_str!("../presets/Plate/Vocal Plate.preset"),
    include_str!("../presets/Chamber/Echo Chamber.preset"),
    include_str!("../presets/Chamber/Small Chamber.preset"),
    include_str!("../presets/Chamber/Tiled Chamber.preset"),
    include_str!("../presets/Concert Hall/Dry Stage.preset"),
    include_str!("../presets/Concert Hall/Full House.preset"),
    include_str!("../presets/Concert Hall/Lush Strings.preset"),
    include_str!("../presets/Concert Hall/Opera House.preset"),
    include_str!("../presets/Concert Hall/Symphony Hall.preset"),
    include_str!("../presets/Random Hall/Drifting Hall.preset"),
    include_str!("../presets/Random Hall/Pad Wash.preset"),
    include_str!("../presets/Random Hall/Still Hall.preset"),
    include_str!("../presets/Vintage Plate/Damped Plate.preset"),
    include_str!("../presets/Vintage Plate/Dark Steel.preset"),
    include_str!("../presets/Vintage Plate/Tape Echo Plate.preset"),
    include_str!("../presets/Vintage Plate/Wide Plate.preset"),
    include_str!("../presets/Ambience/Air.preset"),
    include_str!("../presets/Ambience/Dialogue Booth.preset"),
    include_str!("../presets/Ambience/Invisible Glue.preset"),
    include_str!("../presets/Ambience/Soundstage.preset"),
    include_str!("../presets/Chaos/Crushed Cavern.preset"),
    include_str!("../presets/Chaos/Feedback Garden.preset"),
    include_str!("../presets/Chaos/Gentle Unrest.preset"),
];

/// The presets, by space.
pub fn presets() -> &'static [Preset] {
    static ALL: LazyLock<Vec<Preset>> = LazyLock::new(|| FILES.iter().filter_map(|f| preset::parse(f).ok()).collect());
    &ALL
}

/// How long the output rings after the input stops, in seconds; none when it never ends: Infinite holds it, and Chaos
/// sustains itself.
pub fn tail_seconds(value: impl Fn(ParamId) -> f32) -> Option<f64> {
    /// Room for the pre-delays, the reversed early pattern and the last decibels.
    const MARGIN: f64 = 1.5;
    /// An echo counts until it is 60 dB down.
    const FLOOR: f64 = -std::f64::consts::LN_10 * 3.0;
    let mode = Mode::from_index(value(ParamId::Mode).round().max(0.0) as usize);
    let has = |id: ParamId| params::extras(mode).iter().any(|s| s.id == id);
    if has(ParamId::Infinite) && value(ParamId::Infinite) > 0.5 || mode == Mode::Chaos && value(ParamId::Chaos) > 0.0 {
        return None;
    }
    let decay = f64::from(value(ParamId::ReverbTime) * value(ParamId::BassRt).max(1.0));
    let echo = |time, back| {
        let back = f64::from(value(back)).min(0.95);
        if has(time) && back > 0.001 { f64::from(value(time)) * (FLOOR / back.ln()) } else { 0.0 }
    };
    let echoes = echo(ParamId::EchoLTime, ParamId::EchoLFb).max(echo(ParamId::EchoRTime, ParamId::EchoRFb));
    let reversed = mode == Mode::Room && value(ParamId::Reverse) > 0.5;
    let reverse = if reversed { f64::from(engine::REVERSE_SPAN * value(ParamId::RoomScale)) } else { 0.0 };
    Some(echoes + reverse + decay + MARGIN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_is_read() {
        assert_eq!(presets().len(), FILES.len());
        assert!(Mode::ALL.iter().all(|m| presets().iter().filter(|p| p.mode == *m).count() >= 3));
    }

    #[test]
    fn the_tail_is_as_long_as_the_settings_make_it() {
        let hall = preset::defaults(Mode::Hall);
        assert_eq!(tail_seconds(|id| hall[id.index()]).map(|t| (t * 10.0).round()), Some(31.0));
        let mut plate = preset::defaults(Mode::Plate);
        assert!(tail_seconds(|id| plate[id.index()]).is_some_and(|t| t > 3.1));
        plate[ParamId::Infinite.index()] = 1.0;
        assert_eq!(tail_seconds(|id| plate[id.index()]), None);
    }
}
