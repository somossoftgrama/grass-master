//! Glue compressor modelled on the SSL 4000 G bus compressor (Grass Master, hardware adaptation).
//!
//! What is copied, and where it comes from (details and links: docs/HARDWARE_REFERENCES.md):
//! * Switch positions: ratio 2, 4, 10; attack 0.1, 0.3, 1, 3, 10, 30 ms; release 0.1, 0.3, 0.6,
//!   1.2 s and Auto (SSL specifications, UAD manual). Any value the host sends is snapped to the
//!   nearest position.
//! * Topology (Gyraf, "The SSL Mixbus Compressor Clone", from the SSL 82E26/82E27 cards): the
//!   sidechain listens to the signal AFTER the gain element, so it is mostly a feedback
//!   compressor. The two channels are rectified and the louder one rules (dominant sidechain, UAD
//!   manual). The rectified signal charges an attack/release RC network and the gain element has an
//!   exponential control law, so gain reduction in dB follows the detector voltage over the
//!   threshold: the diode offset sits before the capacitors, so the capacitor voltage is the
//!   control voltage and releases as a plain RC discharge. Ratio is the sidechain gain and offset,
//!   which gives the soft knee and a ratio that hardens as gain reduction grows (SSL support: 2:1
//!   has an extremely soft knee).
//! * Release time constants (GroupDIY, derived from the card values): 84, 127, 263 and 564 ms.
//!   Auto uses two RC pairs (42 ms and 5.1 s): short constant for short peaks, long constant when
//!   compression lasts (Gyraf's description, GroupDIY constants; weights assumed, see AUTO_R).
//! * Gain element distortion: about -75 dB at line level, almost all second harmonic (Gyraf).
//!
//! What is assumed (no published measurement): the attack nominal value is taken as the charging
//! time constant, the knee width per ratio, and the ratio calibration point (slope equals the
//! nominal ratio at 6 dB of gain reduction). Each assumption has a bench test.
use crate::biquad::{Biquad, Coeffs, BUTTERWORTH_Q};
use crate::db_to_lin;
use std::f64::consts::PI;

pub const RATIOS: [f64; 3] = [2.0, 4.0, 10.0];
pub const ATTACKS_MS: [f64; 6] = [0.1, 0.3, 1.0, 3.0, 10.0, 30.0];
pub const RELEASES_MS: [f64; 4] = [100.0, 300.0, 600.0, 1200.0];
/// Release time constants (s) of the four fixed positions.
const RELEASE_TAU_S: [f64; 4] = [0.084, 0.127, 0.263, 0.564];
/// Knee width (in units of the onset amplitude) and control gain (dB of gain reduction per unit of
/// detector voltage over the onset) for each ratio. Gains solved so that the local slope is the
/// nominal ratio at 6 dB of gain reduction (see tools/bench/calibrate_ssl.py).
const KNEE_W: [f64; 3] = [0.5, 0.1, 0.04];
const CTRL_K: [f64; 3] = [2.834, 22.040, 92.023];
/// Auto release: two RC pairs in series, driven by the same charging current. Time constants 42 ms
/// and 5.1 s (GroupDIY, from the SSL card values). The two published constant sets disagree (Gyraf's
/// clone, 91k with 6.8 uF and 750k with 0.47 uF, gives 0.62 s and 0.35 s and no program dependence), and the
/// weights of the pairs are not published, so the slow pair is sized so that a very long compression
/// releases to 90 % in about 2.4 s (the "2.4" Gyraf lists for Auto). Values are (kOhm, uF) in
/// normalised units: R in kOhm times C in uF is milliseconds.
const AUTO_R: [f64; 2] = [42.0, 7.98];
const AUTO_C: [f64; 2] = [1.0, 639.0];
/// Level of 0 dB on the threshold knob, in dBFS (console style alignment, 0 dBu = -18 dBFS).
pub const THRESHOLD_ZERO_DBFS: f64 = -18.0;
/// Gain element second harmonic: -75 dB at -18 dBFS (see module docs).
const K2: f64 = 2.8e-3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlueSettings {
    pub enabled: bool,
    /// -20 to +20 dB, 0 = -18 dBFS (the SSL knob is in dBu).
    pub threshold_db: f64,
    /// Snapped to 2, 4 or 10.
    pub ratio: f64,
    /// Snapped to the six attack positions (ms).
    pub attack_ms: f64,
    /// Snapped to 100, 300, 600 or 1200 ms. Ignored when `auto_release` is on.
    pub release_ms: f64,
    pub auto_release: bool,
    /// 0 to 20 dB.
    pub makeup_db: f64,
    /// Parallel mix, 0 = dry, 1 = fully compressed (not in the original, kept for mastering).
    pub mix: f64,
    /// Sidechain high pass (Hz). At or below 20 Hz it is off (the original has none).
    pub sc_hpf_hz: f64,
}
impl Default for GlueSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            threshold_db: 10.0,
            ratio: 2.0,
            attack_ms: 10.0,
            release_ms: 300.0,
            auto_release: false,
            makeup_db: 0.0,
            mix: 1.0,
            sc_hpf_hz: 20.0,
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

