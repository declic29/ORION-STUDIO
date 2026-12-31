//! This Is The Voice: a whole vocal chain that holds the sound back by nothing, by <https://github.com/pehadavid/ThisIsTheVoice>
//! (MIT).

use super::{Guest, Preset};
use crate::params::{choice, lin, toggle};
use crate::{Category, ParamInfo, PluginInfo, Unit};

pub const ID: &str = "this_is_the_voice";

const NOTES: &[&str] = &[
    "1/32", "1/32T", "1/32D", "1/16", "1/16T", "1/16D", "1/8", "1/8T", "1/8D", "1/4", "1/4T", "1/4D", "1/2", "1/2T", "1/2D", "1/1", "1/1T", "1/1D",
    "2/1", "2/1T", "2/1D",
];

/// In the order `crates/guests/cpp/this-is-the-voice/engine/Parameters.hpp` has them.
pub static PARAMS: [ParamInfo; 32] = [
    toggle("global_bypass", "Bypass", false),
    toggle("hpf_enabled", "HPF", true),
    lin("input_gain_db", "Input", -24.0, 24.0, 0.0, Unit::Db),
    lin("output_gain_db", "Output", -24.0, 12.0, 0.0, Unit::Db),
    lin("compress_amount", "Compress", 0.0, 100.0, 70.0, Unit::Percent),
    toggle("tone_enabled", "Tone", true),
    lin("tone_body_db", "Tone Body", -15.0, 15.0, 0.0, Unit::Db),
    lin("tone_mid_db", "Tone Mid", -15.0, 15.0, 0.0, Unit::Db),
    lin("tone_presence_db", "Tone Presence", -15.0, 15.0, 0.0, Unit::Db),
    lin("tone_air_db", "Tone Air", -15.0, 15.0, 0.0, Unit::Db),
    toggle("color_enabled", "Color", true),
    lin("color_deess", "De-Ess", 0.0, 100.0, 0.0, Unit::Percent),
    lin("color_saturate", "Saturate", 0.0, 100.0, 0.0, Unit::Percent),
    lin("color_radio", "Radio", 0.0, 100.0, 0.0, Unit::Percent),
    lin("color_double", "Double", 0.0, 100.0, 0.0, Unit::Percent),
    lin("color_chorus", "Chorus", 0.0, 100.0, 0.0, Unit::Percent),
    toggle("echo_enabled", "Echo", true),
    lin("echo_send", "Echo Send", 0.0, 100.0, 0.0, Unit::Percent),
    lin("echo_repeats", "Echo Repeats", 0.0, 95.0, 25.0, Unit::Percent),
    lin("echo_lofi", "Echo Lo-Fi", 0.0, 100.0, 0.0, Unit::Percent),
    choice("echo_note", "Echo Note", NOTES, 9),
    toggle("echo_bounce", "Echo Bounce", false),
    toggle("space_enabled", "Space", true),
    toggle("space_room_enabled", "Room On", true),
    toggle("space_plate_enabled", "Plate On", true),
    toggle("space_hall_enabled", "Hall On", true),
    toggle("space_ambient_enabled", "Ambient On", true),
    lin("space_room", "Room", 0.0, 100.0, 0.0, Unit::Percent),
    lin("space_plate", "Plate", 0.0, 100.0, 0.0, Unit::Percent),
    lin("space_hall", "Hall", 0.0, 100.0, 0.0, Unit::Percent),
    lin("space_ambient", "Ambient", 0.0, 100.0, 0.0, Unit::Percent),
    choice("voice_register", "Voice Register", &["Male", "Neutral", "Female"], 1),
];

pub static INFO: PluginInfo = PluginInfo {
    id: ID,
    name: "This Is The Voice",
    short_name: "TheVoice",
    category: Category::Dynamics,
    params: &PARAMS,
    is_instrument: false,
    audiosuite: true,
};

