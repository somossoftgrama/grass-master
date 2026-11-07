//! Era Console: the fixed, always on colour of a 1970s transformer coupled console (Neve 1073/1084
//! channel path). It replaces the old switchable Vintage stage: there is no switch and no control.
//! The only way to push it is the input trim in front of it.
//!
//! What it is, and where every number comes from (docs/HARDWARE_REFERENCES.md):
//! * Level alignment: 0 dBu = -18 dBFS (the same as the glue threshold). The hardware is clean to
//!   +26 dBu (AMS Neve: "maximum output >+26 dBu", electronics clip first), so full scale (+18 dBu)
//!   sits 8 dB under the clip point and the stage is subtle until the trim pushes it.
//! * Class A amplifier: second and third harmonic with a soft clip at +26 dBu. Calibrated to the
//!   published distortion: not more than 0.07 % from 50 Hz to 10 kHz at +20 dBu output (AMS Neve),
//!   under 0.02 % at 1 kHz (1073SPX sheet). The model gives 0.028 % at +20 dBu and 0.009 % at +4 dBu.
//! * Transformer: the core flux is the integral of the voltage, so for a given level the flux (and the
//!   distortion) grows as the frequency falls. A leaky integrator gives the flux; the gain falls as
//!   `1 / (1 + k flux^2)`, which makes odd harmonics that rise toward the low end and collapse
//!   (never blow up) on subsonic content. The magnitude is set by the same 0.07 % at 50 Hz, +20 dBu
//!   limit, so it is an upper bound; at 20 Hz and +26 dBu it gives about 1.2 % third harmonic
//!   ("the output transformer will saturate a little above +26 dBu at 20 Hz", Gearspace). The
//!   1/f scaling is the physics, not a measurement.
//! * Coupling: first order high pass at 3 Hz (no DC through a transformer), 0.1 dB down at 20 Hz
//!   (the sheet allows +-0.25 dB from 20 Hz to 20 kHz).
//! Not modelled: the 40 kHz bandwidth limit (above the Nyquist frequency), noise (-83 dBu), channel
//! crosstalk and the pre amp gain staging.
use crate::db_to_lin;
use std::f64::consts::PI;

/// 0 dBu in dBFS.
pub const ZERO_DBU_DBFS: f64 = -18.0;
/// Clip point (+26 dBu) as a linear amplitude.
fn clip_amp() -> f64 {
    db_to_lin(26.0 + ZERO_DBU_DBFS)
}
const A2: f64 = 8.0e-4;
const A3: f64 = 3.2e-3;
const CLIP_P: f64 = 12.0;
/// Flux reference frequency (Hz): the flux of a tone of amplitude A at f is A * F_REF / f.
const F_REF: f64 = 20.0;
const FLUX_LEAK_HZ: f64 = 1.0;
const KAPPA: f64 = 7.9e-3;
const COUPLING_HZ: f64 = 3.0;

#[derive(Clone, Copy, Default)]
struct Chan {
    prev: f64,
    flux: f64,
    quad_dc: f64,
    hp_x: f64,
    hp_y: f64,
}

pub struct EraConsole {
    c: [Chan; 2],
    a_c: f64,
    flux_gain: f64,
    flux_leak: f64,
    dc_a: f64,
    hp_r: f64,
}

impl EraConsole {
    pub fn new(fs: f64) -> Self {
        Self {
            c: [Chan::default(); 2],
            a_c: clip_amp(),
            flux_gain: 0.5 * 2.0 * PI * F_REF / fs,
            flux_leak: 1.0 - 2.0 * PI * FLUX_LEAK_HZ / fs,
            dc_a: 1.0 - (-2.0 * PI * 10.0 / fs).exp(),
            hp_r: 1.0 - 2.0 * PI * COUPLING_HZ / fs,
        }
    }
    pub fn reset(&mut self) {
        self.c = [Chan::default(); 2];
    }

    #[inline]
    fn ch(&mut self, i: usize, x: f64) -> f64 {
        let x = if x.is_finite() { x } else { 0.0 };
        let s = &mut self.c[i];
        // Transformer: flux and the gain it costs.
        s.flux = s.flux * self.flux_leak + (s.prev + x) * self.flux_gain;
        s.prev = x;
        let g = 1.0 / (1.0 + KAPPA * s.flux * s.flux);
        // Class A amplifier on the (normalised) signal.
        let u = x * g / self.a_c;
        let q = u * u;
        s.quad_dc += (q - s.quad_dc) * self.dc_a;
        let v = u + A2 * (q - s.quad_dc) - A3 * q * u;
        let y = self.a_c * v / (1.0 + v.abs().powf(CLIP_P)).powf(1.0 / CLIP_P);
        // Coupling: no DC.
        let out = y - s.hp_x + self.hp_r * s.hp_y;
        s.hp_x = y;
        s.hp_y = out;
        out
    }

    #[inline]
    pub fn process(&mut self, l: f64, r: f64) -> (f64, f64) {
        (self.ch(0, l), self.ch(1, r))
    }
}
