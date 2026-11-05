use crate::biquad::{Biquad, Coeffs, BUTTERWORTH_Q};
use crate::{db_to_lin, lin_to_db};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlueSettings {
    pub enabled: bool,
    pub threshold_db: f64,
    pub ratio: f64,
    pub attack_ms: f64,
    pub release_ms: f64,
    /// Program dependent release: deeper gain reduction releases faster (100 to 800 ms).
    pub auto_release: bool,
    pub makeup_db: f64,
    /// Parallel mix, 0 = dry, 1 = fully compressed.
    pub mix: f64,
    pub sc_hpf_hz: f64,
}
impl Default for GlueSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            threshold_db: -8.0,
            ratio: 2.0,
            attack_ms: 10.0,
            release_ms: 300.0,
            auto_release: false,
            makeup_db: 0.0,
            mix: 1.0,
            sc_hpf_hz: 90.0,
        }
    }
}

const KNEE_DB: f64 = 6.0;

/// Stereo linked feed forward "glue" compressor. Zero latency, soft knee, parallel mix.
pub struct Glue {
    fs: f64,
    s: GlueSettings,
    ready: bool,
    hp: [Biquad; 2],
    att_c: f64,
    rel_c: f64,
    makeup: f64,
    gr_db: f64,
}

impl Glue {
    pub fn new(fs: f64) -> Self {
        Self {
            fs,
            s: GlueSettings::default(),
            ready: false,
            hp: [Biquad::new(Coeffs::IDENTITY); 2],
            att_c: 0.0,
            rel_c: 0.0,
            makeup: 1.0,
            gr_db: 0.0,
        }
    }
    pub fn reset(&mut self) {
        self.hp.iter_mut().for_each(Biquad::reset);
        self.gr_db = 0.0;
    }
    pub fn gain_reduction_db(&self) -> f64 {
        self.gr_db
    }
    fn coef(&self, ms: f64) -> f64 {
        (-1.0 / (ms.max(0.01) * 1e-3 * self.fs)).exp()
    }
    pub fn set(&mut self, s: &GlueSettings) {
        if self.ready && self.s == *s {
            return;
        }
        self.att_c = self.coef(s.attack_ms);
        self.rel_c = self.coef(s.release_ms);
        self.makeup = db_to_lin(s.makeup_db);
        let c = Coeffs::highpass(self.fs, s.sc_hpf_hz, BUTTERWORTH_Q);
        self.hp.iter_mut().for_each(|b| b.set(c));
        self.s = *s;
        self.ready = true;
    }

    /// Static curve: gain reduction in dB (>= 0) for an input level in dB.
    fn static_gr(&self, level_db: f64) -> f64 {
        let t = self.s.threshold_db;
        let inv = 1.0 / self.s.ratio.max(1.0);
        let over = level_db - t;
        let out = if 2.0 * over < -KNEE_DB {
            level_db
        } else if 2.0 * over.abs() <= KNEE_DB {
            level_db + (inv - 1.0) * (over + KNEE_DB / 2.0).powi(2) / (2.0 * KNEE_DB)
        } else {
            t + over * inv
        };
        (level_db - out).max(0.0)
    }

    #[inline]
    pub fn process(&mut self, l: f64, r: f64) -> (f64, f64) {
        if !self.s.enabled {
            self.gr_db = 0.0;
            return (l, r);
        }
        let det = self.hp[0].process(l).abs().max(self.hp[1].process(r).abs());
        let target = self.static_gr(lin_to_db(det));
        let c = if target > self.gr_db {
            self.att_c
        } else if self.s.auto_release {
            let t = 0.8 - 0.7 * (self.gr_db / 10.0).clamp(0.0, 1.0);
            (-1.0 / (t * self.fs)).exp()
        } else {
            self.rel_c
        };
        self.gr_db = target + c * (self.gr_db - target);
        let g = db_to_lin(-self.gr_db) * self.makeup;
        let m = self.s.mix;
        (l * (1.0 - m) + l * g * m, r * (1.0 - m) + r * g * m)
    }
}