/// Smooth rectifier knee: w ln(1 + exp((u - 1) / w)). Returns (value, slope).
#[inline]
fn soft_knee(u: f64, w: f64) -> (f64, f64) {
    let x = (u - 1.0) / w;
    if x > 30.0 {
        (u - 1.0, 1.0)
    } else if x < -30.0 {
        (0.0, 0.0)
    } else {
        let e = x.exp();
        (w * e.ln_1p(), e / (1.0 + e))
    }
}

pub struct Glue {
    fs: f64,
    s: GlueSettings,
    ready: bool,
    hp: [Biquad; 2],
    use_hp: bool,
    ri: usize,
    onset_inv: f64,
    makeup: f64,
    // RC network
    dt_ms: f64,
    tau_a_ms: f64,
    tau_r_ms: f64,
    ra_k: f64,
    v: [f64; 2],
    // output state
    gain: f64,
    gr_db: f64,
    dc: [f64; 2],
    dc_a: f64,
}

impl Glue {
    pub fn new(fs: f64) -> Self {
        let mut g = Self {
            fs,
            s: GlueSettings::default(),
            ready: false,
            hp: [Biquad::new(Coeffs::IDENTITY); 2],
            use_hp: false,
            ri: 0,
            onset_inv: 1.0,
            makeup: 1.0,
            dt_ms: 1000.0 / fs,
            tau_a_ms: 10.0,
            tau_r_ms: 127.0,
            ra_k: 1.0,
            v: [0.0; 2],
            gain: 1.0,
            gr_db: 0.0,
            dc: [0.0; 2],
            dc_a: 1.0 - (-2.0 * PI * 10.0 / fs).exp(),
        };
        g.set(&GlueSettings::default());
        g
    }
    pub fn reset(&mut self) {
        self.hp.iter_mut().for_each(Biquad::reset);
        self.v = [0.0; 2];
        self.gain = 1.0;
        self.gr_db = 0.0;
        self.dc = [0.0; 2];
    }
    pub fn gain_reduction_db(&self) -> f64 {
        self.gr_db
    }
    pub fn set(&mut self, s: &GlueSettings) {
        if self.ready && self.s == *s {
            return;
        }
        self.ri = nearest(&RATIOS, s.ratio);
        self.tau_a_ms = ATTACKS_MS[nearest(&ATTACKS_MS, s.attack_ms)];
        self.tau_r_ms = RELEASE_TAU_S[nearest(&RELEASES_MS, s.release_ms)] * 1000.0;
        let c_eq = AUTO_C[0] * AUTO_C[1] / (AUTO_C[0] + AUTO_C[1]);
        self.ra_k = self.tau_a_ms / c_eq;
        self.onset_inv = 1.0 / db_to_lin(s.threshold_db.clamp(-20.0, 20.0) + THRESHOLD_ZERO_DBFS);
        self.makeup = db_to_lin(s.makeup_db.clamp(0.0, 20.0));
        self.use_hp = s.sc_hpf_hz > 20.5;
        if self.use_hp {
            let c = Coeffs::highpass(self.fs, s.sc_hpf_hz, BUTTERWORTH_Q);
            self.hp.iter_mut().for_each(|b| b.set(c));
        }
        self.s = *s;
        self.ready = true;
    }

    #[inline]
    pub fn process(&mut self, l: f64, r: f64) -> (f64, f64) {
        if !self.s.enabled {
            self.gr_db = 0.0;
            return (l, r);
        }
        // Gain element: the signal that goes out is the signal the detector will see (feedback).
        let (yl, yr) = (l * self.gain, r * self.gain);
        let (dl, dr) = if self.use_hp { (self.hp[0].process(yl), self.hp[1].process(yr)) } else { (yl, yr) };
        // Rectified level over the onset (diode offset with a soft knee), BEFORE the RC network:
        // the capacitor voltage is the gain reduction control voltage.
        let (rect, _) = soft_knee(dl.abs().max(dr.abs()) * self.onset_inv, KNEE_W[self.ri]);
        // Attack and release network. The diode only charges when the rectified level is above
        // the capacitor voltage, the discharge resistor always bleeds.
        let vsum = self.v[0] + self.v[1];
        if self.s.auto_release {
            let i = if rect > vsum { (rect - vsum) / self.ra_k } else { 0.0 };
            for k in 0..2 {
                let dv = i / AUTO_C[k] - self.v[k] / (AUTO_R[k] * AUTO_C[k]);
                self.v[k] += dv * self.dt_ms;
            }
        } else {
            let charge = if rect > self.v[0] { (rect - self.v[0]) / self.tau_a_ms } else { 0.0 };
            self.v[0] += (charge - self.v[0] / self.tau_r_ms) * self.dt_ms;
            if self.v[0] < 0.0 {
                self.v[0] = 0.0;
            }
            self.v[1] = 0.0;
        }
        self.gr_db = CTRL_K[self.ri] * (self.v[0] + self.v[1]);
        self.gain = db_to_lin(-self.gr_db);
        // Output: the gain element adds a little second harmonic; AC coupling removes the DC.
        let g = self.gain;
        let wet = |x: f64, dc: &mut f64, dc_a: f64| {
            let y = x * g;
            let q = y * y;
            *dc += (q - *dc) * dc_a;
            (y + K2 * (q - *dc)) * self.makeup
        };
        let (a, b) = (wet(l, &mut self.dc[0], self.dc_a), wet(r, &mut self.dc[1], self.dc_a));
        let m = self.s.mix;
        (l * (1.0 - m) + a * m, r * (1.0 - m) + b * m)
    }
}
