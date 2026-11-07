//! EQ modelled on the Neve 1084 channel EQ (Grass Master, hardware adaptation). Sources and
//! assumptions: docs/HARDWARE_REFERENCES.md.
//!
//! From the AMS Neve 1073/1084 user manual (issue 5.1): three bands plus two filters.
//! * Low shelf, +-16 dB, 35, 60, 110, 220 Hz.
//! * Mid peak, +-18 dB, 360, 700, 1600, 3200, 4800, 7200 Hz, fixed Q, with a "Hi Q" switch (1084).
//! * High shelf, +-16 dB, 10, 12, 16 kHz.
//! * High pass, 18 dB/octave, 45, 70, 160, 360 Hz. Low pass, 18 dB/octave, 6, 8, 10, 14, 18 kHz.
//! The 1084 has ONE mid band, not two: the earlier four band layout of Grass Master is gone.
//! Frequencies from the host snap to the nearest position.
//!
//! Assumed (no published measurement): the mid Q per position and the Hi Q factor, and the shape
//! of the shelves (RBJ slope 1, which also gives the slight overshoot of the originals at large
//! gains). Q follows the inductor circuit: the low bands switch both L and C (about constant Q),
//! the upper bands switch only C with constant L, so Q grows with frequency (GroupDIY thread on the
//! 1073 inductors). Hi Q: a 7.5 k resistor over the 2.7 k damping resistor gives 1.36 times the Q.
//! The filters are bilinear, so near the Nyquist frequency their slope is steeper than the analog 18 dB per
//! octave (the 10 kHz low pass is 41 dB down at 20 kHz at 48 kHz, not 18). A flat setting is bit exact.
use crate::biquad::{Biquad, Coeffs};
use std::f64::consts::PI;

pub const LF_HZ: [f64; 4] = [35.0, 60.0, 110.0, 220.0];
pub const MID_HZ: [f64; 6] = [360.0, 700.0, 1600.0, 3200.0, 4800.0, 7200.0];
pub const HF_HZ: [f64; 3] = [10000.0, 12000.0, 16000.0];
pub const HPF_HZ: [f64; 4] = [45.0, 70.0, 160.0, 360.0];
pub const LPF_HZ: [f64; 5] = [18000.0, 14000.0, 10000.0, 8000.0, 6000.0];
/// Mid band Q per position (assumed, see module docs).
pub const MID_Q: [f64; 6] = [1.2, 1.2, 1.2, 1.2, 1.8, 2.7];
pub const HI_Q_FACTOR: f64 = 2.7 / (2.7 * 7.5 / (2.7 + 7.5));

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EqSettings {
    pub enabled: bool,
    /// +-16 dB.
    pub lf_db: f64,
    pub lf_hz: f64,
    /// +-18 dB.
    pub mid_db: f64,
    pub mid_hz: f64,
    pub mid_hiq: bool,
    /// +-16 dB.
    pub hf_db: f64,
    pub hf_hz: f64,
    /// 0 = off, otherwise snapped to 45, 70, 160 or 360 Hz.
    pub hpf_hz: f64,
    /// 0 = off, otherwise snapped to 6, 8, 10, 14 or 18 kHz.
    pub lpf_hz: f64,
}
impl Default for EqSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            lf_db: 0.0,
            lf_hz: 60.0,
            mid_db: 0.0,
            mid_hz: 1600.0,
            mid_hiq: false,
            hf_db: 0.0,
            hf_hz: 12000.0,
            hpf_hz: 0.0,
            lpf_hz: 0.0,
        }
    }
}

fn nearest(stops: &[f64], v: f64) -> usize {
    let mut best = 0;
    let mut d = f64::MAX;
    for (i, s) in stops.iter().enumerate() {
        let e = (v.max(1e-9).ln() - s.ln()).abs();
        if e < d {
            d = e;
            best = i;
        }
    }
    best
}

/// First order sections for the third order (18 dB/octave) filters.
fn hp1(fs: f64, f: f64) -> Coeffs {
    let k = (PI * f.min(fs * 0.45) / fs).tan();
    let b0 = 1.0 / (1.0 + k);
    Coeffs { b0, b1: -b0, b2: 0.0, a1: (k - 1.0) / (1.0 + k), a2: 0.0 }
}
fn lp1(fs: f64, f: f64) -> Coeffs {
    let k = (PI * f.min(fs * 0.45) / fs).tan();
    let b0 = k / (1.0 + k);
    Coeffs { b0, b1: b0, b2: 0.0, a1: (k - 1.0) / (1.0 + k), a2: 0.0 }
}

