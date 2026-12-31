//! Space Verb: a reverb with nine spaces on one engine, by <https://github.com/MistaMin/Sp9ceVerb> (MIT, crate
//! `orion-space-verb`). The parameters are its own, all of them for every space: a space uses those it has.

use crate::params::{Params, choice, lin, log, param_plumbing, toggle};
use crate::util::{frames_in, sane_channels, sane_sr};
use crate::{Category, ParamInfo, Plugin, PluginInfo, Unit};
use orion_space_verb::view::visual::{F_MAX, F_MIN, NF};
use orion_space_verb::{Engine, Mode, ParamId, tail_seconds};
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};

pub use orion_space_verb as space;

pub const ID: &str = "space_verb";
pub const MODES: &[&str] = &["Room", "Hall", "Plate", "Chamber", "Concert Hall", "Random Hall", "Vintage Plate", "Ambience", "Chaos"];

/// In the order of [`ParamId::ALL`].
pub static PARAMS: [ParamInfo; ParamId::COUNT] = [
    choice("mode", "Mode", MODES, 1),
    lin("mix", "Mix", 0.0, 1.0, 0.25, Unit::None),
    lin("predelay", "Predelay", 0.0, 0.2, 0.015, Unit::Seconds),
    lin("diffusion", "Diffusion", 0.0, 1.0, 0.7, Unit::None),
    choice("shape", "Shape", &["1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12"], 6),
    log("reverb_time", "Verb Tail", 0.1, 20.0, 1.6, Unit::Seconds),
    log("bass_xover", "Bass Freq", 20.0, 2000.0, 250.0, Unit::Hz),
    lin("bass_rt", "Bass Decay", 0.1, 4.0, 1.0, Unit::None),
    log("hf_damp", "Rolloff", 500.0, 20000.0, 6000.0, Unit::Hz),
    lin("width", "Width", 0.0, 2.0, 1.0, Unit::None),
    lin("level", "Level", 0.0, 2.0, 1.0, Unit::None),
    choice("pattern", "Pattern", &["1", "2", "3", "4", "5", "6", "7", "8"], 3),
    toggle("reverse", "Reverse", false),
    toggle("randomize", "Randomize", false),
    lin("room_scale", "Room Scale", 0.25, 4.0, 1.0, Unit::None),
    lin("early_predelay", "Early Predelay", 0.0, 0.2, 0.0, Unit::Seconds),
    lin("tail_predelay", "Tail Predelay", 0.0, 0.2, 0.015, Unit::Seconds),
    lin("spin", "Spin", 0.0, 1.0, 0.3, Unit::None),
    lin("wander", "Wander", 0.0, 1.0, 0.2, Unit::None),
    lin("tap_slope", "Tap Slope", -1.0, 1.0, 0.0, Unit::None),
    lin("ref1_level", "Refl 1 Level", 0.0, 1.0, 0.8, Unit::None),
    lin("ref2_level", "Refl 2 Level", 0.0, 1.0, 0.6, Unit::None),
    lin("ref3_level", "Refl 3 Level", 0.0, 1.0, 0.45, Unit::None),
    lin("ref4_level", "Refl 4 Level", 0.0, 1.0, 0.3, Unit::None),
    lin("ref1_delay", "Refl 1 Delay", 0.0, 0.3, 0.018, Unit::Seconds),
    lin("ref2_delay", "Refl 2 Delay", 0.0, 0.3, 0.038, Unit::Seconds),
    lin("ref3_delay", "Refl 3 Delay", 0.0, 0.3, 0.062, Unit::Seconds),
    lin("ref4_delay", "Refl 4 Delay", 0.0, 0.3, 0.1, Unit::Seconds),
    lin("echo_l_time", "Echo Time L", 0.0, 1.2, 0.12, Unit::Seconds),
    lin("echo_r_time", "Echo Time R", 0.0, 1.2, 0.16, Unit::Seconds),
    lin("echo_l_feedback", "Echo Feedback L", 0.0, 0.95, 0.35, Unit::None),
    lin("echo_r_feedback", "Echo Feedback R", 0.0, 0.95, 0.3, Unit::None),
    toggle("infinite", "Infinite", false),
    toggle("chorus", "Chorus", true),
    choice("chorus_type", "Chorus Type", &["Slow", "Dual", "Fast"], 0),
    lin("chorus_depth", "Chorus Depth", 0.0, 1.0, 0.35, Unit::None),
    lin("definition", "Definition", 0.0, 1.0, 0.6, Unit::None),
    lin("ref_l_delay", "Refl L Delay", 0.0, 0.12, 0.012, Unit::Seconds),
    lin("ref_l_gain", "Refl L Gain", 0.0, 1.0, 0.9, Unit::None),
    choice("ref_l_mode", "Refl L Taps", &["1", "2", "3"], 1),
    toggle("ref_l_polarity", "Refl L Polarity", false),
    lin("ref_r_delay", "Refl R Delay", 0.0, 0.12, 0.017, Unit::Seconds),
    lin("ref_r_gain", "Refl R Gain", 0.0, 1.0, 0.9, Unit::None),
    choice("ref_r_mode", "Refl R Taps", &["1", "2", "3"], 1),
    toggle("ref_r_polarity", "Refl R Polarity", false),
    lin("amb_size", "Size", 0.5, 5.0, 1.0, Unit::None),
    lin("amb_tone", "Tone", 0.0, 1.0, 0.5, Unit::None),
    lin("amb_character", "Character", 0.0, 1.0, 0.5, Unit::None),
    lin("chaos", "Chaos", 0.0, 1.0, 0.0, Unit::None),
    lin("chaos_drive", "Drive", 0.0, 1.0, 0.5, Unit::None),
    lin("chaos_gain", "Instability", 0.0, 1.15, 1.0, Unit::None),
    lin("chaos_shift", "Pitch Drift", -1.0, 1.0, 0.5, Unit::None),
    lin("chaos_scramble", "Scramble", 0.0, 1.0, 0.3, Unit::None),
    choice("chaos_nonlin", "Nonlinearity", &["Soft", "Fold", "Quant.", "Decimate"], 0),
];

