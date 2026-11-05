use crate::biquad::{Biquad, Coeffs};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EqSettings {
    pub enabled: bool,
    pub lf_db: f64,
    pub lf_hz: f64,
    pub lmf_db: f64,
    pub lmf_hz: f64,
    pub lmf_q: f64,
    pub hmf_db: f64,
    pub hmf_hz: f64,
    pub hmf_q: f64,
    pub hf_db: f64,
    pub hf_hz: f64,
}
impl Default for EqSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            lf_db: 0.0,
            lf_hz: 80.0,
            lmf_db: 0.0,
            lmf_hz: 500.0,
            lmf_q: 1.0,
            hmf_db: 0.0,
            hmf_hz: 3000.0,
            hmf_q: 1.0,
            hf_db: 0.0,
            hf_hz: 10000.0,
        }
    }
}

/// Classic 4 band EQ: low shelf, two bells, high shelf. Bands at 0 dB are skipped (bit exact flat).
pub struct Eq {
    fs: f64,
    last: Option<EqSettings>,
    bands: [[Biquad; 2]; 4],
    active: [bool; 4],
}

impl Eq {
    pub fn new(fs: f64) -> Self {
        Self { fs, last: None, bands: [[Biquad::new(Coeffs::IDENTITY); 2]; 4], active: [false; 4] }
    }
    pub fn reset(&mut self) {
        self.bands.iter_mut().flatten().for_each(Biquad::reset);
    }
    pub fn set(&mut self, s: &EqSettings) {
        if self.last == Some(*s) {
            return;
        }
        let fs = self.fs;
        let coeffs = [
            Coeffs::low_shelf(fs, s.lf_hz, s.lf_db),
            Coeffs::peaking(fs, s.lmf_hz, s.lmf_q, s.lmf_db),
            Coeffs::peaking(fs, s.hmf_hz, s.hmf_q, s.hmf_db),
            Coeffs::high_shelf(fs, s.hf_hz, s.hf_db),
        ];
        let gains = [s.lf_db, s.lmf_db, s.hmf_db, s.hf_db];
        for i in 0..4 {
            let now = s.enabled && gains[i].abs() >= 0.01;
            if now && !self.active[i] {
                self.bands[i].iter_mut().for_each(Biquad::reset);
            }
            self.active[i] = now;
            self.bands[i].iter_mut().for_each(|b| b.set(coeffs[i]));
        }
        self.last = Some(*s);
    }
    #[inline]
    pub fn process(&mut self, mut l: f64, mut r: f64) -> (f64, f64) {
        for i in 0..4 {
            if self.active[i] {
                l = self.bands[i][0].process(l);
                r = self.bands[i][1].process(r);
            }
        }
        (l, r)
    }
}
