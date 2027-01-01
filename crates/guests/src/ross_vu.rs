//! The measurement of ROSS VU, <https://github.com/RickRossati/ross-vu>, revision 12767691867c667f9177cd3d4d303f2ffeed6d09,
//! copyright (C) 2026 Ricardo Rossati (Mister RickRoss), GPL-3.0-or-later: a needle with the movement of a real VU meter
//! (average rectification and a second-order system that gets 99 % of the way in 300 ms, going about 1 % over), and a lamp
//! and a reading for the true peak, from 4× oversampling. Written in Rust from `RossVUPlugin.cpp`.

use std::f64::consts::{PI, TAU};

/// The levels 0 VU can stand for, dBFS.
pub const CALIBRATIONS: [f32; 7] = [-20.0, -18.0, -16.0, -14.0, -12.0, -10.0, -8.0];
/// The true peaks the lamp can light from, dBTP.
pub const PEAKS: [f32; 6] = [-12.0, -9.0, -6.0, -3.0, -1.0, -0.1];
/// What the needle can show: `MODES[4]` has one for each side.
pub const MODES: [&str; 5] = ["L+R", "Left", "Right", "Side", "L | R"];

/// The mean of a rectified sine is 0.9003 of its RMS. With the inverse, a sine at the reference level stands at 0 VU.
const SINE_FORM: f32 = 1.110_721;
/// About 1 % over.
const ZETA: f32 = 0.826;
/// For 99 % in 300 ms.
const OMEGA: f32 = 14.0;
const PHASES: usize = 4;
const TAPS: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// In [`CALIBRATIONS`].
    pub calibration: usize,
    /// 0 to 1: 600 ms, 300 ms in the middle, 100 ms.
    pub response: f32,
    /// In [`MODES`].
    pub mode: usize,
    /// In [`PEAKS`].
    pub peak: usize,
    /// dB, ahead of all that is measured.
    pub input: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { calibration: 1, response: 0.5, mode: 0, peak: 2, input: 0.0 }
    }
}