pub static INFO: PluginInfo = PluginInfo {
    id: ID,
    name: "Space Verb",
    short_name: "SpaceVerb",
    category: Category::Reverb,
    params: &PARAMS,
    is_instrument: false,
    audiosuite: true,
};

/// Samples kept for the window's picture of the sound.
const HEARD: usize = 2048;

/// One playing instance as its window sees it.
pub struct Live {
    track: AtomicU64,
    slot: AtomicUsize,
    rate: AtomicU32,
    /// The loudest sample of each side since the window last looked.
    peak: [AtomicU32; 2],
    heard: Box<[AtomicU32]>,
    written: AtomicUsize,
}

static PLAYING: Mutex<Vec<Weak<Live>>> = Mutex::new(Vec::new());

/// The one playing in a slot of a track, if one is.
pub fn live(track: u64, slot: usize) -> Option<Arc<Live>> {
    let all = PLAYING.lock().unwrap_or_else(PoisonError::into_inner);
    let here = |l: &Arc<Live>| l.track.load(Ordering::Relaxed) == track && l.slot.load(Ordering::Relaxed) == slot;
    all.iter().rev().filter_map(Weak::upgrade).find(here)
}

impl Live {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            track: AtomicU64::new(u64::MAX),
            slot: AtomicUsize::new(usize::MAX),
            rate: AtomicU32::new(48_000f32.to_bits()),
            peak: [AtomicU32::new(0), AtomicU32::new(0)],
            heard: (0..HEARD).map(|_| AtomicU32::new(0)).collect(),
            written: AtomicUsize::new(0),
        })
    }

    fn register(self: &Arc<Self>) {
        let mut all = PLAYING.lock().unwrap_or_else(PoisonError::into_inner);
        all.retain(|l| l.strong_count() > 0);
        if !all.iter().any(|l| std::ptr::eq(l.as_ptr(), Arc::as_ptr(self))) {
            all.push(Arc::downgrade(self));
        }
    }

    /// The loudest sample of each side since this was last asked, in dB.
    pub fn take_peaks(&self) -> [f32; 2] {
        [0, 1].map(|i: usize| crate::gain_to_db(f32::from_bits(self.peak[i].swap(0, Ordering::Relaxed))))
    }

    /// How loud what came out last is at each of the picture's frequencies, in dB, the high ones raised by 3 dB an octave.
    pub fn spectrum(&self) -> [f32; NF] {
        let at = self.written.load(Ordering::Relaxed);
        let heard: Vec<f32> = (0..HEARD).map(|i| f32::from_bits(self.heard[(at + i) % HEARD].load(Ordering::Relaxed))).collect();
        let bins = crate::spectrum::magnitude_db(&heard, HEARD);
        let per_hz = HEARD as f32 / f32::from_bits(self.rate.load(Ordering::Relaxed)).max(1.0);
        let hz = |i: f32| F_MIN * (F_MAX / F_MIN).powf(i / (NF - 1) as f32);
        std::array::from_fn(|i| {
            let (from, to) = (hz(i as f32 - 0.5) * per_hz, hz(i as f32 + 0.5) * per_hz);
            let bin = |b: f32| bins.get(b as usize).copied().unwrap_or(crate::MIN_DB);
            let db = if to - from < 1.0 {
                // Between two bins.
                let b = hz(i as f32) * per_hz;
                bin(b) + (bin(b + 1.0) - bin(b)) * b.fract()
            } else {
                (from as usize..=to as usize).map(|b| bin(b as f32)).fold(crate::MIN_DB, f32::max)
            };
            db + 3.0 * (hz(i as f32) / 1000.0).log2()
        })
    }

    fn put(&self, left: &[f32], right: &[f32]) {
        for (peak, side) in self.peak.iter().zip([left, right]) {
            let now = side.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            if now > f32::from_bits(peak.load(Ordering::Relaxed)) {
                peak.store(now.to_bits(), Ordering::Relaxed);
            }
        }
        let mut at = self.written.load(Ordering::Relaxed);
        for (l, r) in left.iter().zip(right) {
            self.heard[at % HEARD].store((0.5 * (l + r)).to_bits(), Ordering::Relaxed);
            at = (at + 1) % HEARD;
        }
        self.written.store(at, Ordering::Relaxed);
    }
}

