//! The engine of [ORION Vintage Preamp](https://github.com/declic29/Nova-Astria-AMP-Modeler): the circuits of a transistor
//! preamp (NOVA) and of one with a discrete operational amplifier (ASTRIA), worked out part by part. AGPL-3.0; see this
//! crate's README. The web build has none of it.

#[cfg(not(target_arch = "wasm32"))]
#[allow(unsafe_code)]
mod ffi;

#[cfg(not(target_arch = "wasm32"))]
pub use ffi::{Preamp, Settings};
