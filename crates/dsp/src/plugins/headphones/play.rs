//! Two speakers to two ears, without delay: the first samples one by one, the rest in blocks of three lengths, by Fourier.

use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};
use std::sync::Arc;

const HEAD: usize = 64;
/// The blocks: how long, and up to where in the response. Each starts one of its blocks in.
const STAGES: [(usize, usize); 3] = [(64, 512), (512, 4096), (4096, usize::MAX)];

/// The part of a response for one stage: the spectra of its blocks.
type Spectra = Vec<Vec<Complex32>>;

struct Path {
    /// Newest first.
    head: [f32; HEAD],
    stages: [Spectra; 3],
}

/// What each ear hears of each speaker.
pub(super) struct Heard {
    /// Speaker by speaker, the ears of each.
    paths: [Option<Path>; 4],
    pub(super) frames: usize,
}

impl Heard {
    pub(super) fn new(responses: [Option<Vec<f32>>; 4]) -> Self {
        let frames = responses.iter().flatten().map(Vec::len).max().unwrap_or(0);
        let mut planner = FftPlanner::new();
        let ffts = STAGES.map(|(block, _)| planner.plan_fft_forward(2 * block));
        let mut path = |r: Vec<f32>| {
            let head = std::array::from_fn(|i| r.get(i).copied().unwrap_or(0.0));
            let mut fft = ffts.iter();
            let stages = STAGES.map(|(block, end)| {
                let Some(fft) = fft.next() else { return Vec::new() };
                let part = r.get(block..end.min(r.len())).unwrap_or_default();
                part.chunks(block)
                    .map(|c| {
                        let mut x: Vec<Complex32> = (0..2 * block).map(|i| Complex32::new(c.get(i).copied().unwrap_or(0.0), 0.0)).collect();
                        fft.process(&mut x);
                        x.truncate(block + 1);
                        x.iter_mut().for_each(|v| *v /= 2.0 * block as f32);
                        x
                    })
                    .collect()
            });
            Path { head, stages }
        };
        Self { paths: responses.map(|r| r.map(&mut path)), frames }
    }
}

struct Stage {
    block: usize,
    at: usize,
    newest: usize,
    /// Of each speaker: the last two blocks, and the spectra of those before.
    input: [Vec<f32>; 2],
    past: [Spectra; 2],
    out: [Vec<f32>; 2],
    forward: Arc<dyn Fft<f32>>,
    inverse: Arc<dyn Fft<f32>>,
    work: Vec<Complex32>,
    sum: [Vec<Complex32>; 2],
    scratch: Vec<Complex32>,
    heard: Option<Arc<Heard>>,
}

impl Stage {
    fn new(block: usize, longest: usize, planner: &mut FftPlanner<f32>) -> Self {
        let (forward, inverse) = (planner.plan_fft_forward(2 * block), planner.plan_fft_inverse(2 * block));
        let parts = longest.div_ceil(block).max(1);
        let past = || vec![vec![Complex32::default(); block + 1]; parts];
        let scratch = forward.get_inplace_scratch_len().max(inverse.get_inplace_scratch_len());
        Self {
            block,
            at: 0,
            newest: 0,
            input: std::array::from_fn(|_| vec![0.0; 2 * block]),
            past: [past(), past()],
            out: std::array::from_fn(|_| vec![0.0; block]),
            forward,
            inverse,
            work: vec![Complex32::default(); 2 * block],
            sum: std::array::from_fn(|_| vec![Complex32::default(); 2 * block]),
            scratch: vec![Complex32::default(); scratch],
            heard: None,
        }
    }

    fn reset(&mut self) {
        self.at = 0;
        self.input.iter_mut().chain(&mut self.out).for_each(|v| v.fill(0.0));
        self.past.iter_mut().flatten().for_each(|v| v.fill(Complex32::default()));
    }

    /// Both ears' next sample.
    fn next(&mut self, which: usize, x: [f32; 2], want: &Arc<Heard>, old: &mut impl FnMut(Arc<Heard>)) -> [f32; 2] {
        let y = [self.out[0][self.at], self.out[1][self.at]];
        for (input, x) in self.input.iter_mut().zip(x) {
            input[self.block + self.at] = x;
        }
        self.at += 1;
        if self.at == self.block {
            self.at = 0;
            self.turn(which, want, old);
        }
        y
    }

    fn turn(&mut self, which: usize, want: &Arc<Heard>, old: &mut impl FnMut(Arc<Heard>)) {
        let parts = self.past[0].len();
        self.newest = (self.newest + parts - 1) % parts;
        for (input, past) in self.input.iter_mut().zip(&mut self.past) {
            self.work.iter_mut().zip(&*input).for_each(|(w, x)| *w = Complex32::new(*x, 0.0));
            self.forward.process_with_scratch(&mut self.work, &mut self.scratch);
            past[self.newest].copy_from_slice(&self.work[..=self.block]);
            input.copy_within(self.block.., 0);
        }
        let was = self.heard.take();
        self.play(which, want);
        for ear in 0..2 {
            for (o, v) in self.out[ear].iter_mut().zip(&self.sum[ear][self.block..]) {
                *o = v.re;
            }
        }
        // From one response to another in the time of a block.
        if let Some(was) = was {
            if !Arc::ptr_eq(&was, want) {
                self.play(which, &was);
                let n = self.block as f32;
                for ear in 0..2 {
                    for (i, (o, v)) in self.out[ear].iter_mut().zip(&self.sum[ear][self.block..]).enumerate() {
                        let k = i as f32 / n;
                        *o = *o * k + v.re * (1.0 - k);
                    }
                }
            }
            old(was);
        }
        self.heard = Some(want.clone());
    }

