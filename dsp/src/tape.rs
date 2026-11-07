//! Tape stage modelled on the Ampex ATR-102 mastering recorder, 15 and 30 ips (Grass Master,
//! hardware adaptation). Sources, what is measured and what is assumed: docs/HARDWARE_REFERENCES.md.
//!
//! Signal path, all at twice the sample rate (the oversampler lives in `colour.rs`):
//! record emphasis (high shelf) -> memoryless tape curve -> exact de-emphasis -> playback response of
//! the machine (low end roll off, head bump, mid dip, and the 15 ips top roll off).
//! * Curve: `f(x) = x / (1 + |x|^p)^(q/p)`, fitted to the ATR master tape data sheet (Ampex-Aria
//!   ATR-102 at 30 ips, 0 VU = 185 nWb/m): third harmonic 0.032 % at 0 dB, 0.096 % at +6, 0.28 % at +10,
//!   0.49 % at +12 and 3 % at +18 dB over operating level (`tools/bench/fit_tape_curve.py`). Beyond
//!   the peak of the curve the output holds (tape saturates, it does not fold back).
//! * Frequency dependent saturation: the data sheet gives the saturation output level as 23.5 dB at
//!   1 kHz, 16.1 dB at 10 kHz and 15.2 dB at 16 kHz, so the highs saturate about 7.4 to 8.3 dB
//!   earlier. A shelf before the curve (+8.4 dB, 6 kHz) and its exact inverse after it do that and keep
//!   the small signal response flat.
//! * Machine response at 30 ips: digitised from Jack Endino's measured ATR-102 curve (half inch, extended
//!   low frequency heads): roll off below 40 Hz, bump of 0.4 dB at 80 Hz, 0.3 dB dip near 200 Hz, flat to
//!   20 kHz. At 15 ips the bump moves an octave down (Gearspace, engineers' reports) and the top
//!   rolls off 1.2 dB at 16 kHz and 3 dB at 20 kHz (one engineer's measurement of an ATR-102 with 456).
//!   The 15 ips low end values are assumptions (no published measurement was found).
//! * Operating level: 0 VU is -12 dBFS (the UAD ATR-102 manual states -12 dBFS internal level).
//! Not modelled: hysteresis memory (the curve is static), wow and flutter (0.02 %), noise, bias.
use crate::biquad::{Biquad, Coeffs, BUTTERWORTH_Q};
use crate::db_to_lin;

pub const SPEEDS_IPS: [f64; 2] = [15.0, 30.0];
/// Level of 0 VU in dBFS.
pub const OPERATING_LEVEL_DBFS: f64 = -12.0;

/// Curve shape fitted to the data sheet (see `tools/bench/fit_tape_curve.py`).
const P: f64 = 2.17;
const Q: f64 = 1.8;
/// Curve input at operating level (-26.82 dB, from the same fit).
const X0_DB: f64 = -26.82;
/// Record emphasis: +8.4 dB shelf at 6 kHz gives -7.4 dB at 10 kHz and -8.3 dB at 16 kHz of headroom.
const EMPH_HZ: f64 = 6000.0;
const EMPH_DB: f64 = 8.4;
const TABLE_N: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TapeSettings {
    pub enabled: bool,
    /// Snapped to 15 or 30.
    pub ips: f64,
    /// Record level above 0 VU (dB). The output is level matched at small signals.
    pub drive_db: f64,
    /// Parallel mix, 0 = dry, 1 = tape.
    pub mix: f64,
}
impl Default for TapeSettings {
    fn default() -> Self {
        Self { enabled: false, ips: 15.0, drive_db: 0.0, mix: 1.0 }
    }
}

struct Curve {
    table: Vec<f64>,
    x_max: f64,
}
impl Curve {
    fn new() -> Self {
        let f = |x: f64| x / (1.0 + x.powf(P)).powf(Q / P);
        // The curve peaks where (1 + x^p) = q x^p, that is x^p = 1 / (q - 1). Hold the output after it.
        let x_max = (1.0 / (Q - 1.0)).powf(1.0 / P);
        let table = (0..=TABLE_N).map(|i| f(x_max * i as f64 / TABLE_N as f64)).collect();
        Self { table, x_max }
    }
    #[inline]
    fn eval(&self, x: f64) -> f64 {
        let a = x.abs().min(self.x_max) * (TABLE_N as f64 / self.x_max);
        let i = (a as usize).min(TABLE_N - 1);
        let fr = a - i as f64;
        let y = self.table[i] + (self.table[i + 1] - self.table[i]) * fr;
        y.copysign(x)
    }
}

