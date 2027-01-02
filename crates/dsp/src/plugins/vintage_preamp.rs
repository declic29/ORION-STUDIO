//! ORION Vintage Preamp, the preamp of a mixer strip: the circuits of NOVA and ASTRIA, by the engine of
//! <https://github.com/declic29/Nova-Astria-AMP-Modeler> (AGPL-3.0, crate `orion-vintage-preamp`). The parameters and the
//! presets are the plug-in's. Its bypass is the insert's.

use super::guests::Preset;
use super::live::Live;
use crate::params::{Params, choice, lin, param_plumbing, toggle};
use crate::util::{frames_in, sane_channels, sane_sr};
use crate::{Category, ParamInfo, Plugin, PluginInfo, Taper, Unit};
use std::sync::Arc;

pub const ID: &str = "vintage_preamp";
pub const MODELS: &[&str] = &["NOVA", "ASTRIA"];

/// The load at even steps of its knob, as the plug-in has it: finer where it is low, with 1200 ohms half way.
static LOAD: [f32; 33] = [
    150.0, 150.14, 151.27, 154.71, 161.93, 174.53, 194.2, 222.72, 261.93, 313.74, 380.11, 463.06, 564.64, 686.96, 832.17, 1002.44, 1200.0, 1427.1,
    1686.03, 1979.09, 2308.65, 2677.08, 3086.77, 3540.16, 4039.71, 4587.89, 5187.21, 5840.18, 6549.38, 7317.35, 8146.7, 9040.04, 10_000.0,
];

pub static PARAMS: [ParamInfo; 12] = [
    choice("model", "Model", MODELS, 0),
    lin("input", "Input Gain", -24.0, 24.0, 0.0, Unit::Db),
    lin("drive", "Preamp Drive", 0.0, 30.0, 0.0, Unit::Db),
    lin("output", "Output", -60.0, 0.0, 0.0, Unit::Db),
    lin("mix", "Mix", 0.0, 1.0, 1.0, Unit::None),
    choice("impedance", "Input Impedance", &["Standard", "Other Wiring"], 0),
    ParamInfo { taper: Taper::Curve(&LOAD), ..lin("load", "Output Load", 150.0, 10_000.0, 600.0, Unit::None) },
    toggle("transformer", "Transformers", true),
    toggle("analog", "Analog Noise", false),
    toggle("phase", "Phase", false),
    toggle("autolevel", "Auto Level", true),
    // Another rate to work at is another circuit: not something to draw a curve of.
    ParamInfo { automatable: false, ..choice("oversampling", "Oversampling", &["1x", "2x", "4x", "8x"], 2) },
];

pub static INFO: PluginInfo = PluginInfo {
    id: ID,
    name: "ORION Vintage Preamp",
    short_name: "Preamp",
    category: Category::Harmonic,
    params: &PARAMS,
    is_instrument: false,
    audiosuite: true,
};

/// What a preset leaves as it is: how it is listened to, not how it sounds.
pub const KEPT: &[&str] = &["oversampling", "autolevel"];

pub static PRESETS: [Preset; 9] = [
    Preset { name: "NOVA - Nominal", values: &[] },
    Preset { name: "NOVA - Moderate Drive", values: &[("drive", 15.0)] },
    Preset { name: "NOVA - Saturation", values: &[("drive", 28.0)] },
    Preset { name: "NOVA - Parallel", values: &[("drive", 30.0), ("input", 4.0), ("mix", 0.35)] },
    Preset { name: "ASTRIA - Nominal", values: &[("model", 1.0)] },
    Preset { name: "ASTRIA - Moderate Drive", values: &[("model", 1.0), ("drive", 20.0)] },
    Preset { name: "ASTRIA - Clipping", values: &[("model", 1.0), ("drive", 30.0), ("input", 2.0)] },
    Preset { name: "ASTRIA - Parallel Drums", values: &[("model", 1.0), ("drive", 30.0), ("input", 6.0), ("mix", 0.3)] },
    Preset { name: "Comparison - No Transformers", values: &[("drive", 15.0), ("transformer", 0.0)] },
];

/// What [`Live::value`] has of it: how loud it is before and after, as a VU meter sees it (the mean of the rectified sound
/// over 15 ms), and a count that goes on while it plays.
pub const METER_IN: usize = 0;
pub const METER_OUT: usize = 1;
pub const METER_BEAT: usize = 2;

/// Where the count starts again, so that a session's numbers hold it exactly.
const BEATS: u32 = 1 << 20;

pub struct VintagePreamp {
    p: Params,
    /// One for each pair of channels.
    #[cfg(not(target_arch = "wasm32"))]
    units: Vec<orion_vintage_preamp::Preamp>,
    channels: usize,
    rate: f32,
    offline: bool,
    /// Nothing has gone through it since it was made ready.
    unheard: bool,
    /// It was set since.
    changed: bool,
    meters: [f32; 2],
    beat: u32,
    live: Arc<Live>,
}

