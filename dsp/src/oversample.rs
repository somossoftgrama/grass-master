//! 2x oversampler with a linear phase half band FIR, and the constant delay used when it is bypassed.
//!
//! The nonlinear colour stages run at twice the sample rate with a plain `tanh`. That keeps the
//! response flat (the first order anti-aliasing trick it replaces rolled the top end off by up to
//! 6 dB as soon as the drive left zero) and pushes aliasing far down. Latency is `OS_LATENCY`
//! samples at the base rate, always, so switching the stages on and off never moves the audio.
use std::f64::consts::PI;

/// Taps of the half band filter (odd). Group delay is `(OS_TAPS - 1) / 2` samples at 2x.
pub const OS_TAPS: usize = 79;
/// Latency of one up plus one down pass, in samples at the base rate.
pub const OS_LATENCY: usize = OS_TAPS / 2;

fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term, mut k) = (1.0, 1.0, 1.0);
    while term > 1e-14 * sum {
        term *= (x / (2.0 * k)).powi(2);
        sum += term;
        k += 1.0;
    }
    sum
}

/// Half band low pass at a quarter of the 2x rate, Kaiser window. Zero at every even offset
/// from the centre, centre tap 0.5, unity gain at DC.
fn design() -> ([f64; OS_TAPS], Vec<usize>) {
    let m = (OS_TAPS - 1) as f64 / 2.0;
    let beta = 7.5;
    let mut h = [0.0; OS_TAPS];
    for (j, c) in h.iter_mut().enumerate() {
        let k = j as f64 - m;
        let ideal = if k == 0.0 { 0.5 } else { (PI * k / 2.0).sin() / (PI * k) };
        let r = k / m;
        let w = bessel_i0(beta * (1.0 - r * r).max(0.0).sqrt()) / bessel_i0(beta);
        *c = ideal * w;
    }
    let sum: f64 = h.iter().sum();
    h.iter_mut().for_each(|c| *c /= sum);
    let nz: Vec<usize> = (0..OS_TAPS).filter(|j| h[*j].abs() > 1e-15).collect();
    (h, nz)
}

const C: usize = OS_TAPS / 2; // centre tap index (39), odd
const L: usize = C + 1; // history length of each ring: x[n] .. x[n-C]
const PAIRS: usize = L / 2; // odd offset taps come in symmetric pairs

/// One channel: `up` turns a sample into two, `down` turns two back into one.
///
/// Polyphase and symmetric: about 41 multiplications per sample instead of the 120 of a direct form.
/// Half the taps of a half band filter are zero and the rest mirror each other.
#[derive(Clone)]
pub struct Os2 {
    hp: [f64; PAIRS],
    centre: f64,
    ux: [f64; 2 * L],
    uw: usize,
    da: [f64; 2 * L],
    db: [f64; 2 * L],
    dw: usize,
}

impl Default for Os2 {
    fn default() -> Self {
        Self::new()
    }
}

impl Os2 {
    pub fn new() -> Self {
        let (h, _) = design();
        let mut hp = [0.0; PAIRS];
        for (i, c) in hp.iter_mut().enumerate() {
            *c = h[2 * i];
        }
        Self { hp, centre: h[OS_TAPS / 2], ux: [0.0; 2 * L], uw: 0, da: [0.0; 2 * L], db: [0.0; 2 * L], dw: 0 }
    }
    pub fn reset(&mut self) {
        self.ux = [0.0; 2 * L];
        self.da = [0.0; 2 * L];
        self.db = [0.0; 2 * L];
    }

    #[inline]
    fn pairs(&self, buf: &[f64; 2 * L], w: usize) -> f64 {
        let base = w + L;
        let mut acc = 0.0;
        for i in 0..PAIRS {
            acc += self.hp[i] * (buf[base - i] + buf[base - (L - 1 - i)]);
        }
        acc
    }

    /// Two samples at the 2x rate for one at the base rate (zero stuffing, gain 2).
    #[inline]
    pub fn up(&mut self, x: f64) -> (f64, f64) {
        self.uw = (self.uw + 1) % L;
        self.ux[self.uw] = x;
        self.ux[self.uw + L] = x;
        let a = 2.0 * self.pairs(&self.ux, self.uw);
        let b = 2.0 * self.centre * self.ux[self.uw + L - (C - 1) / 2];
        (a, b)
    }

    /// One sample at the base rate from two at the 2x rate.
    #[inline]
    pub fn down(&mut self, a: f64, b: f64) -> f64 {
        self.dw = (self.dw + 1) % L;
        self.da[self.dw] = a;
        self.da[self.dw + L] = a;
        self.db[self.dw] = b;
        self.db[self.dw + L] = b;
        self.pairs(&self.da, self.dw) + self.centre * self.db[self.dw + L - (C + 1) / 2]
    }
}

/// Fixed delay of `OS_LATENCY` samples for one channel.
#[derive(Clone, Copy)]
pub struct Delay {
    buf: [f64; OS_LATENCY],
    pos: usize,
}
impl Default for Delay {
    fn default() -> Self {
        Self::new()
    }
}
impl Delay {
    pub fn new() -> Self {
        Self { buf: [0.0; OS_LATENCY], pos: 0 }
    }
    pub fn reset(&mut self) {
        self.buf = [0.0; OS_LATENCY];
    }
    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        let y = self.buf[self.pos];
        self.buf[self.pos] = x;
        self.pos = (self.pos + 1) % OS_LATENCY;
        y
    }
}
