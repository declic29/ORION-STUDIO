//! What the processes of the AudioSuite menu do to a clip's sound beyond running a plug-in over it: levels measured and
//! met, a DC offset taken out, a new length with one of the elastic methods, and test signals.

use orion_dsp::meter::LoudnessMeter;
use orion_dsp::offline::{self, FadeShape};
use orion_dsp::warp::{Method, warp};

/// Below this a sound counts as silence.
const SILENT_DB: f32 = -120.0;

/// A process's parameters by name.
#[derive(Clone, Copy)]
pub(crate) struct Params<'a>(pub(crate) &'a [(String, f32)]);

impl Params<'_> {
    pub(crate) fn get(self, name: &str, default: f32) -> f32 {
        self.given(name).unwrap_or(default)
    }

    pub(crate) fn given(self, name: &str) -> Option<f32> {
        self.0.iter().find(|(n, _)| n == name).map(|(_, v)| *v)
    }

    fn on(self, name: &str) -> bool {
        self.get(name, 0.0) >= 0.5
    }
}

/// How loud a sound is, and how far off its middle.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Level {
    pub peak_db: f32,
    pub true_peak_db: f32,
    pub rms_db: f32,
    /// Integrated, in LUFS; the RMS level of a sound too short to have one.
    pub loudness: f32,
    /// Each channel's mean.
    pub dc: Vec<f32>,
    /// How far the offset wanders from its mean, over half a second at a time.
    pub drift: f32,
    /// Samples at full scale or above.
    pub clipped: u64,
}

fn mean(x: &[f32]) -> f64 {
    if x.is_empty() { 0.0 } else { x.iter().map(|v| f64::from(*v)).sum::<f64>() / x.len() as f64 }
}

fn to_db(x: f64) -> f32 {
    if x > 0.0 { ((20.0 * x.log10()) as f32).max(-144.0) } else { -144.0 }
}

/// Measures all of `ch`.
pub fn level(ch: &[Vec<f32>], rate: f32) -> Level {
    const BLOCK: usize = 4096;
    let frames = ch.iter().map(Vec::len).max().unwrap_or(0);
    let mut meter = LoudnessMeter::new(rate, ch.len().max(1));
    let mut io = vec![vec![0.0; BLOCK]; ch.len().max(1)];
    for at in (0..frames).step_by(BLOCK) {
        let n = BLOCK.min(frames - at);
        for (to, from) in io.iter_mut().zip(ch) {
            to.fill(0.0);
            let part = from.get(at.min(from.len())..(at + n).min(from.len())).unwrap_or_default();
            to[..part.len()].copy_from_slice(part);
        }
        meter.process(&io, n);
    }
    meter.flush_true_peak();
    let peak_db = offline::peak_db(ch).max(-144.0);
    let square: f64 = ch.iter().flatten().map(|v| f64::from(*v) * f64::from(*v)).sum();
    let samples: usize = ch.iter().map(Vec::len).sum();
    let rms_db = to_db((square / samples.max(1) as f64).sqrt());
    let loudness = meter.integrated_lufs();
    let dc: Vec<f32> = ch.iter().map(|c| mean(c) as f32).collect();
    let part = ((rate * 0.5) as usize).max(1);
    let drift = ch.iter().zip(&dc).flat_map(|(c, dc)| c.chunks(part).filter(|x| x.len() == part).map(move |x| (mean(x) as f32 - dc).abs()));
    Level {
        peak_db,
        true_peak_db: meter.true_peak_db().max(peak_db),
        rms_db,
        loudness: if loudness.is_finite() && loudness > -100.0 { loudness } else { rms_db },
        drift: drift.fold(0.0, f32::max),
        dc,
        clipped: ch.iter().flatten().filter(|v| v.abs() >= 1.0).count() as u64,
    }
}

/// What Normalize aims at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aim {
    Peak,
    TruePeak,
    Rms,
    Loudness,
}

impl Aim {
    pub fn from_param(v: f32) -> Aim {
        match v.round() as i32 {
            1 => Aim::TruePeak,
            2 => Aim::Rms,
            3 => Aim::Loudness,
            _ => Aim::Peak,
        }
    }

    pub fn of(self, l: &Level) -> f32 {
        match self {
            Aim::Peak => l.peak_db,
            Aim::TruePeak => l.true_peak_db,
            Aim::Rms => l.rms_db,
            Aim::Loudness => l.loudness,
        }
    }
}