/// None of them changes the input gain, the singer's register or the bypass.
pub static PRESETS: [Preset; 7] = [
    Preset { name: "Init", values: &[] },
    Preset {
        name: "Natural Voice",
        values: &[
            ("compress_amount", 45.0),
            ("tone_body_db", 1.0),
            ("tone_presence_db", 1.5),
            ("tone_air_db", 2.0),
            ("color_deess", 30.0),
            ("color_saturate", 10.0),
            ("space_room", 14.0),
            ("space_plate", 8.0),
            ("output_gain_db", 0.0),
        ],
    },
    Preset {
        name: "Dense Lead",
        values: &[
            ("compress_amount", 82.0),
            ("tone_body_db", 2.0),
            ("tone_mid_db", -1.5),
            ("tone_presence_db", 3.0),
            ("tone_air_db", 4.5),
            ("color_deess", 45.0),
            ("color_saturate", 30.0),
            ("color_double", 12.0),
            ("echo_send", 16.0),
            ("echo_repeats", 28.0),
            ("echo_note", 8.0),
            ("echo_lofi", 15.0),
            ("space_plate", 22.0),
            ("space_hall", 12.0),
            ("output_gain_db", 0.0),
        ],
    },
    Preset {
        name: "Wide Backing",
        values: &[
            ("compress_amount", 70.0),
            ("tone_body_db", -3.0),
            ("tone_mid_db", -1.0),
            ("tone_presence_db", 1.0),
            ("tone_air_db", 5.0),
            ("color_deess", 50.0),
            ("color_saturate", 10.0),
            ("color_double", 65.0),
            ("color_chorus", 30.0),
            ("echo_send", 10.0),
            ("echo_repeats", 20.0),
            ("space_room", 10.0),
            ("space_hall", 26.0),
            ("output_gain_db", 0.0),
        ],
    },
    Preset {
        name: "Spoken Word",
        values: &[
            ("compress_amount", 65.0),
            ("tone_body_db", 2.5),
            ("tone_mid_db", -1.0),
            ("tone_presence_db", 2.5),
            ("tone_air_db", 1.0),
            ("color_deess", 40.0),
            ("color_saturate", 8.0),
            ("space_room", 6.0),
            ("output_gain_db", 0.0),
        ],
    },
    Preset {
        name: "Ad-Lib",
        values: &[
            ("compress_amount", 75.0),
            ("tone_body_db", -4.0),
            ("tone_mid_db", 3.0),
            ("tone_presence_db", 2.0),
            ("color_deess", 35.0),
            ("color_saturate", 35.0),
            ("color_radio", 55.0),
            ("color_double", 20.0),
            ("echo_send", 35.0),
            ("echo_repeats", 45.0),
            ("echo_note", 6.0),
            ("echo_bounce", 1.0),
            ("echo_lofi", 40.0),
            ("space_plate", 20.0),
            ("space_ambient", 10.0),
            ("output_gain_db", 1.0),
        ],
    },
    Preset {
        name: "Ambience",
        values: &[
            ("compress_amount", 60.0),
            ("tone_presence_db", 1.0),
            ("tone_air_db", 4.0),
            ("color_deess", 35.0),
            ("color_double", 30.0),
            ("color_chorus", 40.0),
            ("echo_send", 30.0),
            ("echo_repeats", 60.0),
            ("echo_note", 11.0),
            ("echo_bounce", 1.0),
            ("echo_lofi", 20.0),
            ("space_hall", 30.0),
            ("space_ambient", 55.0),
            ("output_gain_db", -0.5),
        ],
    },
];

/// What its window can ask for.
pub const LISTEN: u32 = 1;
pub const CANCEL: u32 = 2;
/// The next change of the input gain is slow.
pub const SLOW: u32 = 3;
pub const CLEAR_CLIPS: u32 = 4;

pub(super) const GUEST: Guest = Guest { info: &INFO, kind: orion_guests::Kind::Voice, latency: &[], keyed: None };