/// The engine of one pair of channels, and what it reads and writes beside them.
struct Pair {
    engine: Engine,
    left: Vec<f32>,
    right: Vec<f32>,
    out: Vec<f32>,
}

pub struct SpaceVerb {
    p: Params,
    pairs: Vec<Pair>,
    channels: usize,
    rate: f32,
    offline: bool,
    live: Arc<Live>,
}

impl Default for SpaceVerb {
    fn default() -> Self {
        Self::new()
    }
}

impl SpaceVerb {
    pub fn new() -> Self {
        Self { p: Params::new(&PARAMS), pairs: Vec::new(), channels: 0, rate: 48_000.0, offline: false, live: Live::new() }
    }

    fn update(&mut self) {
        for pair in &mut self.pairs {
            for (id, v) in ParamId::ALL.into_iter().zip(self.p.all()) {
                pair.engine.set_param(id, *v);
            }
        }
    }
}

/// Not a number, or too small for one: silence.
fn sound(v: f32) -> f32 {
    if v.is_normal() { v } else { 0.0 }
}

impl Pair {
    fn process(&mut self, io: &mut [Vec<f32>], from: usize, n: usize) {
        let (left, right, out) = (&mut self.left[..n], &mut self.right[..n], &mut self.out[..n]);
        match io {
            [l, r] => {
                let (l, r) = (&mut l[from..from + n], &mut r[from..from + n]);
                left.copy_from_slice(l);
                right.copy_from_slice(r);
                self.engine.process(left, right, l, r);
                l.iter_mut().chain(r).for_each(|v| *v = sound(*v));
            }
            [m] => {
                let m = &mut m[from..from + n];
                left.copy_from_slice(m);
                self.engine.process(left, left, m, out);
                m.iter_mut().zip(out).for_each(|(v, r)| *v = sound(0.5 * (*v + *r)));
            }
            _ => {}
        }
    }
}

impl Plugin for SpaceVerb {
    param_plumbing!(INFO);

    fn set_offline(&mut self, offline: bool) {
        self.offline = offline;
    }

