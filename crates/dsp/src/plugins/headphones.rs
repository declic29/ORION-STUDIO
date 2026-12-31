//! ASH Headphones: puts a headphone right, and lets it sound like speakers in a room. The measurements and the steps are
//! those of ASH-Toolset, by Shanon Pearce, <https://github.com/shanonpearce/ASH-Toolset> (AGPL-3.0). It is for listening:
//! a bounce leaves it out unless it is asked for.

mod build;
mod data;
mod play;

pub use data::{Curve, Headphone, POINTS, headphones, point_hz};

use crate::params::{Params, choice, lin, param_plumbing, toggle};
use crate::plugins::live::Live;
use crate::util::{Smoother, frames_in, sane_channels, sane_sr};
use crate::{Category, ParamInfo, Plugin, PluginInfo, Unit, db_to_gain};
use build::Settings;
use play::{Heard, Player};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

pub const ID: &str = "ash_headphones";

/// The rooms: each with where it was measured.
const ROOMS: &[&str] = &[
    "No Room",
    "Without Walls",
    "Control Room",
    "Audio Lab",
    "Treated Room",
    "Small Lab",
    "Office",
    "Studio Live Room",
    "Recording Studio",
    "Seminar Room",
    "Music Chamber",
    "Theatre",
    "Broadcast Studio",
    "Concert Hall",
];
const TARGETS: &[&str] = &["Neutral", "ASH", "Harman", "HATS", "Toole", "Rtings", "Gentle", "Warm", "NAD", "Cinema"];

const HEADPHONE: usize = 0;
const AMOUNT: usize = 1;
const FIT: usize = 2;
const ROOM: usize = 3;
const LISTENER: usize = 4;
const ANGLE: usize = 5;
const DIRECT: usize = 6;
const TARGET: usize = 7;
const LEVEL: usize = 8;
const PRINT: usize = 9;

pub static PARAMS: [ParamInfo; 10] = [
    ParamInfo { automatable: false, ..lin("headphone", "Headphone", 0.0, 4957.0, 0.0, Unit::None) },
    lin("amount", "Correction", 0.0, 100.0, 100.0, Unit::Percent),
    choice("fit", "Fit", &["Automatic", "Over-ear", "In-ear"], 0),
    choice("room", "Room", ROOMS, 2),
    choice("listener", "Listener", &["Head A", "Head B"], 0),
    choice("angle", "Speaker Angle", &["30°", "45°", "60°", "90°"], 0),
    lin("direct", "Direct Sound", -10.0, 10.0, 0.0, Unit::Db),
    choice("target", "Listening Target", TARGETS, 1),
    lin("level", "Level", -24.0, 12.0, 0.0, Unit::Db),
    toggle("print", "In Bounces Too", false),
];

pub static INFO: PluginInfo = PluginInfo {
    id: ID,
    name: "ASH Headphones",
    short_name: "ASHPhone",
    category: Category::Other,
    params: &PARAMS,
    is_instrument: false,
    audiosuite: false,
};

/// The longest response there is, in seconds.
const LONGEST: f32 = 1.6;

/// What colours the sound with these values, as decibels at each [`point_hz`]: the headphone's correction, and the whole.
pub fn curves(headphone: f32, amount: f32, target: f32) -> [Curve; 2] {
    let s = Settings { headphone: whole(headphone), amount: amount / 100.0, target: whole(target), ..settings(&[0.0; 10], 48_000.0) };
    [build::shown(&Settings { target: 0, ..s }), build::shown(&s)]
}

fn whole(v: f32) -> usize {
    v.round().max(0.0) as usize
}

fn settings(p: &[f32], rate: f32) -> Settings {
    let v = |i: usize| p.get(i).copied().unwrap_or(0.0);
    Settings {
        headphone: whole(v(HEADPHONE)),
        amount: v(AMOUNT) / 100.0,
        in_ear: [None, Some(false), Some(true)].get(whole(v(FIT))).copied().flatten(),
        room: whole(v(ROOM)),
        listener: whole(v(LISTENER)),
        angle: whole(v(ANGLE)),
        direct_db: v(DIRECT),
        target: whole(v(TARGET)),
        rate,
    }
}

