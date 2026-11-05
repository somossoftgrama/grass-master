//! Vintage colour stage with three voicings. They run at twice the sample rate inside `Colour`
//! (plain tanh, flat response) and do nothing at zero drive.
//!
//! * `Console`: transformer style. The lows saturate much earlier than the mids and highs, so the
//!   bass thickens and the top stays clean.
//! * `Tube`: asymmetric curve with a bias, so the second harmonic dominates. The deep lows stay
//!   out of the nonlinearity to keep it from turning muddy.
//! * `Tape`: pre emphasis, saturation, exact de emphasis. Small signals pass flat, loud lows and
//!   highs are compressed and darkened like on a real machine.
use crate::biquad::{Biquad, Coeffs, BUTTERWORTH_Q};
use crate::db_to_lin;
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VintageMode {
    Console,
    Tube,
    Tape,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VintageSettings {
    pub enabled: bool,
    pub mode: VintageMode,
    /// 0 to 18 dB.
    pub drive_db: f64,
    /// Parallel mix, 0 = dry, 1 = fully processed.
    pub mix: f64,
}
impl Default for VintageSettings {
    fn default() -> Self {
        Self { enabled: false, mode: VintageMode::Console, drive_db: 0.0, mix: 1.0 }
    }
}

/// `tanh(u + b) - tanh(b)` scaled so the slope at the origin is exactly one.
#[inline]
fn shape(u: f64, b: f64) -> f64 {
    let tb = b.tanh();
    ((u + b).tanh() - tb) / (1.0 - tb * tb)
}

const XOVER_HZ: f64 = 180.0;
const TUBE_HP_HZ: f64 = 60.0;
const DC_HZ: f64 = 2.0;

pub struct Vintage {
    fs: f64,
    s: VintageSettings,
    ready: bool,
    // gains and bias for the two paths
    g_a: f64,
    g_b: f64,
    bias: f64,
    split: [[Biquad; 2]; 2],
    pre_lo: [Biquad; 2],
    pre_hi: [Biquad; 2],
    de_lo: [Biquad; 2],
    de_hi: [Biquad; 2],
    dc_r: f64,
    dc_x: [f64; 2],
    dc_y: [f64; 2],
}

impl Vintage {
    pub fn new(fs: f64) -> Self {
        let id = Biquad::new(Coeffs::IDENTITY);
        Self {
            fs: 2.0 * fs,
            s: VintageSettings::default(),
            ready: false,
            g_a: 1.0,
            g_b: 1.0,
            bias: 0.0,
            split: [[id; 2]; 2],
            pre_lo: [id; 2],
            pre_hi: [id; 2],
            de_lo: [id; 2],
            de_hi: [id; 2],
            dc_r: 1.0 - 2.0 * PI * DC_HZ / (2.0 * fs),
            dc_x: [0.0; 2],
            dc_y: [0.0; 2],
        }
    }

    pub fn reset(&mut self) {
        self.dc_x = [0.0; 2];
        self.dc_y = [0.0; 2];
        self.split.iter_mut().flatten().for_each(Biquad::reset);
        for b in [&mut self.pre_lo, &mut self.pre_hi, &mut self.de_lo, &mut self.de_hi] {
            b.iter_mut().for_each(Biquad::reset);
        }
    }

    pub fn set(&mut self, s: &VintageSettings) {
        if self.ready && self.s == *s {
            return;
        }
        let d = s.drive_db.clamp(0.0, 18.0);
        match s.mode {
            VintageMode::Console => {
                // lows get 6 dB more drive, mids and highs 8 dB less (never below unity)
                self.g_a = db_to_lin(d + 6.0 * (d / 18.0));
                self.g_b = db_to_lin((d - 8.0).max(0.0));
                self.bias = 0.03 * d / 18.0;
                let lp = Coeffs::lowpass(self.fs, XOVER_HZ, BUTTERWORTH_Q);
                self.split.iter_mut().flatten().for_each(|x| x.set(lp));
            }
            VintageMode::Tube => {
                self.g_a = db_to_lin(d);
                self.g_b = 1.0;
                // the bias rises with the drive so the second harmonic keeps winning over the third
                self.bias = (0.30 + 0.20 * d / 18.0).min(0.5);
                let lp = Coeffs::lowpass(self.fs, TUBE_HP_HZ, BUTTERWORTH_Q);
                self.split.iter_mut().flatten().for_each(|x| x.set(lp));
            }
            VintageMode::Tape => {
                self.g_a = db_to_lin(d);
                self.g_b = 1.0;
                self.bias = 0.012 * d / 3.0;
                // emphasis grows with drive: up to +9 dB lows at 90 Hz, +12 dB highs at 6 kHz
                let (lo, hi) = (9.0 * d / 18.0, 12.0 * d / 18.0);
                self.pre_lo.iter_mut().for_each(|x| x.set(Coeffs::low_shelf(self.fs, 90.0, lo)));
                self.pre_hi.iter_mut().for_each(|x| x.set(Coeffs::high_shelf(self.fs, 6000.0, hi)));
                self.de_lo.iter_mut().for_each(|x| x.set(Coeffs::low_shelf(self.fs, 90.0, -lo)));
                self.de_hi.iter_mut().for_each(|x| x.set(Coeffs::high_shelf(self.fs, 6000.0, -hi)));
            }
        }
        self.s = *s;
        self.ready = true;
    }

    #[inline]
    fn sat_a(&mut self, _ch: usize, x: f64) -> f64 {
        shape(x * self.g_a, self.bias) / self.g_a
    }
    #[inline]
    fn sat_b(&mut self, _ch: usize, x: f64) -> f64 {
        shape(x * self.g_b, 0.0) / self.g_b
    }

    #[inline]
    fn ch(&mut self, ch: usize, x: f64) -> f64 {
        let y = match self.s.mode {
            VintageMode::Console => {
                let lo = {
                    let t = self.split[ch][0].process(x);
                    self.split[ch][1].process(t)
                };
                let hi = x - lo;
                self.sat_a(ch, lo) + self.sat_b(ch, hi)
            }
            VintageMode::Tube => {
                let lo = {
                    let t = self.split[ch][0].process(x);
                    self.split[ch][1].process(t)
                };
                let hi = x - lo;
                lo + self.sat_a(ch, hi)
            }
            VintageMode::Tape => {
                let e = self.pre_hi[ch].process(self.pre_lo[ch].process(x));
                let y = self.sat_a(ch, e);
                self.de_lo[ch].process(self.de_hi[ch].process(y))
            }
        };
        // block DC (the tube bias and the tape asymmetry create a little)
        let out = y - self.dc_x[ch] + self.dc_r * self.dc_y[ch];
        self.dc_x[ch] = y;
        self.dc_y[ch] = out;
        out
    }

    /// True when the stage changes the signal.
    pub fn active(&self) -> bool {
        self.s.enabled && self.s.drive_db >= 0.05
    }

    /// One sample pair at twice the base rate.
    #[inline]
    pub fn process_os(&mut self, l: f64, r: f64) -> (f64, f64) {
        if !self.active() {
            return (l, r);
        }
        let (wl, wr) = (self.ch(0, l), self.ch(1, r));
        let m = self.s.mix;
        (l * (1.0 - m) + wl * m, r * (1.0 - m) + wr * m)
    }
}
