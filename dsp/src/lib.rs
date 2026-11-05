//! Grama Master DSP core: classic mastering chain. Pure std, no allocations in the audio path.
pub mod biquad;
pub mod chain;
pub mod colour;
pub mod eq;
pub mod glue;
pub mod input;
pub mod limiter;
pub mod meter;
pub mod oversample;
pub mod stereo;
pub mod tape;
pub mod vintage;

pub use chain::{Chain, ChainSettings};
pub use meter::{Readings, SharedMeters};

#[inline]
pub fn db_to_lin(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}
#[inline]
pub fn lin_to_db(x: f64) -> f64 {
    20.0 * x.max(1e-12).log10()
}
