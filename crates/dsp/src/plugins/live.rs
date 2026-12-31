//! What a playing effect tells its window: levels, what came out last, and the values it shows. All of it without a lock, so
//! that the audio thread never waits for a window.

use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};

/// Samples kept of what came out.
const HEARD: usize = 2048;
/// Values of the effect's own.
const VALUES: usize = 32;

/// One playing effect as its window sees it.
pub struct Live {
    id: &'static str,
    track: AtomicU64,
    slot: AtomicUsize,
    rate: AtomicU32,
    /// The loudest sample of each side since the window last looked, before the effect and after it.
    peaks: [[AtomicU32; 2]; 2],
    heard: Box<[AtomicU32]>,
    written: AtomicUsize,
    values: [AtomicU32; VALUES],
    /// What the window asked for, a bit each.
    asked: AtomicU32,
}

static PLAYING: Mutex<Vec<Weak<Live>>> = Mutex::new(Vec::new());

/// The effect `id` that plays in a slot of a track, if one does.
pub fn live(id: &str, track: u64, slot: usize) -> Option<Arc<Live>> {
    let all = PLAYING.lock().unwrap_or_else(PoisonError::into_inner);
    let here = |l: &Arc<Live>| l.id == id && l.track.load(Ordering::Relaxed) == track && l.slot.load(Ordering::Relaxed) == slot;
    all.iter().rev().filter_map(Weak::upgrade).find(here)
}

fn zeros<const N: usize>() -> [AtomicU32; N] {
    std::array::from_fn(|_| AtomicU32::new(0))
}

impl Live {
    pub(crate) fn new(id: &'static str) -> Arc<Self> {
        Arc::new(Self {
            id,
            track: AtomicU64::new(u64::MAX),
            slot: AtomicUsize::new(usize::MAX),
            rate: AtomicU32::new(48_000f32.to_bits()),
            peaks: [zeros(), zeros()],
            heard: (0..HEARD).map(|_| AtomicU32::new(0)).collect(),
            written: AtomicUsize::new(0),
            values: zeros(),
            asked: AtomicU32::new(0),
        })
    }

    /// Has windows find it from here on. Not for the audio thread.
    pub(crate) fn register(self: &Arc<Self>) {
        let mut all = PLAYING.lock().unwrap_or_else(PoisonError::into_inner);
        all.retain(|l| l.strong_count() > 0);
        if !all.iter().any(|l| std::ptr::eq(l.as_ptr(), Arc::as_ptr(self))) {
            all.push(Arc::downgrade(self));
        }
    }

    pub(crate) fn set_place(&self, track: u64, slot: usize) {
        self.track.store(track, Ordering::Relaxed);
        self.slot.store(slot, Ordering::Relaxed);
    }

    pub(crate) fn set_rate(&self, rate: f32) {
        self.rate.store(rate.to_bits(), Ordering::Relaxed);
    }

    pub fn rate(&self) -> f32 {
        f32::from_bits(self.rate.load(Ordering::Relaxed))
    }

    fn take(&self, which: usize) -> [f32; 2] {
        [0, 1].map(|i: usize| crate::gain_to_db(f32::from_bits(self.peaks[which][i].swap(0, Ordering::Relaxed))))
    }

    /// The loudest sample of each side that went in since this was last asked, in dB.
    pub fn take_input_peaks(&self) -> [f32; 2] {
        self.take(0)
    }

    /// The loudest sample of each side that came out since this was last asked, in dB.
    pub fn take_peaks(&self) -> [f32; 2] {
        self.take(1)
    }

    /// How loud what came out last is at `N` frequencies between two, a step of the same ratio apart, in dB: raised by
    /// `tilt` dB an octave above 1 kHz, and lowered below it.
    pub fn spectrum<const N: usize>(&self, [low, high]: [f32; 2], tilt: f32) -> [f32; N] {
        let at = self.written.load(Ordering::Relaxed);
        let heard: Vec<f32> = (0..HEARD).map(|i| f32::from_bits(self.heard[(at + i) % HEARD].load(Ordering::Relaxed))).collect();
        let bins = crate::spectrum::magnitude_db(&heard, HEARD);
        let per_hz = HEARD as f32 / self.rate().max(1.0);
        let hz = |i: f32| low * (high / low).powf(i / (N.max(2) - 1) as f32);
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
            db + tilt * (hz(i as f32) / 1000.0).log2()
        })
    }

    /// One of the values the effect shows, as it was last.
    pub fn value(&self, i: usize) -> f32 {
        self.values.get(i).map_or(0.0, |v| f32::from_bits(v.load(Ordering::Relaxed)))
    }

    /// Asks the effect for its action `what`, from 0 to 31, which it does before its next block.
    pub fn ask(&self, what: u32) {
        self.asked.fetch_or(1 << (what & 31), Ordering::Relaxed);
    }

    /// The actions asked for since the last time.
    pub(crate) fn take_asked(&self) -> impl Iterator<Item = u32> + use<> {
        let bits = self.asked.swap(0, Ordering::Relaxed);
        (0..32).filter(move |b| bits >> b & 1 == 1)
    }

    pub(crate) fn put_values(&self, values: &[f32]) {
        for (to, v) in self.values.iter().zip(values) {
            to.store(v.to_bits(), Ordering::Relaxed);
        }
    }

    fn put_peaks(&self, which: usize, left: &[f32], right: &[f32]) {
        for (peak, side) in self.peaks[which].iter().zip([left, right]) {
            let now = side.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            if now > f32::from_bits(peak.load(Ordering::Relaxed)) {
                peak.store(now.to_bits(), Ordering::Relaxed);
            }
        }
    }

    /// What goes in.
    pub(crate) fn put_input(&self, left: &[f32], right: &[f32]) {
        self.put_peaks(0, left, right);
    }

    /// What came out.
    pub(crate) fn put(&self, left: &[f32], right: &[f32]) {
        self.put_peaks(1, left, right);
        let mut at = self.written.load(Ordering::Relaxed);
        for (l, r) in left.iter().zip(right) {
            self.heard[at % HEARD].store((0.5 * (l + r)).to_bits(), Ordering::Relaxed);
            at = (at + 1) % HEARD;
        }
        self.written.store(at, Ordering::Relaxed);
    }
}
