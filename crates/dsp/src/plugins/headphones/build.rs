//! Works out what each ear hears of each speaker, by the steps of ASH-Toolset.

use super::data::{Curve, LOW_RATE, POINTS, RATE, data};
use super::play::Heard;
use rustfft::FftPlanner;
use rustfft::num_complex::{Complex32, Complex64};

/// What it is worked out from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Settings {
    /// 0 for none.
    pub(super) headphone: usize,
    /// 0 to 1.
    pub(super) amount: f32,
    /// In the ear, or over it; `None` as the headphone is.
    pub(super) in_ear: Option<bool>,
    /// 0 for none.
    pub(super) room: usize,
    pub(super) listener: usize,
    pub(super) angle: usize,
    /// How much louder the speakers themselves are than their room is made for.
    pub(super) direct_db: f32,
    pub(super) target: usize,
    pub(super) rate: f32,
}

/// Decibels between the points of a curve.
pub(super) fn at(c: &Curve, hz: f32) -> f32 {
    let x = (hz.max(1.0) / 20.0).ln() / 1000f32.ln() * (POINTS - 1) as f32;
    let x = x.clamp(0.0, (POINTS - 1) as f32);
    let i = (x as usize).min(POINTS - 2);
    c[i] + (c[i + 1] - c[i]) * (x - i as f32)
}

/// Everything that only colours the sound, in one curve.
fn colour(s: &Settings) -> Curve {
    let d = data();
    let mut c = d.targets.get(s.target).copied().unwrap_or([0.0; POINTS]);
    let mut add = |other: &Curve, k: f32| c.iter_mut().zip(other).for_each(|(a, b)| *a += b * k);
    let headphone = s.headphone.checked_sub(1).and_then(|i| d.headphones.get(i));
    if let Some(h) = headphone {
        add(&h.curve(), s.amount);
    }
    if let Some(join) = s.room.checked_sub(1).and_then(|r| d.rooms.get(r)?.joins.get(s.listener)) {
        add(&join.eq, 1.0);
        let inside = s.in_ear.unwrap_or(headphone.is_some_and(|h| h.in_ear));
        add(&d.ears[usize::from(inside)], 1.0);
    }
    c
}

/// The shortest filter that has these levels.
fn shortest(c: &Curve, rate: f32, taps: usize) -> Vec<f32> {
    let n = (taps * 4).next_power_of_two();
    let mut planner = FftPlanner::<f64>::new();
    let (forward, inverse) = (planner.plan_fft_forward(n), planner.plan_fft_inverse(n));
    let mut x: Vec<Complex64> = (0..n)
        .map(|i| {
            let hz = i.min(n - i) as f32 * rate / n as f32;
            Complex64::new(f64::from(at(c, hz)) * std::f64::consts::LN_10 / 20.0, 0.0)
        })
        .collect();
    inverse.process(&mut x);
    for (i, v) in x.iter_mut().enumerate() {
        *v *= if i == 0 || i == n / 2 {
            1.0
        } else if i < n / 2 {
            2.0
        } else {
            0.0
        } / n as f64;
    }
    forward.process(&mut x);
    x.iter_mut().for_each(|v| *v = v.exp());
    inverse.process(&mut x);
    let fade = taps / 2;
    x.iter()
        .take(taps)
        .enumerate()
        .map(|(i, v)| {
            let k = (i.saturating_sub(taps - fade)) as f64 / fade as f64;
            (v.re / n as f64 * (0.5 + 0.5 * (std::f64::consts::PI * k).cos())) as f32
        })
        .collect()
}

/// `a` through `b`.
fn through(a: &[f32], b: &[f32]) -> Vec<f32> {
    let len = a.len() + b.len();
    let n = len.next_power_of_two();
    let mut planner = FftPlanner::<f32>::new();
    let forward = planner.plan_fft_forward(n);
    // Both at once: one as the real part, the other as the imaginary one.
    let mut x: Vec<Complex32> = (0..n).map(|i| Complex32::new(a.get(i).copied().unwrap_or(0.0), b.get(i).copied().unwrap_or(0.0))).collect();
    forward.process(&mut x);
    let mut y: Vec<Complex32> = (0..n)
        .map(|i| {
            let (p, q) = (x[i], x[(n - i) % n].conj());
            let (u, v) = ((p + q) * 0.5, (p - q) * Complex32::new(0.0, -0.5));
            u * v
        })
        .collect();
    planner.plan_fft_inverse(n).process(&mut y);
    y.iter().take(len).map(|v| v.re / n as f32).collect()
}

