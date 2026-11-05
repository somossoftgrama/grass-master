use crate::biquad::{Biquad, Coeffs, BUTTERWORTH_Q};
use crate::db_to_lin;
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TapeSettings {
    pub enabled: bool,
    pub drive_db: f64,
    /// Top end roll off (Hz). 20000 = open.
    pub tone_hz: f64,
    /// Low "head bump" boost around 70 Hz.
    pub bump_db: f64,
    pub mix: f64,
}
impl Default for TapeSettings {
    fn default() -> Self {
        Self { enabled: true, drive_db: 0.0, tone_hz: 16000.0, bump_db: 0.0, mix: 1.0 }
    }
}

#[inline]
fn lncosh(x: f64) -> f64 {
    let a = x.abs();
    a + (-2.0 * a).exp().ln_1p() - std::f64::consts::LN_2
}

/// Tape style saturation: first order antiderivative anti-aliased tanh with a slight asymmetry,
/// head bump, top roll off and DC blocker. Zero latency, no oversampling.
pub struct Tape {
    fs: f64,
    s: TapeSettings,
    ready: bool,
    g: f64,
    bias: f64,
    x1: [f64; 2],
    bump: [Biquad; 2],
    lp: [[Biquad; 2]; 2],
    dc_r: f64,
    dc_x: [f64; 2],
    dc_y: [f64; 2],
}

impl Tape {
    pub fn new(fs: f64) -> Self {
        Self {
            fs,
            s: TapeSettings::default(),
            ready: false,
            g: 1.0,
            bias: 0.0,
            x1: [0.0; 2],
            bump: [Biquad::new(Coeffs::IDENTITY); 2],
            lp: [[Biquad::new(Coeffs::IDENTITY); 2]; 2],
            dc_r: 1.0 - 2.0 * PI * 5.0 / fs,
            dc_x: [0.0; 2],
            dc_y: [0.0; 2],
        }
    }
    pub fn reset(&mut self) {
        self.x1 = [0.0; 2];
        self.dc_x = [0.0; 2];
        self.dc_y = [0.0; 2];
        self.bump.iter_mut().for_each(Biquad::reset);
        self.lp.iter_mut().flatten().for_each(Biquad::reset);
    }
    pub fn set(&mut self, s: &TapeSettings) {
        if self.ready && self.s == *s {
            return;
        }
        self.g = db_to_lin(s.drive_db);
        self.bias = 0.02 * s.drive_db.max(0.0).min(18.0) / 3.0;
        let b = Coeffs::peaking(self.fs, 70.0, 0.7, s.bump_db);
        self.bump.iter_mut().for_each(|x| x.set(b));
        let lp = Coeffs::lowpass(self.fs, s.tone_hz, BUTTERWORTH_Q);
        self.lp.iter_mut().flatten().for_each(|x| x.set(lp));
        self.s = *s;
        self.ready = true;
    }

    #[inline]
    fn sat(&mut self, ch: usize, x: f64) -> f64 {
        let u = x * self.g;
        let b = self.bias;
        let tb = b.tanh();
        let d = u - self.x1[ch];
        let y = if d.abs() < 1e-6 {
            (0.5 * (u + self.x1[ch]) + b).tanh() - tb
        } else {
            let f = |v: f64| lncosh(v + b) - v * tb;
            (f(u) - f(self.x1[ch])) / d
        };
        self.x1[ch] = u;
        y / self.g
    }

    #[inline]
    fn ch(&mut self, ch: usize, x: f64) -> f64 {
        let mut y = if self.s.drive_db > 0.05 { self.sat(ch, x) } else { x };
        if self.s.bump_db.abs() > 0.01 {
            y = self.bump[ch].process(y);
        }
        if self.s.tone_hz < 19500.0 {
            y = self.lp[ch][0].process(y);
            y = self.lp[ch][1].process(y);
        }
        let out = y - self.dc_x[ch] + self.dc_r * self.dc_y[ch];
        self.dc_x[ch] = y;
        self.dc_y[ch] = out;
        out
    }

    #[inline]
    pub fn process(&mut self, l: f64, r: f64) -> (f64, f64) {
        if !self.s.enabled {
            return (l, r);
        }
        let (wl, wr) = (self.ch(0, l), self.ch(1, r));
        let m = self.s.mix;
        (l * (1.0 - m) + wl * m, r * (1.0 - m) + wr * m)
    }
}
