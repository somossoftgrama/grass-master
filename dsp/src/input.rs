use crate::biquad::{Biquad, Coeffs, BUTTERWORTH_Q};
use crate::db_to_lin;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InputSettings {
    pub trim_db: f64,
    pub hpf_on: bool,
    pub hpf_hz: f64,
}
impl Default for InputSettings {
    fn default() -> Self {
        Self { trim_db: 0.0, hpf_on: false, hpf_hz: 30.0 }
    }
}

pub struct InputStage {
    fs: f64,
    last: Option<InputSettings>,
    hp: [Biquad; 2],
    gain: f64,
    hpf_on: bool,
}

impl InputStage {
    pub fn new(fs: f64) -> Self {
        Self { fs, last: None, hp: [Biquad::new(Coeffs::IDENTITY); 2], gain: 1.0, hpf_on: false }
    }
    pub fn reset(&mut self) {
        self.hp.iter_mut().for_each(Biquad::reset);
    }
    pub fn set(&mut self, s: &InputSettings) {
        if self.last == Some(*s) {
            return;
        }
        self.gain = db_to_lin(s.trim_db);
        let c = Coeffs::highpass(self.fs, s.hpf_hz, BUTTERWORTH_Q);
        self.hp.iter_mut().for_each(|b| b.set(c));
        if s.hpf_on && !self.hpf_on {
            self.reset();
        }
        self.hpf_on = s.hpf_on;
        self.last = Some(*s);
    }
    #[inline]
    pub fn process(&mut self, l: f64, r: f64) -> (f64, f64) {
        let (l, r) = (l * self.gain, r * self.gain);
        if self.hpf_on {
            (self.hp[0].process(l), self.hp[1].process(r))
        } else {
            (l, r)
        }
    }
}
