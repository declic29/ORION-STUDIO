//! Tube Channel: a tube microphone preamplifier, an optical compressor, a four-band equalizer and an output stage, by
//! <https://github.com/MistaMin/TubeChannel> (MIT). Its controls go from 0 to 1, as its knobs turn; [`shown`] says what they stand for.

use super::{Guest, Preset};
use crate::params::{choice, lin, toggle};
use crate::{Category, ParamInfo, PluginInfo, Unit};

pub const ID: &str = "tube_channel";

/// In the order `crates/guests/cpp/tube.cpp` has them.
pub static PARAMS: [ParamInfo; 48] = [
    toggle("instrument", "Instrument input", false),
    lin("gain", "Gain", 0.0, 1.0, 0.0, Unit::None),
    toggle("gain20", "Gain +20 dB", false),
    lin("impedance", "Impedance", 0.0, 1.0, 0.4, Unit::None),
    toggle("phantom", "Phantom 48V", false),
    toggle("invert", "Invert", false),
    lin("lowcut", "Low cut", 0.0, 1.0, 0.0, Unit::None),
    toggle("platehigh", "Plate voltage high", true),
    lin("preout", "Preamp output", 0.0, 1.0, 1.0, Unit::None),
    toggle("comp", "Compressor on", true),
    lin("threshold", "Threshold", 0.0, 1.0, 0.25, Unit::None),
    lin("ratio", "Ratio", 0.0, 1.0, 0.3, Unit::None),
    lin("attack", "Attack", 0.0, 1.0, 0.5, Unit::None),
    lin("release", "Release", 0.0, 1.0, 0.5, Unit::None),
    toggle("autodetect", "Detect auto", false),
    lin("compout", "Comp output", 0.0, 1.0, 0.88, Unit::None),
    toggle("extsc", "External sidechain", false),
    toggle("ratiolimit", "Brickwall limiter", false),
    toggle("eq", "EQ on", true),
    lin("low", "Low", 0.0, 1.0, 0.5, Unit::None),
    toggle("loshift", "Low shift 40 Hz", true),
    lin("high", "High", 0.0, 1.0, 0.5, Unit::None),
    toggle("hishift", "High shift 6 kHz", false),
    lin("lmlevel", "Lo-Mid level", 0.0, 1.0, 0.5, Unit::None),
    lin("lmfreq", "Lo-Mid freq", 0.0, 1.0, 0.5, Unit::None),
    toggle("lmx10", "Lo-Mid x10", false),
    toggle("lmnarrow", "Lo-Mid narrow", true),
    lin("hmlevel", "Hi-Mid level", 0.0, 1.0, 0.5, Unit::None),
    lin("hmfreq", "Hi-Mid freq", 0.0, 1.0, 0.5, Unit::None),
    toggle("hmx10", "Hi-Mid x10", false),
    toggle("hmnarrow", "Hi-Mid narrow", true),
    lin("master", "Master", 0.0, 1.0, 0.8, Unit::None),
    toggle("outlevel", "Output +4 dBu", true),
    lin("inputtrim", "Input trim", -24.0, 24.0, 0.0, Unit::Db),
    lin("outputtrim", "Output trim", -24.0, 24.0, 0.0, Unit::Db),
    choice("alignment", "0 VU level", &["-14 dBFS", "-16 dBFS", "-18 dBFS", "-20 dBFS", "-22 dBFS"], 2),
    lin("micz", "Mic source impedance", 50.0, 600.0, 150.0, Unit::None),
    lin("instz", "Instrument source impedance", 1000.0, 100_000.0, 10_000.0, Unit::None),
    toggle("stereolink", "Stereo link", true),
    choice("mains", "Mains frequency", &["60 Hz", "50 Hz"], 1),
    lin("mainsvolts", "Mains voltage", 0.85, 1.1, 1.0, Unit::None),
    toggle("tolerances", "Component tolerances", true),
    lin("seed", "Unit seed", 0.0, 99.0, 1.0, Unit::None),
    toggle("noise", "Circuit noise", true),
    toggle("psumodel", "Power supply model", false),
    choice("oversampling", "Oversampling", &["1x", "2x", "4x", "8x"], 0),
    toggle("autogain", "Autogain", false),
    toggle("delta", "Delta", false),
];

pub static INFO: PluginInfo = PluginInfo {
    id: ID,
    name: "Tube Channel",
    short_name: "TubeChan",
    category: Category::Dynamics,
    params: &PARAMS,
    is_instrument: false,
    audiosuite: true,
};

pub static PRESETS: [Preset; 6] = [
    Preset { name: "Init", values: &[] },
    Preset {
        name: "Vocal, warm and close",
        values: &[
            ("gain", 0.3),
            ("lowcut", 0.35),
            ("platehigh", 0.0),
            ("threshold", 0.22),
            ("ratio", 0.35),
            ("attack", 0.55),
            ("release", 0.55),
            ("high", 0.62),
            ("hmlevel", 0.58),
            ("hmfreq", 0.55),
            ("lmlevel", 0.46),
            ("lmfreq", 0.4),
        ],
    },
    Preset {
        name: "Bass guitar, DI",
        values: &[
            ("instrument", 1.0),
            ("gain", 0.25),
            ("lowcut", 0.1),
            ("threshold", 0.2),
            ("ratio", 0.5),
            ("attack", 0.6),
            ("release", 0.45),
            ("low", 0.58),
            ("lmlevel", 0.55),
            ("lmfreq", 0.5),
            ("hmlevel", 0.55),
            ("hmfreq", 0.4),
            ("hmx10", 0.0),
        ],
    },
    Preset {
        name: "Drum bus, glue",
        values: &[
            ("gain", 0.1),
            ("threshold", 0.18),
            ("ratio", 0.22),
            ("attack", 0.7),
            ("release", 0.35),
            ("autodetect", 1.0),
            ("low", 0.56),
            ("high", 0.58),
        ],
    },
    Preset { name: "Tube drive, plate low", values: &[("gain", 0.4), ("gain20", 1.0), ("platehigh", 0.0), ("preout", 0.5), ("comp", 0.0)] },
    Preset { name: "Limiter, infinity", values: &[("gain", 0.2), ("threshold", 0.3), ("ratio", 1.0), ("attack", 0.15), ("release", 0.4)] },
];

pub(super) const GUEST: Guest = Guest { info: &INFO, kind: orion_guests::Kind::TubeChannel, latency: &[], keyed: Some("extsc") };
