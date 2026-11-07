//! Limiter in the style of the Waves L2 Ultramaximizer (Grass Master, hardware adaptation), with a true
//! peak detector that the original does not have. Sources and assumptions: docs/HARDWARE_REFERENCES.md.
//!
//! From the L2 user guide and reviews: Threshold and Out Ceiling are separate (0 to -30 dB); everything below
//! the threshold gets the same constant gain, `ceiling - threshold`, so pulling the threshold down raises the
//! level; lookahead peak limiting; release 0.01 to 1000 ms; ARC (Auto Release Control) chooses the release
//! continuously, faster for peak transients and slower for sustained (RMS) energy, and the guide says to leave
//! it engaged. The L2 detects sample peaks; this one detects the true peak (8x oversampled), by decision.
//!
//! Assumed (no published numbers): the 1 ms lookahead (the L2 reports 64 samples of latency at 44.1 and 48 kHz;
//! this limiter reports 64 at 48 kHz, 48 of lookahead plus 16 of true peak filter), and the ARC curve: a slow
//! envelope of the gain reduction tells sustained energy from a transient; the release time constant goes from
//! 250 ms (all of the reduction is sustained) to 5 ms (all of it sticks out above the sustained level).
use crate::{db_to_lin, lin_to_db};
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LimiterSettings {
    pub enabled: bool,
    /// 0 to -30 dB. The gain pushed into the limiter is `ceiling_db - threshold_db`.
    pub threshold_db: f64,
    /// 0 to -30 dB.
    pub ceiling_db: f64,
    /// Manual release time constant, 0.01 to 1000 ms. Ignored while ARC is on.
    pub release_ms: f64,
    pub arc: bool,
}
impl Default for LimiterSettings {
    fn default() -> Self {
        Self { enabled: true, threshold_db: -1.0, ceiling_db: -1.0, release_ms: 120.0, arc: true }
    }
}
impl LimiterSettings {
    /// A fixed release limiter that pushes `push_db` into `ceiling_db` (tests and tools).
    pub fn pushed(push_db: f64, ceiling_db: f64, release_ms: f64) -> Self {
        Self { enabled: true, threshold_db: ceiling_db - push_db, ceiling_db, release_ms, arc: false }
    }
}

/// Lookahead in ms. 48 samples at 48 kHz; with the 16 samples of the true peak filter the latency is 64.
pub const LOOKAHEAD_MS: f64 = 1.0;
/// ARC: time constants (ms) and the slow envelope of the reduction.
const ARC_SLOW_MS: f64 = 250.0;
const ARC_FAST_MS: f64 = 5.0;
const ARC_ENV_MS: f64 = 150.0;
const ARC_MIN_DB: f64 = 0.5;

/// The true peak detector oversamples 8x with a 32 tap windowed sinc.
const TP_OS: usize = 8;
const TP_TAPS: usize = 32;
/// Samples the detector needs after the sample it judges. Added to the latency.
pub const TP_DELAY: usize = TP_TAPS / 2;
/// The detector aims this far under the ceiling (dB).
const TP_MARGIN_DB: f64 = 0.10;

/// Estimates the true peak (the highest point of the reconstructed waveform) of the stereo pair
/// that entered the detector `TP_DELAY` samples ago. Phase 0 is the sample itself, so the sample
/// peak is always covered. It is an estimate: content right up to Nyquist can hide peaks that no
/// finite filter sees, but anything band limited (all real masters) is read within a few hundredths
/// of a dB.
struct TruePeak {
    w: [[f64; TP_TAPS]; TP_OS - 1],
    h: [[f64; TP_TAPS]; 2],
    pos: usize,
}

impl TruePeak {
    fn new() -> Self {
        let half = (TP_TAPS / 2) as f64;
        let mut w = [[0.0; TP_TAPS]; TP_OS - 1];
        for (p, row) in w.iter_mut().enumerate() {
            let frac = (p + 1) as f64 / TP_OS as f64;
            for (t, c) in row.iter_mut().enumerate() {
                let u = (t as f64 - (half - 1.0)) - frac; // x[m-15] ..= x[m+16], x[m] at t = 15
                let sinc = if u.abs() < 1e-12 { 1.0 } else { (PI * u).sin() / (PI * u) };
                *c = sinc * 0.5 * (1.0 + (PI * u / half).cos());
            }
            // unity gain at DC so a flat signal is never over read
            let sum: f64 = row.iter().sum();
            row.iter_mut().for_each(|c| *c /= sum);
        }
        Self { w, h: [[0.0; TP_TAPS]; 2], pos: 0 }
    }
    fn reset(&mut self) {
        self.h = [[0.0; TP_TAPS]; 2];
    }
    #[inline]
    fn push(&mut self, l: f64, r: f64) -> f64 {
        self.h[0][self.pos] = l;
        self.h[1][self.pos] = r;
        let next = (self.pos + 1) % TP_TAPS;
        // oldest sample is at `next`; the judged sample is TP_DELAY back from the newest
        let j = (next + TP_TAPS / 2 - 1) % TP_TAPS;
        let mut peak = self.h[0][j].abs().max(self.h[1][j].abs());
        for ch in 0..2 {
            for row in &self.w {
                let mut acc = 0.0;
                for (t, c) in row.iter().enumerate() {
                    acc += c * self.h[ch][(next + t) % TP_TAPS];
                }
                peak = peak.max(acc.abs());
            }
        }
        self.pos = next;
        peak
    }
}

