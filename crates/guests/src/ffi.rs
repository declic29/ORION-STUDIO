//! The C interface of `cpp/guests.cpp`.

use crate::{Kind, METERS};
use std::ptr::NonNull;

#[repr(C)]
struct Raw {
    _private: [u8; 0],
}

unsafe extern "C" {
    fn orion_guest_new(kind: i32) -> *mut Raw;
    fn orion_guest_free(g: *mut Raw);
    fn orion_guest_prepare(g: *mut Raw, rate: f64, block: i32, channels: i32) -> i32;
    fn orion_guest_reset(g: *mut Raw);
    fn orion_guest_set(g: *mut Raw, index: i32, value: f32);
    fn orion_guest_process(g: *mut Raw, l: *mut f32, r: *mut f32, kl: *const f32, kr: *const f32, frames: i32);
    fn orion_guest_latency(g: *const Raw) -> i32;
    fn orion_guest_tail(g: *const Raw) -> f64;
    fn orion_guest_tempo(g: *mut Raw, bpm: f64);
    fn orion_guest_act(g: *mut Raw, what: i32);
    fn orion_guest_meters(g: *const Raw, out: *mut f32, n: i32);
}

/// One of them, for one or two channels.
pub struct Guest {
    raw: NonNull<Raw>,
    ready: bool,
    channels: usize,
}

// SAFETY: it holds nothing of the thread that made it, and only `self` reaches it.
unsafe impl Send for Guest {}

impl Drop for Guest {
    fn drop(&mut self) {
        // SAFETY: the pointer is from `orion_guest_new`, and nothing uses it after this.
        unsafe { orion_guest_free(self.raw.as_ptr()) }
    }
}

impl Guest {
    /// `None` when there is no memory for it.
    pub fn new(kind: Kind) -> Option<Self> {
        // SAFETY: takes a number; a null pointer means it failed.
        NonNull::new(unsafe { orion_guest_new(kind as i32) }).map(|raw| Self { raw, ready: false, channels: 0 })
    }

    /// Makes it ready, with the parameters it has. Not for the audio thread.
    pub fn prepare(&mut self, rate: f64, block: usize, channels: usize) {
        let block = i32::try_from(block.max(1)).unwrap_or(i32::MAX);
        self.channels = channels.clamp(1, 2);
        // SAFETY: the pointer is from `orion_guest_new` and lives as long as `self`.
        self.ready = unsafe { orion_guest_prepare(self.raw.as_ptr(), rate, block, self.channels as i32) } == 1;
    }

    pub fn reset(&mut self) {
        if self.ready {
            // SAFETY: as in `prepare`.
            unsafe { orion_guest_reset(self.raw.as_ptr()) }
        }
    }

    /// Sets parameter `index` of its list; one that isn't there does nothing.
    pub fn set(&mut self, index: usize, value: f32) {
        let Ok(index) = i32::try_from(index) else { return };
        // SAFETY: as in `prepare`; the index is checked there.
        unsafe { orion_guest_set(self.raw.as_ptr(), index, value) }
    }

    /// Plays the frames that all of them have, in place. `key`: what listens in place of the sound itself.
    pub fn process(&mut self, left: &mut [f32], right: Option<&mut [f32]>, key: Option<(&[f32], &[f32])>) {
        if !self.ready || (self.channels == 2) != right.is_some() {
            return;
        }
        let mut frames = right.as_ref().map_or(left.len(), |r| r.len().min(left.len()));
        if let Some((l, r)) = key {
            frames = frames.min(l.len()).min(r.len());
        }
        let Ok(frames) = i32::try_from(frames) else { return };
        let right = right.map_or(std::ptr::null_mut(), <[f32]>::as_mut_ptr);
        let (kl, kr) = key.map_or((std::ptr::null(), std::ptr::null()), |(l, r)| (l.as_ptr(), r.as_ptr()));
        // SAFETY: as in `prepare`; every slice holds at least `frames` values, those written to overlap no other, and what isn't
        // there is null, which is allowed.
        unsafe { orion_guest_process(self.raw.as_ptr(), left.as_mut_ptr(), right, kl, kr, frames) }
    }

    /// By how many samples it holds the sound back.
    pub fn latency(&self) -> usize {
        // SAFETY: as in `prepare`; it only reads.
        if self.ready { usize::try_from(unsafe { orion_guest_latency(self.raw.as_ptr()) }).unwrap_or(0) } else { 0 }
    }

    /// How long it sounds on after its input, in seconds.
    pub fn tail(&self) -> f64 {
        // SAFETY: as in `prepare`; it only reads.
        if self.ready { unsafe { orion_guest_tail(self.raw.as_ptr()) } } else { 0.0 }
    }

    /// The session's tempo.
    pub fn tempo(&mut self, bpm: f64) {
        // SAFETY: as in `prepare`.
        unsafe { orion_guest_tempo(self.raw.as_ptr(), bpm) }
    }

    /// Something its window asks for.
    pub fn act(&mut self, what: i32) {
        // SAFETY: as in `prepare`.
        unsafe { orion_guest_act(self.raw.as_ptr(), what) }
    }

    pub fn meters(&self) -> [f32; METERS] {
        let mut m = [0.0; METERS];
        // SAFETY: as in `prepare`; `m` has room for `METERS` values.
        unsafe { orion_guest_meters(self.raw.as_ptr(), m.as_mut_ptr(), METERS as i32) }
        m
    }
}
