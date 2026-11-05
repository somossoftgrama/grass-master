use crate::biquad::{Biquad, Coeffs};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StereoSettings {
    /// 0 = mono, 1 = unchanged, 2 = double width. Scales the side signal.
    pub width: f64,
    pub bass_mono_on: bool,
    pub bass_mono_hz: f64,
}
impl Default for StereoSettings {
    fn default() -> Self {
        Self { width: 1.0, bass_mono_on: true, bass_mono_hz: 120.0 }
    }
}

/// Mid/side width with mono bass. Bass is made mono by high passing the SIDE signal with a 4th
/// order Butterworth, so the mid (centered) signal is never touched: no phase shift, and a
/// centered signal passes bit exact.
pub struct Stereo {
    fs: f64,
    last: Option<StereoSettings>,
    hp: [Biquad; 2],
    s: StereoSettings,
}

impl Stereo {
    pub fn new(fs: f64) -> Self {
        Self { fs, last: None, hp: [Biquad::new(Coeffs::IDENTITY); 2], s: StereoSettings::default() }
    }
    pub fn reset(&mut self) {
        self.hp.iter_mut().for_each(Biquad::reset);
    }
    pub fn set(&mut self, s: &StereoSettings) {
        if self.last == Some(*s) {
            return;
        }
        // 4th order Butterworth = two sections with Q 0.5412 and 1.3066
        self.hp[0].set(Coeffs::highpass(self.fs, s.bass_mono_hz, 0.541_196_100_146_197));
        self.hp[1].set(Coeffs::highpass(self.fs, s.bass_mono_hz, 1.306_562_964_876_376_5));
        if s.bass_mono_on && !self.s.bass_mono_on {
            self.reset();
        }
        self.s = *s;
        self.last = Some(*s);
    }
    #[inline]
    pub fn process(&mut self, l: f64, r: f64) -> (f64, f64) {
        let on = self.s.bass_mono_on;
        let w = self.s.width;
        if !on && (w - 1.0).abs() < 1e-12 {
            return (l, r);
        }
        let m = 0.5 * (l + r);
        let mut s = 0.5 * (l - r);
        if on {
            let a = self.hp[0].process(s);
            s = self.hp[1].process(a);
        }
        s *= w;
        (m + s, m - s)
    }
}
