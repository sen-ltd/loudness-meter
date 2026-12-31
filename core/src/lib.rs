//! Loudness (ITU-R BS.1770-4, EBU Tech 3341 / 3342) and true peak, without dependencies.

pub mod filter;
pub mod meter;
pub mod truepeak;
pub mod wav;

#[cfg(target_arch = "wasm32")]
mod wasm;

pub use meter::{Meter, Report};
