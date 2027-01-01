//! Effects of other authors, played by their own code inside the app: Tube Channel and This Is The Voice (MIT) and the chain
//! of Open Mastering Studio and Skunk (AGPL-3.0). See this crate's README. The web build has none of them, but the meter of ROSS VU
//! (GPL-3.0-or-later), which is written in Rust.

pub mod ross_vu;

#[cfg(not(target_arch = "wasm32"))]
#[allow(unsafe_code)]
mod ffi;

#[cfg(not(target_arch = "wasm32"))]
pub use ffi::Guest;

/// How many values a guest's window can read.
pub const METERS: usize = 32;

/// Which one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    TubeChannel = 0,
    Voice = 1,
    Mastering = 2,
    Skunk = 3,
}