impl Settings {
    /// How long the needle takes, seconds.
    pub fn seconds(&self) -> f32 {
        let k = self.response.clamp(0.0, 1.0);
        if k <= 0.5 { 0.6 - 0.6 * k } else { 0.3 - 0.4 * (k - 0.5) }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    /// How far the needles are, 1 at 0 VU: the same twice unless the mode has one for each side.
    pub needles: [f32; 2],
    /// dBTP, held for a moment before it falls.
    pub true_peak: f32,
    pub lamp: bool,
}

impl Default for Reading {
    fn default() -> Self {
        Reading { needles: [0.0; 2], true_peak: -90.0, lamp: false }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Movement {
    at: f32,
    speed: f32,
}

impl Movement {
    fn tick(&mut self, drive: f32, omega: f32, dt: f32) {
        self.speed += (omega * omega * (drive - self.at) - 2.0 * ZETA * omega * self.speed) * dt;
        self.at += self.speed * dt;
        if self.at < 0.0 {
            self.at = 0.0;
            self.speed = self.speed.max(0.0);
        }
        self.at = self.at.min(2.5);
    }
}

#[derive(Debug, Clone)]
pub struct RossVu {
    rate: f32,
    settings: Settings,
    needles: [Movement; 2],
    gain: f32,
    coefficients: [[f32; TAPS]; PHASES],
    past: [[f32; TAPS]; 2],
    next: usize,
    peak: f32,
    peak_hold: u32,
    lamp_hold: u32,
}

impl RossVu {
    pub fn new(rate: f32) -> Self {
        RossVu {
            rate: rate.max(1.0),
            settings: Settings::default(),
            needles: [Movement::default(); 2],
            gain: 1.0,
            coefficients: coefficients(),
            past: [[0.0; TAPS]; 2],
            next: 0,
            peak: 0.0,
            peak_hold: 0,
            lamp_hold: 0,
        }
    }

    pub fn set(&mut self, settings: Settings) {
        self.settings = settings;
    }

    /// Measures `frames` samples of what `sample` gives, left and right. Never allocates.
    pub fn process(&mut self, frames: usize, sample: impl Fn(usize) -> [f32; 2]) {
        let s = self.settings;
        let dt = 1.0 / self.rate;
        let omega = OMEGA * (0.3 / s.seconds().max(0.05));
        let of = |list: &[f32], i: usize| list.get(i).or(list.last()).map_or(1.0, |db| 10f32.powf(db * 0.05));
        let scale = SINE_FORM / of(&CALIBRATIONS, s.calibration);
        let lights = of(&PEAKS, s.peak);
        let wanted = 10f32.powf(s.input * 0.05);
        let smooth = 1.0 - (-dt / 0.02).exp();
        let fall = (-dt * 2.303 * 1.5).exp();
        for i in 0..frames {
            self.gain += (wanted - self.gain) * smooth;
            let [l, r] = sample(i).map(|x| if x.is_finite() { x * self.gain } else { 0.0 });
            let seen = match s.mode {
                1 => [l, l],
                2 => [r, r],
                3 => [(l - r) * 0.5; 2],
                4 => [l, r],
                _ => [(l + r) * 0.5; 2],
            };
            for (needle, x) in self.needles.iter_mut().zip(seen) {
                needle.tick(x.abs() * scale, omega, dt);
            }
            let peak = self.true_peak([l, r]);
            if peak > self.peak {
                self.peak = peak;
                self.peak_hold = (self.rate * 1.5) as u32;
            } else if self.peak_hold > 0 {
                self.peak_hold -= 1;
            } else {
                self.peak *= fall;
            }
            self.lamp_hold = if peak >= lights { (self.rate * 0.4) as u32 } else { self.lamp_hold.saturating_sub(1) };
        }
        if self.needles.iter().any(|n| n.speed.abs() < 1e-9 && n.at < 1e-9) {
            // At rest: nothing is left to grow too small for the processor to like.
            self.needles.iter_mut().filter(|n| n.speed.abs() < 1e-9 && n.at < 1e-9).for_each(|n| *n = Movement::default());
        }
    }

    pub fn reading(&self) -> Reading {
        Reading { needles: self.needles.map(|n| n.at), true_peak: 20.0 * self.peak.max(3.2e-5).log10(), lamp: self.lamp_hold > 0 }
    }

    /// The highest of the newest samples and of those between them.
    fn true_peak(&mut self, now: [f32; 2]) -> f32 {
        let mut peak = 0f32;
        for (past, x) in self.past.iter_mut().zip(now) {
            if let Some(slot) = past.get_mut(self.next) {
                *slot = x;
            }
            peak = peak.max(x.abs());
            let (newer, older) = past.split_at((self.next + 1).min(TAPS));
            for phase in &self.coefficients {
                let between: f32 = phase.iter().zip(newer.iter().rev().chain(older.iter().rev())).map(|(c, x)| c * x).sum();
                peak = peak.max(between.abs());
            }
        }
        self.next = (self.next + 1) % TAPS;
        peak
    }
}

/// A sinc under a Blackman-Harris window, each phase brought to a sum of 1.
fn coefficients() -> [[f32; TAPS]; PHASES] {
    let n = PHASES * TAPS;
    let middle = (n - 1) as f64 * 0.5;
    std::array::from_fn(|p| {
        let raw: [f64; TAPS] = std::array::from_fn(|k| {
            let i = (k * PHASES + p) as f64;
            let t = (i - middle) / PHASES as f64;
            let sinc = if t.abs() < 1e-9 { 1.0 } else { (PI * t).sin() / (PI * t) };
            let u = TAU * i / (n - 1) as f64;
            sinc * (0.35875 - 0.48829 * u.cos() + 0.14128 * (2.0 * u).cos() - 0.01168 * (3.0 * u).cos())
        });
        let sum: f64 = raw.iter().sum();
        raw.map(|c| if sum.abs() > 1e-9 { (c / sum) as f32 } else { c as f32 })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(db: f32, rate: f32, hz: f32) -> impl Fn(usize) -> [f32; 2] {
        let peak = 10f32.powf(db / 20.0) * std::f32::consts::SQRT_2;
        move |i| [peak * (std::f32::consts::TAU * hz * i as f32 / rate).sin(); 2]
    }

    fn vu(needle: f32) -> f32 {
        20.0 * needle.max(1e-6).log10()
    }

    #[test]
    fn it_reads_and_moves_as_the_standard_has_it() {
        for rate in [44_100.0, 48_000.0, 96_000.0] {
            let mut m = RossVu::new(rate);
            let tone = sine(-18.0, rate, 1000.0);
            let (mut reached, mut most) = (None, 0f32);
            let step = (rate / 1000.0) as usize;
            for ms in 0..2000 {
                m.process(step, |i| tone(ms * step + i));
                let at = m.reading().needles[0];
                most = most.max(at);
                if at >= 0.99 && reached.is_none() {
                    reached = Some(ms);
                }
            }
            assert!(reached.is_some_and(|ms| (285..=315).contains(&ms)), "{rate}: 99 % in {reached:?} ms");
            assert!((1.005..1.016).contains(&most), "{rate}: goes to {most}");
            assert!(vu(m.reading().needles[0]).abs() < 0.05, "0 VU at the reference");
        }
        let mut m = RossVu::new(48_000.0);
        m.process(96_000, sine(-24.0, 48_000.0, 1000.0));
        assert!((vu(m.reading().needles[1]) + 6.0).abs() < 0.06, "{}", vu(m.reading().needles[1]));
    }

    #[test]
    fn the_settings_choose_what_it_shows_and_silence_brings_it_to_rest() {
        let mut m = RossVu::new(48_000.0);
        let left = |i: usize| [sine(-18.0, 48_000.0, 1000.0)(i)[0], 0.0];
        m.set(Settings { mode: 4, ..Settings::default() });
        m.process(96_000, left);
        let [l, r] = m.reading().needles;
        assert!((l - 1.0).abs() < 0.02 && r < 0.001, "{l} {r}");
        m.set(Settings { mode: 3, calibration: 0, ..Settings::default() });
        m.process(96_000, left);
        assert!((vu(m.reading().needles[0]) + 4.0).abs() < 0.1, "half of it, 2 dB closer to 0");
        m.process(480_000, |_| [0.0; 2]);
        let rest = m.reading();
        assert!(rest.needles == [0.0; 2] && !rest.lamp && rest.true_peak < -80.0, "{rest:?}");
    }

    #[test]
    fn the_peak_between_the_samples_counts_and_lights_the_lamp() {
        // A full-scale sine at a quarter of the rate, 45° on: its samples only reach -3 dB.
        let tone = |i: usize| [(std::f32::consts::FRAC_PI_2 * i as f32 + std::f32::consts::FRAC_PI_4).sin(); 2];
        let mut m = RossVu::new(48_000.0);
        m.process(4800, tone);
        assert!(m.reading().lamp && m.reading().true_peak.abs() < 0.3, "{:?}", m.reading());
        let mut m = RossVu::new(48_000.0);
        m.set(Settings { peak: 5, ..Settings::default() });
        m.process(4800, |i| tone(i).map(|x| x * 0.5));
        assert!(!m.reading().lamp);
    }
}