    fn set_place(&mut self, track: u64, slot: usize) {
        self.live.track.store(track, Ordering::Relaxed);
        self.live.slot.store(slot, Ordering::Relaxed);
    }

    fn prepare(&mut self, sample_rate: f32, max_block: usize, channels: usize) {
        self.rate = sane_sr(sample_rate);
        self.channels = sane_channels(channels);
        let block = max_block.max(1);
        let mode = Mode::from_index(self.p.choice(0));
        let empty = || Pair { engine: Engine::new(mode), left: vec![0.0; block], right: vec![0.0; block], out: vec![0.0; block] };
        self.pairs = (0..self.channels.div_ceil(2)).map(|_| empty()).collect();
        // Set before it is made ready, so that it starts as it is set.
        self.update();
        for pair in &mut self.pairs {
            pair.engine.activate(self.rate);
        }
        self.live.rate.store(self.rate.to_bits(), Ordering::Relaxed);
        if !self.offline {
            self.live.register();
        }
    }

    fn reset(&mut self) {
        self.pairs.iter_mut().for_each(|p| p.engine.reset());
    }

    fn process(&mut self, io: &mut [Vec<f32>], frames: usize) {
        let ch = self.channels.min(io.len());
        let frames = frames_in(io, frames, ch);
        for (io, pair) in io[..ch].chunks_mut(2).zip(&mut self.pairs) {
            let block = pair.left.len();
            for from in (0..frames).step_by(block) {
                pair.process(io, from, block.min(frames - from));
            }
        }
        if let (false, Some(left)) = (self.offline, io.first()) {
            let right = io[..ch].get(1).unwrap_or(left);
            self.live.put(&left[..frames], &right[..frames]);
        }
    }

    fn tail_samples(&self) -> usize {
        /// For a sound that is held for ever.
        const HELD: f64 = 10.0;
        let seconds = tail_seconds(|id| self.p.v(id.index())).unwrap_or(HELD);
        (seconds * f64::from(self.rate)) as usize
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use orion_space_verb::params::{range, specs};

    #[test]
    fn the_parameters_are_the_engines() {
        for (id, p) in ParamId::ALL.into_iter().zip(&PARAMS) {
            assert_eq!((p.min, p.max), range(id), "{}", p.id);
            let spec = Mode::ALL.iter().find_map(|m| specs(*m).find(|s| s.id == id)).unwrap();
            assert_eq!((p.default, p.choices.len() as u32), (spec.default, if spec.steps > 2 { spec.steps } else { 0 }), "{}", p.id);
        }
        assert_eq!(MODES.len(), Mode::COUNT);
    }

    #[test]
    fn it_rings_after_the_sound_and_its_window_sees_it() {
        for channels in [1, 2, 6] {
            let mut p = SpaceVerb::new();
            p.set_place(7, channels);
            p.prepare(48_000.0, 256, channels);
            p.set_param("mix", 1.0);
            let mut io = vec![vec![0.0; 1000]; channels];
            io.iter_mut().for_each(|c| c[0] = 1.0);
            p.process(&mut io, 1000);
            let mut loud = 0.0f32;
            for _ in 0..20 {
                io.iter_mut().for_each(|c| c.fill(0.0));
                p.process(&mut io, 1000);
                loud = io.iter().map(|c| c.iter().fold(0.0f32, |m, v| m.max(v.abs()))).fold(1.0, f32::min);
            }
            assert!(loud > 1e-5, "every one of {channels} channels rings: {loud}");
            let seen = live(7, channels).unwrap();
            assert!(seen.take_peaks()[0] > -80.0 && seen.take_peaks()[0] < -140.0);
            assert!(seen.spectrum().iter().any(|v| *v > -100.0));
        }
        assert!(live(8, 2).is_none());
    }

    #[test]
    fn a_held_sound_has_a_tail_that_ends() {
        let mut p = SpaceVerb::new();
        p.prepare(48_000.0, 512, 2);
        assert!((140_000..160_000).contains(&p.tail_samples()));
        p.set_param("mode", 2.0);
        p.set_param("infinite", 1.0);
        assert_eq!(p.tail_samples(), 480_000);
    }
}