pub struct Tape {
    fs2: f64,
    s: TapeSettings,
    ready: bool,
    curve: Curve,
    /// Gain from the signal to the curve input, and back.
    g_in: f64,
    g_out: f64,
    pre: [Biquad; 2],
    post: [Biquad; 2],
    hp: [Biquad; 2],
    bump: [Biquad; 2],
    dip: [Biquad; 2],
    lp: [Biquad; 2],
    use_lp: bool,
}

impl Tape {
    pub fn new(fs: f64) -> Self {
        let id = Biquad::new(Coeffs::IDENTITY);
        let mut t = Self {
            fs2: 2.0 * fs,
            s: TapeSettings::default(),
            ready: false,
            curve: Curve::new(),
            g_in: 1.0,
            g_out: 1.0,
            pre: [id; 2],
            post: [id; 2],
            hp: [id; 2],
            bump: [id; 2],
            dip: [id; 2],
            lp: [id; 2],
            use_lp: false,
        };
        t.set(&TapeSettings { enabled: true, ..Default::default() });
        t.s.enabled = false;
        t
    }
    pub fn reset(&mut self) {
        for b in self.pre.iter_mut().chain(self.post.iter_mut()).chain(self.hp.iter_mut()).chain(self.bump.iter_mut()).chain(self.dip.iter_mut()).chain(self.lp.iter_mut()) {
            b.reset();
        }
    }
    pub fn set(&mut self, s: &TapeSettings) {
        if self.ready && self.s == *s {
            return;
        }
        let fast = s.ips >= 22.5;
        let a_op = db_to_lin(OPERATING_LEVEL_DBFS);
        let x0 = db_to_lin(X0_DB);
        let g = db_to_lin(s.drive_db.clamp(0.0, 24.0));
        self.g_in = g * x0 / a_op;
        self.g_out = a_op / (g * x0);
        let fs = self.fs2;
        let (pre, post) = (Coeffs::high_shelf(fs, EMPH_HZ, EMPH_DB), Coeffs::high_shelf(fs, EMPH_HZ, -EMPH_DB));
        // Machine response. 30 ips: fitted to the digitised ATR-102 curve (rms error 0.19 dB).
        let (f_hp, f_bump, g_bump, q_bump, f_dip, g_dip, q_dip) = if fast {
            (22.3, 87.2, 0.83, 3.5, 170.0, -0.29, 0.44)
        } else {
            (11.2, 43.6, 1.0, 2.5, 85.0, -0.30, 0.44)
        };
        let hp = Coeffs::highpass(fs, f_hp, BUTTERWORTH_Q);
        let bump = Coeffs::peaking(fs, f_bump, q_bump, g_bump);
        let dip = Coeffs::peaking(fs, f_dip, q_dip, g_dip);
        let lp = Coeffs::lowpass(fs, 20000.0, BUTTERWORTH_Q);
        for c in 0..2 {
            self.pre[c].set(pre);
            self.post[c].set(post);
            self.hp[c].set(hp);
            self.bump[c].set(bump);
            self.dip[c].set(dip);
            self.lp[c].set(lp);
        }
        self.use_lp = !fast;
        self.s = *s;
        self.ready = true;
    }

    /// True when the stage changes the signal. When false the colour section can be skipped.
    pub fn active(&self) -> bool {
        self.s.enabled
    }

    #[inline]
    fn ch(&mut self, c: usize, x: f64) -> f64 {
        let e = self.pre[c].process(x * self.g_in);
        let y = self.post[c].process(self.curve.eval(e)) * self.g_out;
        let mut y = self.hp[c].process(y);
        y = self.bump[c].process(y);
        y = self.dip[c].process(y);
        if self.use_lp {
            y = self.lp[c].process(y);
        }
        y
    }

    /// One sample pair at twice the base rate.
    #[inline]
    pub fn process_os(&mut self, l: f64, r: f64) -> (f64, f64) {
        if !self.s.enabled {
            return (l, r);
        }
        let (wl, wr) = (self.ch(0, l), self.ch(1, r));
        let m = self.s.mix;
        (l * (1.0 - m) + wl * m, r * (1.0 - m) + wr * m)
    }
}