/// Takes away what is under `hz`, once from each end, so that nothing moves.
fn without_lows(x: &mut [f32], hz: f32, order: u8) {
    let half = usize::from(order / 2).max(1);
    let k = (std::f64::consts::PI * f64::from(hz) / f64::from(RATE)).tan();
    let pass = |samples: &mut dyn Iterator<Item = &mut f32>| {
        // Butterworth: pairs of poles, and one of first order when they are odd.
        let mut stages: Vec<([f64; 5], [f64; 2])> = (0..half / 2)
            .map(|i| {
                let q = 1.0 / (2.0 * (std::f64::consts::PI * (2 * i + 1) as f64 / (2 * half) as f64).sin());
                let n = 1.0 / (1.0 + k / q + k * k);
                ([n, -2.0 * n, n, 2.0 * (k * k - 1.0) * n, (1.0 - k / q + k * k) * n], [0.0; 2])
            })
            .collect();
        if half % 2 == 1 {
            let n = 1.0 / (1.0 + k);
            stages.push(([n, -n, 0.0, (k - 1.0) * n, 0.0], [0.0; 2]));
        }
        for v in samples {
            let mut x = f64::from(*v);
            for (c, z) in &mut stages {
                let y = c[0] * x + z[0];
                z[0] = c[1] * x - c[3] * y + z[1];
                z[1] = c[2] * x - c[4] * y;
                x = y;
            }
            *v = x as f32;
        }
    };
    pass(&mut x.iter_mut());
    pass(&mut x.iter_mut().rev());
}

/// What a room and its speakers send to an ear, at the rate of the data.
fn room(s: &Settings, speaker: usize, ear: usize) -> Option<[Vec<f32>; 2]> {
    let d = data();
    let room = d.rooms.get(s.room.checked_sub(1)?)?;
    let join = room.joins.get(s.listener)?;
    let walls = room.walls.get(s.angle / 2).or(room.walls.first())?[speaker][ear].samples();
    let direct = d.direct.get(s.listener)?.get(s.angle)?[speaker][ear].samples();
    // Room after it for what the filter leaves.
    let mut x = vec![0.0; walls.len().max(direct.len()) + 4096];
    let g = 10f32.powf(s.direct_db / 20.0) / join.level;
    x.iter_mut().zip(&direct).for_each(|(a, b)| *a += b * g);
    x.iter_mut().zip(&walls).for_each(|(a, b)| *a += b / join.level);
    without_lows(&mut x, room.crossover, room.order);
    Some([x, join.low[ear].samples()])
}

/// What both ears hear of both speakers, as loud on the whole as the sound itself.
pub(super) fn heard(s: &Settings) -> Heard {
    let rate = s.rate.round() as u32;
    let taps = ((s.rate / 48_000.0 * 3072.0) as usize).clamp(1024, 16_384);
    let filter = shortest(&colour(s), s.rate, taps);
    let mut paths: [Option<Vec<f32>>; 4] = std::array::from_fn(|i| {
        let (speaker, ear) = (i / 2, i % 2);
        if s.room == 0 {
            return (speaker == ear).then(|| filter.clone());
        }
        let [x, low] = room(s, speaker, ear)?;
        let mut x = crate::offline::resample_response(&[x], RATE, rate).pop().unwrap_or_default();
        let low = crate::offline::resample_response(&[low], LOW_RATE, rate).pop().unwrap_or_default();
        if x.len() < low.len() {
            x.resize(low.len(), 0.0);
        }
        // Read at another rate, there are more or fewer samples to add up.
        let k = RATE as f32 / s.rate;
        x.iter_mut().for_each(|v| *v *= k);
        x.iter_mut().zip(&low).for_each(|(a, b)| *a += b * k);
        Some(through(&x, &filter))
    });
    let level = loudness(&paths, s.rate).max(1e-6);
    paths.iter_mut().flatten().flatten().for_each(|v| *v /= level);
    Heard::new(paths)
}

/// How loud noise that falls 3 dB an octave comes out, against how it went in.
fn loudness(paths: &[Option<Vec<f32>>; 4], rate: f32) -> f32 {
    let n = paths.iter().flatten().map(Vec::len).max().unwrap_or(1).next_power_of_two();
    let fft = FftPlanner::<f32>::new().plan_fft_forward(n);
    let (from, to) = ((100.0 / rate * n as f32) as usize, ((10_000.0 / rate * n as f32) as usize).min(n / 2));
    let mut out = 0.0f64;
    for p in paths.iter().flatten() {
        let mut x: Vec<Complex32> = (0..n).map(|i| Complex32::new(p.get(i).copied().unwrap_or(0.0), 0.0)).collect();
        fft.process(&mut x);
        out += (from.max(1)..to).map(|i| f64::from(x[i].norm_sqr()) / i as f64).sum::<f64>();
    }
    let whole: f64 = (from.max(1)..to).map(|i| 1.0 / i as f64).sum();
    (out / (2.0 * whole.max(1e-9))).sqrt() as f32
}

/// The levels of the colour, for the window. The room's own is left out.
pub(super) fn shown(s: &Settings) -> Curve {
    colour(&Settings { room: 0, ..*s })
}