enum Job {
    Build(Settings),
    /// What is no longer heard, to be freed away from the audio thread.
    Free(#[allow(dead_code)] Arc<Heard>),
}

/// The thread that works the responses out.
struct Worker {
    jobs: SyncSender<Job>,
    done: Receiver<(Settings, Arc<Heard>)>,
}

impl Worker {
    fn new() -> Option<Self> {
        if cfg!(target_arch = "wasm32") {
            return None;
        }
        let (jobs, todo) = sync_channel::<Job>(64);
        let (send, done) = sync_channel(4);
        let work = move || {
            for job in todo {
                if let Job::Build(s) = job
                    && send.send((s, Arc::new(build::heard(&s)))).is_err()
                {
                    return;
                }
            }
        };
        std::thread::Builder::new().name("headphones".into()).spawn(work).ok().map(|_| Self { jobs, done })
    }

    fn free(&self, old: Arc<Heard>) {
        // With a full queue it is freed here.
        let _ = self.jobs.try_send(Job::Free(old));
    }
}

pub struct Headphones {
    p: Params,
    players: Vec<Player>,
    /// What the players play, and what the worker is at.
    heard: Option<Settings>,
    asked: Option<Settings>,
    worker: Option<Worker>,
    level: Smoother,
    channels: usize,
    rate: f32,
    offline: bool,
    live: Arc<Live>,
}

impl Default for Headphones {
    fn default() -> Self {
        Self::new()
    }
}

impl Headphones {
    pub fn new() -> Self {
        Self {
            p: Params::new(&PARAMS),
            players: Vec::new(),
            heard: None,
            asked: None,
            worker: None,
            level: Smoother::new(1.0),
            channels: 0,
            rate: 48_000.0,
            offline: false,
            live: Live::new(ID),
        }
    }

    fn update(&mut self) {
        self.level.set(db_to_gain(self.p.v(LEVEL)));
    }

    /// Whether the sound goes by as it is.
    fn aside(&self) -> bool {
        self.offline && self.p.v(PRINT) < 0.5
    }

    /// Asks for what is set now, one at a time, and takes what has come.
    fn follow(&mut self) {
        let Some(w) = &self.worker else { return };
        while let Ok((s, heard)) = w.done.try_recv() {
            for p in &mut self.players {
                p.take(heard.clone(), &mut |old| w.free(old));
            }
            w.free(heard);
            self.heard = Some(s);
            self.asked = None;
        }
        let want = settings(self.p.all(), self.rate);
        if self.asked.is_none() && self.heard != Some(want) && w.jobs.try_send(Job::Build(want)).is_ok() {
            self.asked = Some(want);
        }
    }
}

impl Plugin for Headphones {
    param_plumbing!(INFO);

    fn set_offline(&mut self, offline: bool) {
        self.offline = offline;
    }

    fn set_place(&mut self, track: u64, slot: usize) {
        self.live.set_place(track, slot);
    }

    fn prepare(&mut self, sample_rate: f32, _max_block: usize, channels: usize) {
        self.rate = sane_sr(sample_rate).min(384_000.0);
        self.channels = sane_channels(channels);
        self.players.clear();
        self.asked = None;
        self.worker = None;
        self.level = Smoother::new(db_to_gain(self.p.v(LEVEL)));
        self.level.set_time(self.rate, 20.0);
        self.live.set_rate(self.rate);
        if self.aside() {
            return;
        }
        let want = settings(self.p.all(), self.rate);
        let heard = Arc::new(build::heard(&want));
        self.heard = Some(want);
        let longest = (LONGEST * self.rate) as usize;
        self.players = (0..self.channels.div_ceil(2)).map(|_| Player::new(heard.clone(), longest)).collect();
        self.worker = Worker::new();
        if !self.offline {
            self.live.register();
        }
    }

    fn reset(&mut self) {
        self.players.iter_mut().for_each(Player::reset);
    }