/// Magnitude response in dB of the settings at `f` Hz (what `Eq::set` builds), for the editor curve.
pub fn response_db(s: &EqSettings, fs: f64, f: f64) -> f64 {
    if !s.enabled {
        return 0.0;
    }
    let mi = nearest(&MID_HZ, s.mid_hz);
    let q = MID_Q[mi] * if s.mid_hiq { HI_Q_FACTOR } else { 1.0 };
    let mut g = Coeffs::low_shelf(fs, LF_HZ[nearest(&LF_HZ, s.lf_hz)], s.lf_db.clamp(-16.0, 16.0)).magnitude_db(fs, f)
        + Coeffs::peaking(fs, MID_HZ[mi], q, s.mid_db.clamp(-18.0, 18.0)).magnitude_db(fs, f)
        + Coeffs::high_shelf(fs, HF_HZ[nearest(&HF_HZ, s.hf_hz)], s.hf_db.clamp(-16.0, 16.0)).magnitude_db(fs, f);
    if s.hpf_hz > 0.0 {
        let h = HPF_HZ[nearest(&HPF_HZ, s.hpf_hz)];
        g += Coeffs::highpass(fs, h, 1.0).magnitude_db(fs, f) + hp1(fs, h).magnitude_db(fs, f);
    }
    if s.lpf_hz > 0.0 {
        let l = LPF_HZ[nearest(&LPF_HZ, s.lpf_hz)];
        g += Coeffs::lowpass(fs, l, 1.0).magnitude_db(fs, f) + lp1(fs, l).magnitude_db(fs, f);
    }
    g
}

pub struct Eq {
    fs: f64,
    last: Option<EqSettings>,
    /// lf shelf, mid peak, hf shelf.
    bands: [[Biquad; 2]; 3],
    active: [bool; 3],
    /// high pass: biquad (Q 1) + one pole; low pass likewise.
    hp: [[Biquad; 2]; 2],
    lp: [[Biquad; 2]; 2],
    hp_on: bool,
    lp_on: bool,
}

impl Eq {
    pub fn new(fs: f64) -> Self {
        let id = Biquad::new(Coeffs::IDENTITY);
        Self { fs, last: None, bands: [[id; 2]; 3], active: [false; 3], hp: [[id; 2]; 2], lp: [[id; 2]; 2], hp_on: false, lp_on: false }
    }
    pub fn reset(&mut self) {
        self.bands.iter_mut().flatten().for_each(Biquad::reset);
        self.hp.iter_mut().flatten().for_each(Biquad::reset);
        self.lp.iter_mut().flatten().for_each(Biquad::reset);
    }
    pub fn set(&mut self, s: &EqSettings) {
        if self.last == Some(*s) {
            return;
        }
        let fs = self.fs;
        let mi = nearest(&MID_HZ, s.mid_hz);
        let q = MID_Q[mi] * if s.mid_hiq { HI_Q_FACTOR } else { 1.0 };
        let lf = s.lf_db.clamp(-16.0, 16.0);
        let mid = s.mid_db.clamp(-18.0, 18.0);
        let hf = s.hf_db.clamp(-16.0, 16.0);
        let coeffs = [
            Coeffs::low_shelf(fs, LF_HZ[nearest(&LF_HZ, s.lf_hz)], lf),
            Coeffs::peaking(fs, MID_HZ[mi], q, mid),
            Coeffs::high_shelf(fs, HF_HZ[nearest(&HF_HZ, s.hf_hz)], hf),
        ];
        let gains = [lf, mid, hf];
        for i in 0..3 {
            let now = s.enabled && gains[i].abs() >= 0.01;
            if now && !self.active[i] {
                self.bands[i].iter_mut().for_each(Biquad::reset);
            }
            self.active[i] = now;
            self.bands[i].iter_mut().for_each(|b| b.set(coeffs[i]));
        }
        let hp_now = s.enabled && s.hpf_hz > 0.0;
        if hp_now {
            let f = HPF_HZ[nearest(&HPF_HZ, s.hpf_hz)];
            let (a, b) = (Coeffs::highpass(fs, f, 1.0), hp1(fs, f));
            for c in 0..2 {
                self.hp[0][c].set(a);
                self.hp[1][c].set(b);
            }
            if !self.hp_on {
                self.hp.iter_mut().flatten().for_each(Biquad::reset);
            }
        }
        self.hp_on = hp_now;
        let lp_now = s.enabled && s.lpf_hz > 0.0;
        if lp_now {
            let f = LPF_HZ[nearest(&LPF_HZ, s.lpf_hz)];
            let (a, b) = (Coeffs::lowpass(fs, f, 1.0), lp1(fs, f));
            for c in 0..2 {
                self.lp[0][c].set(a);
                self.lp[1][c].set(b);
            }
            if !self.lp_on {
                self.lp.iter_mut().flatten().for_each(Biquad::reset);
            }
        }
        self.lp_on = lp_now;
        self.last = Some(*s);
    }
    #[inline]
    pub fn process(&mut self, mut l: f64, mut r: f64) -> (f64, f64) {
        if self.hp_on {
            l = { let a = self.hp[0][0].process(l); self.hp[1][0].process(a) };
            r = { let a = self.hp[0][1].process(r); self.hp[1][1].process(a) };
        }
        for i in 0..3 {
            if self.active[i] {
                l = self.bands[i][0].process(l);
                r = self.bands[i][1].process(r);
            }
        }
        if self.lp_on {
            l = { let a = self.lp[0][0].process(l); self.lp[1][0].process(a) };
            r = { let a = self.lp[0][1].process(r); self.lp[1][1].process(a) };
        }
        (l, r)
    }
}
