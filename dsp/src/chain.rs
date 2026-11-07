use crate::eq::{Eq, EqSettings};
use crate::glue::{Glue, GlueSettings};
use crate::input::{InputSettings, InputStage};
use crate::limiter::{Limiter, LimiterSettings};
use crate::meter::{Meter, SharedMeters};
use crate::stereo::{Stereo, StereoSettings};
use crate::colour::Colour;
use crate::tape::TapeSettings;
use crate::era::EraConsole;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ChainSettings {
    pub input: InputSettings,
    pub eq: EqSettings,
    pub glue: GlueSettings,
    pub tape: TapeSettings,
    pub stereo: StereoSettings,
    pub limiter: LimiterSettings,
}

/// Signal flow: trim, HPF, era console (fixed), EQ, glue compressor, tape, stereo, limiter, meters.
pub struct Chain {
    input: InputStage,
    era: EraConsole,
    eq: Eq,
    glue: Glue,
    colour: Colour,
    stereo: Stereo,
    limiter: Limiter,
    meter: Meter,
}

impl Chain {
    pub fn new(fs: f64, shared: Arc<SharedMeters>) -> Self {
        Self {
            input: InputStage::new(fs),
            era: EraConsole::new(fs),
            eq: Eq::new(fs),
            glue: Glue::new(fs),
            colour: Colour::new(fs),
            stereo: Stereo::new(fs),
            limiter: Limiter::new(fs),
            meter: Meter::new(fs, shared),
        }
    }
    pub fn latency_samples(&self) -> usize {
        self.limiter.latency_samples() + Colour::latency_samples()
    }
    pub fn reset(&mut self) {
        self.input.reset();
        self.era.reset();
        self.eq.reset();
        self.glue.reset();
        self.colour.reset();
        self.stereo.reset();
        self.limiter.reset();
        self.meter.reset();
    }
    pub fn set(&mut self, s: &ChainSettings) {
        self.input.set(&s.input);
        self.eq.set(&s.eq);
        self.glue.set(&s.glue);
        self.colour.set(&s.tape);
        self.stereo.set(&s.stereo);
        self.limiter.set(&s.limiter);
    }
    pub fn meter(&self) -> &Meter {
        &self.meter
    }
    #[inline]
    pub fn process(&mut self, l: f64, r: f64) -> (f64, f64) {
        let (l, r) = self.input.process(l, r);
        let (l, r) = self.era.process(l, r);
        let (l, r) = self.eq.process(l, r);
        let (l, r) = self.glue.process(l, r);
        let (l, r) = self.colour.process(l, r);
        let (l, r) = self.stereo.process(l, r);
        let (l, r) = self.limiter.process(l, r);
        self.meter.process(l, r, self.glue.gain_reduction_db(), self.limiter.gain_reduction_db());
        (l, r)
    }
}