/// The gain that brings a sound of level `l` to `target`; no true peak goes over `ceiling` by it. Silence stays as it is.
pub fn gain_to(l: &Level, aim: Aim, target: f32, ceiling: Option<f32>) -> f32 {
    if l.peak_db <= SILENT_DB {
        return 0.0;
    }
    let gain = target - aim.of(l);
    // An offset is no reason to turn a sound down that isn't turned up.
    ceiling.map_or(gain, |top| gain.min((top - l.true_peak_db).max(gain.min(0.0)))).clamp(-96.0, 96.0)
}

/// [`normalize_gains`] of plain parameters.
pub fn gains(levels: &[Level], p: &[(String, f32)]) -> Vec<f32> {
    normalize_gains(levels, Params(p))
}

/// Normalize's gains for sounds of these levels: each its own, or the loudest one's for all.
pub(crate) fn normalize_gains(levels: &[Level], p: Params<'_>) -> Vec<f32> {
    let aim = Aim::from_param(p.get("mode", 0.0));
    let target = p.get("target_db", -0.1).clamp(-60.0, 0.0);
    let ceiling = p.given("ceiling_db").filter(|_| matches!(aim, Aim::Rms | Aim::Loudness)).map(|c| c.clamp(-24.0, 0.0));
    let gains: Vec<f32> = levels.iter().map(|l| gain_to(l, aim, target, ceiling)).collect();
    if !p.on("together") {
        return gains;
    }
    let heard = levels.iter().zip(&gains).filter(|(l, _)| l.peak_db > SILENT_DB).map(|(_, g)| *g);
    let one = heard.fold(f32::INFINITY, f32::min);
    vec![if one.is_finite() { one } else { 0.0 }; levels.len()]
}

/// Gain's: what it asks for, or as much as leaves the peak at full scale.
pub fn plain_gain(db: f32, peak_db: f32, hold: bool) -> f32 {
    if hold && db > 0.0 { db.min((-peak_db).max(0.0)) } else { db }
}

/// How a DC offset is taken out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dc {
    /// Whichever suits the sound.
    Auto,
    /// The mean is subtracted: nothing else changes.
    Mean,
    /// A high-pass filter, which also follows an offset that wanders.
    Filter,
}

impl Dc {
    pub fn from_param(v: f32) -> Dc {
        match v.round() as i32 {
            1 => Dc::Mean,
            2 => Dc::Filter,
            _ => Dc::Auto,
        }
    }

    /// What Auto does with a sound of level `l`.
    pub fn for_level(self, l: &Level) -> Dc {
        let worst = l.dc.iter().fold(0.0f32, |m, d| m.max(d.abs()));
        match self {
            // A wandering as large as the offset itself, and more than what a low note leaves in half a second: subtracting its mean would leave most of it.
            Dc::Auto if l.drift > 0.004 && l.drift > worst => Dc::Filter,
            Dc::Auto => Dc::Mean,
            other => other,
        }
    }
}

/// Takes the offset out of `ch`. The mean is that of the part between `edges`, the clip's own.
pub(crate) fn remove_dc(ch: &mut [Vec<f32>], rate: f32, p: Params<'_>, [before, after]: [usize; 2]) {
    let own = |c: &Vec<f32>| c.get(before.min(c.len())..c.len().saturating_sub(after).max(before.min(c.len()))).unwrap_or_default().to_vec();
    let clip: Vec<Vec<f32>> = ch.iter().map(own).collect();
    let method = match Dc::from_param(p.get("method", 0.0)) {
        Dc::Auto => Dc::Auto.for_level(&level(&clip, rate)),
        chosen => chosen,
    };
    // Also before the filter, which would otherwise start with a thump.
    for (c, part) in ch.iter_mut().zip(&clip) {
        let dc = mean(part) as f32;
        c.iter_mut().for_each(|v| *v -= dc);
    }
    if method == Dc::Filter {
        let passes = p.get("slope", 1.0).round().clamp(1.0, 4.0) as usize;
        let r = (-std::f32::consts::TAU * p.get("cutoff", 5.0).clamp(1.0, 40.0) / rate).exp();
        for c in ch.iter_mut() {
            for _ in 0..passes {
                let (mut x1, mut y1) = (c.first().copied().unwrap_or(0.0), 0.0f32);
                for v in c.iter_mut() {
                    let y = *v - x1 + r * y1;
                    (x1, y1) = (*v, if y.abs() < 1e-20 { 0.0 } else { y });
                    *v = y1;
                }
            }
        }
    }
}