    fn process(&mut self, io: &mut [Vec<f32>], frames: usize) {
        let ch = self.channels.min(io.len());
        let frames = if ch == 0 { 0 } else { frames_in(io, frames, ch) };
        if frames == 0 || self.players.is_empty() || self.aside() {
            return;
        }
        self.follow();
        let right = |io: &[Vec<f32>]| usize::from(io.len() > 1 && ch > 1);
        if !self.offline {
            self.live.put_input(&io[0][..frames], &io[right(io)][..frames]);
        }
        let worker = &self.worker;
        let mut free = |old: Arc<Heard>| {
            if let Some(w) = worker {
                w.free(old);
            }
        };
        let start = self.level;
        for (pair, player) in io[..ch].chunks_mut(2).zip(&mut self.players) {
            self.level = start;
            match pair {
                [l, r] => {
                    for (l, r) in l[..frames].iter_mut().zip(&mut r[..frames]) {
                        let g = self.level.next();
                        let y = player.next([*l, *r], &mut free);
                        (*l, *r) = (sound(y[0] * g), sound(y[1] * g));
                    }
                }
                [m] => {
                    for m in &mut m[..frames] {
                        let g = self.level.next();
                        let y = player.next([*m, *m], &mut free);
                        *m = sound(0.5 * (y[0] + y[1]) * g);
                    }
                }
                _ => {}
            }
        }
        if !self.offline {
            self.live.put(&io[0][..frames], &io[right(io)][..frames]);
        }
    }