    /// Both ears through `heard`, in the second half of `sum`.
    fn play(&mut self, which: usize, heard: &Heard) {
        let parts = self.past[0].len();
        for ear in 0..2 {
            let sum = &mut self.sum[ear];
            sum.fill(Complex32::default());
            for (speaker, past) in self.past.iter().enumerate() {
                let Some(path) = &heard.paths[speaker * 2 + ear] else { continue };
                for (p, part) in path.stages[which].iter().take(parts).enumerate() {
                    for ((s, x), h) in sum.iter_mut().zip(&past[(self.newest + p) % parts]).zip(part) {
                        *s += x * h;
                    }
                }
            }
            for i in 1..self.block {
                sum[2 * self.block - i] = sum[i].conj();
            }
            self.inverse.process_with_scratch(sum, &mut self.scratch);
        }
    }
}

/// The sound of one pair of channels.
pub(super) struct Player {
    past: [[f32; 2 * HEAD]; 2],
    at: usize,
    stages: [Stage; 3],
    now: Arc<Heard>,
    before: Option<Arc<Heard>>,
    fade: usize,
}

impl Player {
    /// For responses of up to `longest` samples.
    pub(super) fn new(heard: Arc<Heard>, longest: usize) -> Self {
        let mut planner = FftPlanner::new();
        let stages = STAGES.map(|(block, end)| Stage::new(block, end.min(longest.max(2 * block)) - block, &mut planner));
        Self { past: [[0.0; 2 * HEAD]; 2], at: 0, stages, now: heard, before: None, fade: 0 }
    }

    pub(super) fn reset(&mut self) {
        self.past = [[0.0; 2 * HEAD]; 2];
        self.at = 0;
        self.stages.iter_mut().for_each(Stage::reset);
    }

    pub(super) fn tail(&self) -> usize {
        self.now.frames
    }

    /// Goes over to another response. `old` takes what is no longer heard, to be freed elsewhere.
    pub(super) fn take(&mut self, heard: Arc<Heard>, old: &mut impl FnMut(Arc<Heard>)) {
        if let Some(b) = self.before.replace(std::mem::replace(&mut self.now, heard)) {
            old(b);
        }
        self.fade = HEAD;
    }

    fn head(&self, heard: &Heard, ear: usize) -> f32 {
        let mut y = 0.0;
        for (speaker, past) in self.past.iter().enumerate() {
            if let Some(p) = &heard.paths[speaker * 2 + ear] {
                y += past[self.at..self.at + HEAD].iter().zip(&p.head).map(|(a, b)| a * b).sum::<f32>();
            }
        }
        y
    }

    pub(super) fn next(&mut self, x: [f32; 2], old: &mut impl FnMut(Arc<Heard>)) -> [f32; 2] {
        self.at = (self.at + HEAD - 1) % HEAD;
        for (past, x) in self.past.iter_mut().zip(x) {
            past[self.at] = x;
            past[self.at + HEAD] = x;
        }
        let mut y = [self.head(&self.now, 0), self.head(&self.now, 1)];
        if let Some(before) = &self.before {
            let k = self.fade as f32 / HEAD as f32;
            for (ear, y) in y.iter_mut().enumerate() {
                *y = *y * (1.0 - k) + self.head(before, ear) * k;
            }
            self.fade = self.fade.saturating_sub(1);
            if self.fade == 0
                && let Some(b) = self.before.take()
            {
                old(b);
            }
        }
        for (i, s) in self.stages.iter_mut().enumerate() {
            let z = s.next(i, x, &self.now, old);
            y[0] += z[0];
            y[1] += z[1];
        }
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_a_convolution_whatever_the_length_and_goes_over_without_a_step() {
        let mut seed = 1u32;
        let mut noise = |n: usize| -> Vec<f32> {
            (0..n)
                .map(|_| {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (seed >> 8) as f32 / 8_388_608.0 - 1.0
                })
                .collect()
        };
        for len in [10, 64, 300, 2000, 9000] {
            let ir: [Vec<f32>; 4] = std::array::from_fn(|_| noise(len));
            let x = [noise(12_000), noise(12_000)];
            let mut p = Player::new(Arc::new(Heard::new(ir.clone().map(Some))), 10_000);
            for n in 0..12_000 {
                let y = p.next([x[0][n], x[1][n]], &mut |_| {});
                if n % 97 == 0 {
                    for ear in 0..2 {
                        let want: f64 =
                            (0..2).map(|s| (0..len.min(n + 1)).map(|k| f64::from(ir[s * 2 + ear][k]) * f64::from(x[s][n - k])).sum::<f64>()).sum();
                        assert!((want - f64::from(y[ear])).abs() < 1e-2, "{len} at {n}: {want} {}", y[ear]);
                    }
                }
            }
        }
        // From one level to half of it.
        let flat = |k: f32| Arc::new(Heard::new([Some(vec![k; 3000]), None, None, Some(vec![k; 3000])]));
        let mut p = Player::new(flat(1.0 / 3000.0), 10_000);
        let (mut last, mut most, mut freed) = (0.0f32, 0.0f32, 0);
        for n in 0..30_000 {
            if n == 10_000 {
                p.take(flat(0.5 / 3000.0), &mut |_| freed += 1);
            }
            let y = p.next([1.0, 1.0], &mut |_| freed += 1)[0];
            most = most.max((y - last).abs());
            last = y;
        }
        assert!((last - 0.5).abs() < 1e-3 && most < 0.02 && freed > 0, "{last} {most} {freed}");
    }
}
