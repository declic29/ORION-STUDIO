//! The C interface of `cpp/preamp.cpp`.

use std::ptr::NonNull;
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};
use std::time::Duration;

#[repr(C)]
struct Raw {
    _private: [u8; 0],
}

/// How it is set. The switches are 0 or 1.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub input_db: f64,
    pub drive_db: f64,
    pub output_db: f64,
    pub load_ohms: f64,
    /// 0 to 1.
    pub mix: f64,
    pub astria: i32,
    pub other_wiring: i32,
    pub transformers: i32,
    /// 1, 2, 4 or 8.
    pub oversampling: i32,
    pub noise: i32,
    pub inverted: i32,
    pub auto_level: i32,
}

unsafe extern "C" {
    fn orion_preamp_new() -> *mut Raw;
    fn orion_preamp_free(p: *mut Raw);
    fn orion_preamp_prepare(p: *mut Raw, rate: f64, s: *const Settings) -> i32;
    fn orion_preamp_reset(p: *mut Raw);
    fn orion_preamp_set(p: *mut Raw, s: *const Settings);
    fn orion_preamp_service(p: *mut Raw);
    fn orion_preamp_latency(p: *const Raw) -> i32;
    fn orion_preamp_auto_level(p: *const Raw) -> f64;
    fn orion_preamp_process(p: *mut Raw, left: *mut f32, right: *mut f32, frames: i32);
}

/// The C++ object, for the one that plays it and the thread that builds its circuits.
struct Unit {
    raw: NonNull<Raw>,
    /// Held while `orion_preamp_service` runs, and by `prepare`.
    building: Mutex<()>,
}

// SAFETY: it holds nothing of the thread that made it. Only `Preamp`, which isn't `Sync`, calls what plays and changes it, and
// `orion_preamp_service` may run beside those: they hand circuits over by atomics (`pending` and `retired` in Preamp.h).
unsafe impl Send for Unit {}
// SAFETY: as above.
unsafe impl Sync for Unit {}

impl Unit {
    /// Builds the circuit that was asked for, if one was.
    fn service(&self) {
        let _turn = self.building.lock().unwrap_or_else(PoisonError::into_inner);
        // SAFETY: the pointer lives as long as `self`, and the lock keeps `prepare` and another call of this away.
        unsafe { orion_preamp_service(self.raw.as_ptr()) }
    }
}

impl Drop for Unit {
    fn drop(&mut self) {
        // SAFETY: the pointer is from `orion_preamp_new`, and nothing uses it after this.
        unsafe { orion_preamp_free(self.raw.as_ptr()) }
    }
}

/// The units whose circuits are built by the thread that is kept for it: the audio thread doesn't have the time.
static UNITS: Mutex<Vec<Weak<Unit>>> = Mutex::new(Vec::new());

fn builder() -> Option<&'static std::thread::Thread> {
    static BUILDER: OnceLock<Option<std::thread::Thread>> = OnceLock::new();
    BUILDER.get_or_init(|| std::thread::Builder::new().name("preamp".into()).spawn(build_all).ok().map(|h| h.thread().clone())).as_ref()
}

fn build_all() {
    loop {
        let units: Vec<Arc<Unit>> = {
            let mut all = UNITS.lock().unwrap_or_else(PoisonError::into_inner);
            all.retain(|u| u.strong_count() > 0);
            all.iter().filter_map(Weak::upgrade).collect()
        };
        if units.is_empty() {
            std::thread::park();
            continue;
        }
        units.iter().for_each(|u| u.service());
        drop(units);
        std::thread::sleep(Duration::from_millis(15));
    }
}

/// One preamp, for one or two channels.
pub struct Preamp {
    unit: Arc<Unit>,
    /// It builds its circuits as it plays.
    here: bool,
    _not_sync: std::marker::PhantomData<std::cell::Cell<()>>,
}

impl Preamp {
    /// `None` when there is no memory for it.
    pub fn new() -> Option<Self> {
        // SAFETY: takes nothing; a null pointer means it failed.
        let raw = NonNull::new(unsafe { orion_preamp_new() })?;
        Some(Self { unit: Arc::new(Unit { raw, building: Mutex::new(()) }), here: true, _not_sync: std::marker::PhantomData })
    }

    fn raw(&self) -> *mut Raw {
        self.unit.raw.as_ptr()
    }

    /// Makes it ready for a sample rate; `offline`, it builds its circuits as it plays, else a thread of its own does. Not
    /// for the audio thread. False when there is no memory for it: it then leaves the sound alone.
    pub fn prepare(&mut self, rate: f64, settings: &Settings, offline: bool) -> bool {
        self.here = offline || builder().is_none();
        let ready = {
            let _turn = self.unit.building.lock().unwrap_or_else(PoisonError::into_inner);
            // SAFETY: the pointer is from `orion_preamp_new` and lives as long as `self`, and the builder isn't at it.
            unsafe { orion_preamp_prepare(self.raw(), rate, settings) != 0 }
        };
        let mut all = UNITS.lock().unwrap_or_else(PoisonError::into_inner);
        all.retain(|u| u.strong_count() > 0 && !std::ptr::eq(u.as_ptr(), Arc::as_ptr(&self.unit)));
        if !self.here {
            all.push(Arc::downgrade(&self.unit));
            drop(all);
            if let Some(b) = builder() {
                b.unpark();
            }
        }
        ready
    }

    pub fn reset(&mut self) {
        // SAFETY: as in `prepare`; what it hands over to the builder it hands over by an atomic.
        unsafe { orion_preamp_reset(self.raw()) }
    }

    /// How it is set from the next frame on. Another circuit fades in once it is built.
    pub fn set(&mut self, settings: &Settings) {
        // SAFETY: as in `prepare`; it only reads `settings`, which has the layout of `OrionPreampSettings`.
        unsafe { orion_preamp_set(self.raw(), settings) }
    }

    /// By how many samples it holds the sound back, whatever it is set to.
    pub fn latency(&self) -> usize {
        // SAFETY: as in `prepare`; it only reads.
        usize::try_from(unsafe { orion_preamp_latency(self.raw()) }).unwrap_or(0)
    }

    /// What keeping the level adds now, in dB.
    pub fn auto_level_db(&self) -> f32 {
        // SAFETY: as in `prepare`; it reads an atomic.
        unsafe { orion_preamp_auto_level(self.raw()) as f32 }
    }

    /// Plays the frames both channels have, in place.
    pub fn process(&mut self, left: &mut [f32], right: Option<&mut [f32]>) {
        let frames = right.as_ref().map_or(left.len(), |r| r.len().min(left.len()));
        let Ok(frames) = i32::try_from(frames) else { return };
        if self.here {
            // The circuit that one before it is done with can go, and the next one come.
            self.unit.service();
        }
        let right = right.map_or(std::ptr::null_mut(), <[f32]>::as_mut_ptr);
        // SAFETY: as in `prepare`; both slices hold at least `frames` values and don't overlap, and a null right channel is
        // allowed.
        unsafe { orion_preamp_process(self.raw(), left.as_mut_ptr(), right, frames) }
    }
}