/// The elastic method of the parameter `method`; none for the one there was before.
fn method(v: f32) -> Option<Method> {
    match v.round() as i32 {
        1 => Some(Method::Rhythmic),
        2 => Some(Method::Monophonic),
        3 => Some(Method::Polyphonic),
        _ => None,
    }
}

/// `ch` made `ratio` times as long, and `semitones` higher.
pub(crate) fn stretch(ch: &[Vec<f32>], rate: f32, ratio: f64, p: Params<'_>) -> Vec<Vec<f32>> {
    let Some(method) = method(p.get("method", 0.0)) else { return offline::time_stretch(ch, ratio, rate) };
    let frames = ch.iter().map(Vec::len).max().unwrap_or(0);
    let factor = 2f64.powf(f64::from(p.get("semitones", 0.0).clamp(-12.0, 12.0)) / 12.0);
    let want = ((frames as f64 * ratio).round() as usize).min(offline::MAX_OFFLINE_SAMPLES);
    let long = ((want as f64 * factor).round() as usize).min(offline::MAX_OFFLINE_SAMPLES);
    let even = long == frames;
    let warped = if even || frames == 0 { ch.to_vec() } else { warp(ch, rate as u32, &[(0, 0), (frames, long)], method, None) };
    if long == want {
        return warped;
    }
    // Played faster or slower, back to the length asked for: that moves the pitch.
    const STEPS: f64 = 1_000_000.0;
    let to = (STEPS / factor).round().max(1.0) as u32;
    let mut out = offline::resample(&warped, STEPS as u32, to);
    out.iter_mut().for_each(|c| c.resize(want, 0.0));
    out
}

/// What the Signal Generator makes besides the plug-in's waves, by the parameter `waveform`.
pub const SWEEP: f32 = 6.0;
pub const PULSES: f32 = 7.0;
pub const BROWN: f32 = 8.0;

/// The sound of Signal Generator's parameters: `frames` on `channels`.
pub fn signal(p: &[(String, f32)], rate: f32, frames: usize, channels: usize) -> Vec<Vec<f32>> {
    let p = Params(p);
    let wave = p.get("waveform", 0.0).round();
    let nyquist = rate * 0.49;
    let freq = p.get("freq", 1000.0).clamp(1.0, nyquist);
    let mut one = if wave == SWEEP {
        sweep(freq, p.get("end_freq", 20_000.0).clamp(1.0, nyquist), rate, frames)
    } else if wave == PULSES {
        pulses(p.get("rate", 1.0).clamp(0.1, 1000.0), rate, frames)
    } else if wave == BROWN {
        brown(rate, frames)
    } else {
        plain(wave, freq, rate, frames)
    };
    let own = [one];
    let now = if p.on("rms") { level_rms(&own) } else { offline::peak_db(&own) };
    [one] = own;
    let level = p.get("level", -20.0).clamp(-96.0, 0.0);
    if now > SILENT_DB {
        let mut own = [one];
        offline::gain(&mut own, level - now);
        [one] = own;
    }
    let fade = ((p.get("fade_ms", 0.0).clamp(0.0, 1000.0) * rate / 1000.0) as usize).min(frames / 2);
    let mut own = [one];
    if wave != PULSES {
        offline::fade(&mut own, fade, fade, FadeShape::SCurve);
    }
    let [one] = own;
    let only = p.get("channel", 0.0).round() as usize;
    (0..channels.max(1))
        .map(|c| {
            let on = only == 0 || channels < 2 || c + 1 == only;
            let turned = p.on("opposite") && c % 2 == 1;
            one.iter()
                .map(|v| {
                    if !on {
                        0.0
                    } else if turned {
                        -v
                    } else {
                        *v
                    }
                })
                .collect()
        })
        .collect()
}

fn level_rms(ch: &[Vec<f32>]) -> f32 {
    let n: usize = ch.iter().map(Vec::len).sum();
    to_db((ch.iter().flatten().map(|v| f64::from(*v).powi(2)).sum::<f64>() / n.max(1) as f64).sqrt())
}

/// One of the plug-in's waves at full scale.
fn plain(wave: f32, freq: f32, rate: f32, frames: usize) -> Vec<f32> {
    let mut out = vec![vec![0.0; frames]];
    if let Some(mut g) = orion_dsp::create("signal_generator") {
        g.prepare(rate, 1024, 1);
        for (id, v) in [("waveform", wave), ("freq", freq.clamp(20.0, 20_000.0)), ("level", 0.0)] {
            g.set_param(id, v);
        }
        g.reset();
        offline::apply_plugin(&mut out, g.as_mut(), rate);
    }
    out.swap_remove(0)
}