    fn tail_samples(&self) -> usize {
        if self.aside() { 0 } else { self.players.first().map_or(0, Player::tail) }
    }
}

/// Not a number, or too small for one: silence.
fn sound(v: f32) -> f32 {
    if v.is_normal() { v } else { 0.0 }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use rustfft::num_complex::Complex32;

    fn made(set: &[(&str, f32)], rate: f32) -> Headphones {
        let mut p = Headphones::new();
        for (id, v) in set {
            assert!(p.set_param(id, *v), "{id}");
        }
        p.prepare(rate, 512, 2);
        p
    }

    /// What comes out for a click on one side.
    fn click(p: &mut Headphones, side: usize, frames: usize) -> [Vec<f32>; 2] {
        let mut io = vec![vec![0.0; frames]; 2];
        io[side][0] = 1.0;
        p.process(&mut io, frames);
        let r = io.pop().unwrap();
        [io.pop().unwrap(), r]
    }

    fn energy(x: &[f32]) -> f32 {
        x.iter().map(|v| v * v).sum()
    }

    #[test]
    fn its_lists_are_those_of_its_data() {
        let d = data::data();
        assert_eq!((d.headphones.len(), d.rooms.len() + 1, d.targets.len()), (4957, ROOMS.len(), TARGETS.len()));
        assert_eq!(PARAMS[HEADPHONE].max, d.headphones.len() as f32);
        assert!(d.headphones.iter().any(|h| h.name == "Sennheiser HD650" && !h.in_ear));
        assert!(d.headphones.iter().all(|h| !h.name.is_empty()) && d.headphones.iter().filter(|h| h.in_ear).count() > 1000);
        assert!(d.rooms.iter().all(|r| (40.0..200.0).contains(&r.crossover) && r.joins.len() == 2));
    }

    #[test]
    fn a_headphone_is_put_right_and_nothing_else() {
        let n = headphones().iter().position(|h| h.name == "Sennheiser HD650").unwrap() + 1;
        let mut p = made(&[("headphone", n as f32), ("room", 0.0), ("target", 0.0)], 48_000.0);
        let [l, r] = click(&mut p, 0, 8192);
        assert!(energy(&r) == 0.0 && energy(&l) > 0.1, "each side for itself");
        // The levels between two tones are those of its curve.
        let level = |hz: f32| {
            let (mut a, mut b) = (0.0f32, 0.0f32);
            for (i, v) in l.iter().enumerate() {
                let w = std::f32::consts::TAU * hz * i as f32 / 48_000.0;
                a += v * w.cos();
                b += v * w.sin();
            }
            10.0 * (a * a + b * b).log10()
        };
        let c = headphones()[n - 1].curve();
        for hz in [40.0, 200.0, 3000.0, 6000.0] {
            let want = build::at(&c, hz) - build::at(&c, 1000.0);
            assert!((level(hz) - level(1000.0) - want).abs() < 0.7, "{hz}: {} {want}", level(hz) - level(1000.0));
        }
        // Half as much is half of it.
        let [half, _] = [curves(n as f32, 50.0, 0.0)[0], curves(n as f32, 100.0, 0.0)[0]];
        assert!((half[10] - c[10] * 0.5).abs() < 1e-4);
    }

    #[test]
    fn a_speaker_is_heard_first_and_loudest_by_its_own_ear_at_every_rate() {
        for rate in [44_100.0, 48_000.0, 96_000.0] {
            for (room, name) in ROOMS.iter().enumerate().skip(1) {
                for (listener, angle) in [(0.0, 0.0), (1.0, 3.0)] {
                    let mut p = made(&[("room", room as f32), ("listener", listener), ("angle", angle)], rate);
                    let n = (rate * 0.004) as usize;
                    let [l, r] = click(&mut p, 0, (rate * 1.5) as usize);
                    assert!(l.iter().chain(&r).all(|v| v.is_finite()));
                    assert!(energy(&l[..n]) > 1.5 * energy(&r[..n]), "{} at {rate}: {} {}", name, energy(&l[..n]), energy(&r[..n]));
                    let whole = energy(&l) + energy(&r);
                    assert!((0.1..8.0).contains(&whole), "{}: {whole}", name);
                    p.reset();
                    let [l2, r2] = click(&mut p, 1, n);
                    assert!(energy(&r2) > 1.5 * energy(&l2));
                    if rate > 44_100.0 {
                        break;
                    }
                }
                if rate > 44_100.0 && room > 2 {
                    break;
                }
            }
        }
    }

    /// The speakers of every room, both playing the same, are as neutral as the ears on the head allow.
    #[test]
    fn no_room_is_thin_or_boomy() {
        for (room, name) in ROOMS.iter().enumerate().skip(1) {
            for listener in [0.0, 1.0] {
                let mut p = made(&[("room", room as f32), ("listener", listener), ("target", 0.0)], 44_100.0);
                let mut io = vec![vec![0.0; 65_536]; 2];
                io.iter_mut().for_each(|c| c[0] = 1.0);
                p.process(&mut io, 65_536);
                let mut x: Vec<Complex32> = io[0].iter().map(|v| Complex32::new(*v, 0.0)).collect();
                rustfft::FftPlanner::new().plan_fft_forward(x.len()).process(&mut x);
                let octave = |hz: f32| {
                    let bin = |f: f32| (f / 44_100.0 * 65_536.0) as usize;
                    let part = &x[bin(hz * 0.707)..bin(hz * 1.414)];
                    10.0 * (part.iter().map(|v| v.norm_sqr()).sum::<f32>() / part.len() as f32).log10()
                };
                let all = [63.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0].map(|hz| octave(hz) - build::at(&data::data().ears[0], hz));
                let (low, high) = all.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
                assert!(high - low < 13.0, "{} {listener}: {all:.1?}", name);
            }
        }
    }

    #[test]
    fn a_change_comes_from_its_own_thread_and_a_bounce_leaves_it_out() {
        let mut p = made(&[("room", 1.0)], 48_000.0);
        let short = p.tail_samples();
        p.set_param("room", 13.0);
        let start = std::time::Instant::now();
        while p.tail_samples() == short && start.elapsed().as_secs() < 20 {
            p.process(&mut vec![vec![0.1; 480]; 2], 480);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(p.tail_samples() > 48_000);
        let mut p = Headphones::new();
        p.set_offline(true);
        p.prepare(48_000.0, 512, 2);
        let mut io = vec![vec![0.3; 512]; 2];
        p.process(&mut io, 512);
        assert!(io.iter().flatten().all(|v| *v == 0.3) && p.tail_samples() == 0);
        p.set_param("print", 1.0);
        p.prepare(48_000.0, 512, 2);
        p.process(&mut io, 512);
        assert!(io[0][500] != 0.3);
    }
}