/// Look ahead brickwall limiter. Gain = moving average of a sliding minimum, so the gain always
/// reaches the needed value exactly when the peak arrives. The peak it looks at is the true peak
/// (8x oversampled), so the waveform between samples stays under the ceiling too.
pub struct Limiter {
    fs: f64,
    la: usize,
    win: usize,
    s: LimiterSettings,
    ready: bool,
    push: f64,
    ceil: f64,
    /// what the detector aims at: a hair under the ceiling to cover the estimate error
    ceil_det: f64,
    rel_c: f64,
    sust_db: f64,
    sust_a: f64,
    arc: bool,
    dl: Vec<f64>,
    dr: Vec<f64>,
    req: Vec<f64>,
    mn: Vec<f64>,
    pos: usize,
    gcur: f64,
    tp: TruePeak,
}

impl Limiter {
    pub fn new(fs: f64) -> Self {
        let la = ((LOOKAHEAD_MS * 1e-3 * fs).round() as usize).max(1);
        let win = la + 1;
        Self {
            fs,
            la,
            win,
            s: LimiterSettings::default(),
            ready: false,
            push: 1.0,
            ceil: 1.0,
            ceil_det: 1.0,
            rel_c: 0.0,
            sust_db: 0.0,
            sust_a: 1.0 - (-1.0 / (ARC_ENV_MS * 1e-3 * fs)).exp(),
            arc: true,
            dl: vec![0.0; la + TP_DELAY],
            dr: vec![0.0; la + TP_DELAY],
            req: vec![1.0; win],
            mn: vec![1.0; win],
            pos: 0,
            gcur: 1.0,
            tp: TruePeak::new(),
        }
    }
    pub fn latency_samples(&self) -> usize {
        self.la + TP_DELAY
    }
    pub fn reset(&mut self) {
        self.dl.iter_mut().for_each(|x| *x = 0.0);
        self.dr.iter_mut().for_each(|x| *x = 0.0);
        self.req.iter_mut().for_each(|x| *x = 1.0);
        self.mn.iter_mut().for_each(|x| *x = 1.0);
        self.gcur = 1.0;
        self.sust_db = 0.0;
        self.tp.reset();
    }
    pub fn gain_reduction_db(&self) -> f64 {
        -lin_to_db(self.gcur)
    }
    pub fn set(&mut self, s: &LimiterSettings) {
        if self.ready && self.s == *s {
            return;
        }
        self.push = db_to_lin(s.ceiling_db - s.threshold_db);
        self.arc = s.arc;
        self.ceil = db_to_lin(s.ceiling_db);
        self.ceil_det = db_to_lin(s.ceiling_db - TP_MARGIN_DB);
        self.rel_c = (-1.0 / (s.release_ms.clamp(0.01, 1000.0) * 1e-3 * self.fs)).exp();
        self.s = *s;
        self.ready = true;
    }

    #[inline]
    pub fn process(&mut self, l: f64, r: f64) -> (f64, f64) {
        if !self.s.enabled {
            // keep latency constant so toggling never shifts timing
            let n = self.dl.len();
            let q = self.pos % n;
            let (ol, or) = (self.dl[q], self.dr[q]);
            self.dl[q] = l;
            self.dr[q] = r;
            let p = self.pos % self.win;
            self.req[p] = 1.0;
            self.mn[p] = 1.0;
            self.pos = (self.pos + 1) % (self.win * n);
            self.gcur = 1.0;
            self.tp.push(0.0, 0.0);
            return (ol, or);
        }
        let (l, r) = if l.is_finite() && r.is_finite() { (l * self.push, r * self.push) } else { (0.0, 0.0) };
        // true peak of the sample that entered TP_DELAY samples ago; the delay line is that much longer
        let peak = self.tp.push(l, r);
        let want = if peak > self.ceil_det { self.ceil_det / peak } else { 1.0 };

        let w = self.win;
        let p = self.pos % w;
        self.req[p] = want;
        let mut m = 1.0f64;
        for v in &self.req {
            m = m.min(*v);
        }
        self.mn[p] = m;
        let avg = self.mn.iter().sum::<f64>() / w as f64;

        if avg < self.gcur {
            self.gcur = avg;
        } else {
            let c = if self.arc {
                // ARC: the share of the current reduction that sticks out above the sustained level
                let cur = -lin_to_db(self.gcur);
                let w = ((cur - self.sust_db) / cur.max(ARC_MIN_DB)).clamp(0.0, 1.0);
                let tau_ms = ARC_FAST_MS.powf(w) * ARC_SLOW_MS.powf(1.0 - w);
                (-1.0 / (tau_ms * 1e-3 * self.fs)).exp()
            } else {
                self.rel_c
            };
            self.gcur = avg - (avg - self.gcur) * c;
        }
        if self.arc {
            self.sust_db += (-lin_to_db(avg) - self.sust_db) * self.sust_a;
        }

        let n = self.dl.len();
        let q = self.pos % n;
        let (dl, dr) = (self.dl[q], self.dr[q]);
        self.dl[q] = l;
        self.dr[q] = r;
        self.pos = (self.pos + 1) % (w * n);

        let c = self.ceil;
        ((dl * self.gcur).clamp(-c, c), (dr * self.gcur).clamp(-c, c))
    }
}