/// A sine from one frequency to the other, as long in every octave.
fn sweep(from: f32, to: f32, rate: f32, frames: usize) -> Vec<f32> {
    let (from, to) = (f64::from(from), f64::from(to));
    let mut phase = 0.0f64;
    let over = frames.max(1) as f64;
    (0..frames)
        .map(|n| {
            let y = (phase * std::f64::consts::TAU).sin() as f32;
            phase = (phase + from * (to / from).powf(n as f64 / over) / f64::from(rate)).fract();
            y
        })
        .collect()
}

/// One sample at full scale, `each` times a second.
fn pulses(each: f32, rate: f32, frames: usize) -> Vec<f32> {
    let apart = f64::from(rate) / f64::from(each);
    let mut out = vec![0.0; frames];
    let mut n = 0.0f64;
    while (n.round() as usize) < frames {
        out[n.round() as usize] = 1.0;
        n += apart.max(1.0);
    }
    out
}

/// Noise that falls 6 dB an octave.
fn brown(rate: f32, frames: usize) -> Vec<f32> {
    let keep = (-std::f32::consts::TAU * 20.0 / rate).exp();
    let mut y = 0.0f32;
    let mut out = plain(4.0, 1000.0, rate, frames);
    for v in &mut out {
        y = keep * y + *v * (1.0 - keep);
        *v = y;
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    fn sine(freq: f32, amp: f32, frames: usize) -> Vec<f32> {
        (0..frames).map(|n| (n as f32 * freq * std::f32::consts::TAU / RATE).sin() * amp).collect()
    }

    fn params(p: &[(&str, f32)]) -> Vec<(String, f32)> {
        p.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect()
    }

    fn crossings(x: &[f32]) -> usize {
        x.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count()
    }

    #[test]
    fn a_tone_measures_as_it_is_known_to() {
        let mut ch = vec![sine(997.0, 0.5, 96_000), sine(997.0, 0.5, 96_000)];
        ch[1].iter_mut().for_each(|v| *v += 0.1);
        let l = level(&ch, RATE);
        assert!((l.peak_db - 20.0 * 0.6f32.log10()).abs() < 0.05, "{l:?}");
        assert!(l.dc[0].abs() < 1e-3 && (l.dc[1] - 0.1).abs() < 1e-3 && l.drift < 1e-3 && l.clipped == 0);
        let one = level(&[sine(997.0, 1.0, 96_000)], RATE);
        assert!((one.rms_db + 3.01).abs() < 0.05 && (one.loudness + 3.01).abs() < 0.2, "{one:?}");
        let none = level(&[vec![0.0; 100]], RATE);
        assert_eq!(gain_to(&none, Aim::Loudness, -14.0, None), 0.0);
        assert_eq!(level(&[], RATE).peak_db, -144.0);
    }

    #[test]
    fn normalize_meets_its_aim_under_the_ceiling_and_together_keeps_the_balance() {
        let (loud, soft) = (level(&[sine(500.0, 0.5, 96_000)], RATE), level(&[sine(500.0, 0.05, 96_000)], RATE));
        for (mode, aim) in [(0.0, Aim::Peak), (1.0, Aim::TruePeak), (2.0, Aim::Rms), (3.0, Aim::Loudness)] {
            let p = params(&[("mode", mode), ("target_db", -18.0)]);
            let g = normalize_gains(std::slice::from_ref(&loud), Params(&p))[0];
            assert!((aim.of(&loud) + g + 18.0).abs() < 0.01, "{aim:?}");
        }
        let p = params(&[("mode", 2.0), ("target_db", -1.0), ("ceiling_db", -1.0)]);
        let g = normalize_gains(std::slice::from_ref(&loud), Params(&p))[0];
        assert!((loud.true_peak_db + g + 1.0).abs() < 0.01, "no peak over the ceiling");
        let p = params(&[("target_db", 0.0), ("together", 1.0)]);
        let g = normalize_gains(&[loud, soft], Params(&p));
        assert!(g[0] == g[1] && (g[0] - 6.02).abs() < 0.05, "{g:?}");
        assert_eq!((plain_gain(12.0, -6.0, true), plain_gain(12.0, -6.0, false), plain_gain(-3.0, 4.0, true)), (6.0, 12.0, -3.0));
    }

    #[test]
    fn a_steady_offset_is_subtracted_and_a_wandering_one_filtered() {
        let steady: Vec<f32> = sine(100.0, 0.3, 96_000).iter().map(|v| v + 0.2).collect();
        let mut ch = [steady.clone()];
        remove_dc(&mut ch, RATE, Params(&[]), [0, 0]);
        let clean = sine(100.0, 0.3, 96_000);
        assert!(ch[0].iter().zip(&clean).all(|(a, b)| (a - b).abs() < 1e-3), "nothing but the offset goes");
        let wanders: Vec<f32> = sine(100.0, 0.3, 192_000).iter().enumerate().map(|(n, v)| v + 0.2 * (n as f32 / 192_000.0 - 0.5)).collect();
        assert_eq!(Dc::Auto.for_level(&level(std::slice::from_ref(&wanders), RATE)), Dc::Filter);
        let mut ch = [wanders];
        remove_dc(&mut ch, RATE, Params(&[]), [0, 0]);
        assert!(level(&[ch[0][48_000..].to_vec()], RATE).drift < 0.01);
        // The offset is the clip's own, not that of the sound past its edges.
        let mut ch = [[vec![1.0; 1000], steady, vec![1.0; 1000]].concat()];
        remove_dc(&mut ch, RATE, Params(&params(&[("method", 1.0)])), [1000, 1000]);
        assert!(mean(&ch[0][1000..97_000]).abs() < 1e-4);
    }

    #[test]
    fn a_stretch_has_the_length_and_the_pitch_asked_for() {
        let ch = [sine(440.0, 0.5, 48_000)];
        for m in [1.0, 2.0, 3.0] {
            for (ratio, up) in [(1.5, 0.0), (0.75, 0.0), (1.0, 12.0), (1.25, -5.0)] {
                let out = stretch(&ch, RATE, ratio, Params(&params(&[("method", m), ("semitones", up)])));
                assert_eq!(out[0].len(), (48_000.0 * ratio).round() as usize);
                let middle = &out[0][4_800..out[0].len() - 4_800];
                let heard = crossings(middle) as f32 / (middle.len() as f32 / RATE);
                let want = 440.0 * 2f32.powf(up / 12.0);
                assert!((heard / want - 1.0).abs() < 0.03, "method {m}, ratio {ratio}, {up}: {heard} for {want}");
            }
        }
        assert_eq!(stretch(&ch, RATE, 1.0, Params(&params(&[("method", 3.0)])))[0], ch[0], "as it was");
    }

    #[test]
    fn every_signal_has_its_level_and_its_channels() {
        for wave in 0..=8 {
            let base = [("waveform", wave as f32), ("freq", 100.0), ("level", -12.0)];
            let out = signal(&params(&base), RATE, 48_000, 2);
            assert!((offline::peak_db(&out) + 12.0).abs() < 0.01 && out[0] == out[1], "wave {wave}");
            let rms =
                signal(&params(&[&base[..], &[("rms", 1.0), ("level", -40.0)]].concat().into_iter().rev().collect::<Vec<_>>()), RATE, 48_000, 1);
            assert!((level_rms(&rms) + 40.0).abs() < 0.01, "wave {wave}");
        }
        let right = signal(&params(&[("channel", 2.0)]), RATE, 4_800, 2);
        assert!(right[0].iter().all(|v| *v == 0.0) && offline::channel_peak(&right[1]) > 0.0);
        let turned = signal(&params(&[("opposite", 1.0)]), RATE, 4_800, 2);
        assert!(turned[0].iter().zip(&turned[1]).all(|(a, b)| *a == -b));
        let s = signal(&params(&[("waveform", SWEEP), ("freq", 100.0), ("end_freq", 1600.0), ("fade_ms", 10.0)]), RATE, 192_000, 1);
        assert!(s[0][0] == 0.0 && s[0][191_999].abs() < 1e-3);
        assert!(crossings(&s[0][..48_000]) < 180 && crossings(&s[0][144_000..]) > 900, "it rises");
        assert_eq!(signal(&params(&[("waveform", PULSES), ("rate", 4.0)]), RATE, 48_000, 1)[0].iter().filter(|v| **v > 0.0).count(), 4);
        assert!(signal(&[], RATE, 0, 0)[0].is_empty());
    }
}