impl Default for VintagePreamp {
    fn default() -> Self {
        Self::new()
    }
}

impl VintagePreamp {
    pub fn new() -> Self {
        Self {
            p: Params::new(&PARAMS),
            #[cfg(not(target_arch = "wasm32"))]
            units: Vec::new(),
            channels: 0,
            rate: 48_000.0,
            offline: false,
            unheard: true,
            changed: false,
            meters: [0.0; 2],
            beat: 0,
            live: Live::new(ID),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn settings(&self) -> orion_vintage_preamp::Settings {
        let v = |id: &str| f64::from(self.p.get(id).unwrap_or(0.0));
        let on = |id: &str| i32::from(v(id) >= 0.5);
        orion_vintage_preamp::Settings {
            input_db: v("input"),
            drive_db: v("drive"),
            output_db: v("output"),
            load_ohms: v("load"),
            mix: v("mix"),
            astria: on("model"),
            other_wiring: on("impedance"),
            transformers: on("transformer"),
            oversampling: 1 << (v("oversampling") as i32).clamp(0, 3),
            noise: on("analog"),
            inverted: on("phase"),
            auto_level: on("autolevel"),
        }
    }

    fn update(&mut self) {
        self.changed = true;
        #[cfg(not(target_arch = "wasm32"))]
        {
            let settings = self.settings();
            self.units.iter_mut().for_each(|u| u.set(&settings));
        }
    }

    /// Makes the units ready as they are set now.
    fn make_ready(&mut self) {
        (self.unheard, self.changed) = (true, false);
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (settings, rate, offline) = (self.settings(), f64::from(self.rate), self.offline);
            self.units.retain_mut(|u| u.prepare(rate, &settings, offline));
        }
    }

    /// The mean of the rectified sound in the first two channels, smoothed over 15 ms.
    fn measure(&mut self, which: usize, io: &[Vec<f32>], frames: usize) {
        let heard = &io[..self.channels.min(io.len()).min(2)];
        let all = (heard.len() * frames) as f32;
        if all > 0.0 {
            let mean = heard.iter().flat_map(|c| &c[..frames]).map(|x| x.abs()).sum::<f32>() / all;
            let k = 1.0 - (-(frames as f32) / (0.015 * self.rate)).exp();
            let now = self.meters[which] + k * (mean - self.meters[which]);
            self.meters[which] = if now.is_finite() { now } else { 0.0 };
        }
    }
}

impl Plugin for VintagePreamp {
    param_plumbing!(INFO);

    fn set_offline(&mut self, offline: bool) {
        self.offline = offline;
    }

    fn set_place(&mut self, track: u64, slot: usize) {
        self.live.set_place(track, slot);
    }

    /// The same whatever it is set to.
    #[cfg(not(target_arch = "wasm32"))]
    fn latency(&self) -> usize {
        self.units.first().map_or(0, orion_vintage_preamp::Preamp::latency)
    }

    fn prepare(&mut self, sample_rate: f32, _max_block: usize, channels: usize) {
        self.channels = sane_channels(channels);
        self.rate = sane_sr(sample_rate);
        #[cfg(not(target_arch = "wasm32"))]
        {
            let pairs = self.channels.div_ceil(2);
            self.units.truncate(pairs);
            while self.units.len() < pairs {
                let Some(unit) = orion_vintage_preamp::Preamp::new() else { break };
                self.units.push(unit);
            }
        }
        self.make_ready();
        if !self.offline {
            self.live.set_rate(self.rate);
            self.live.register();
        }
    }

    fn reset(&mut self) {
        self.meters = [0.0; 2];
        #[cfg(not(target_arch = "wasm32"))]
        self.units.iter_mut().for_each(orion_vintage_preamp::Preamp::reset);
    }

    fn process(&mut self, io: &mut [Vec<f32>], frames: usize) {
        let ch = self.channels.min(io.len());
        let frames = frames_in(io, frames, ch);
        if frames == 0 || ch == 0 {
            return;
        }
        if self.offline && self.unheard && self.changed {
            // A render starts as it is set, without gliding there.
            self.make_ready();
        }
        self.unheard = false;
        self.measure(0, io, frames);
        #[cfg(not(target_arch = "wasm32"))]
        for (pair, unit) in io[..ch].chunks_mut(2).zip(&mut self.units) {
            match pair {
                [l, r] => unit.process(&mut l[..frames], Some(&mut r[..frames])),
                [l] => unit.process(&mut l[..frames], None),
                _ => {}
            }
        }
        self.measure(1, io, frames);
        if !self.offline {
            self.beat = (self.beat + 1) % BEATS;
            self.live.put_values(&[self.meters[0], self.meters[1], self.beat as f32]);
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
