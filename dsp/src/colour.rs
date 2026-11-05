//! The colour section: tape and vintage, run together at twice the sample rate.
//!
//! The audio always goes through one up and one down pass (to keep the filter state warm), but the
//! output is taken from a plain delay of the same length when neither stage is active, so a
//! neutral setting is bit exact and the latency never changes.
use crate::oversample::{Delay, Os2, OS_LATENCY};
use crate::tape::{Tape, TapeSettings};
use crate::vintage::{Vintage, VintageSettings};

pub struct Colour {
    os: [Os2; 2],
    dry: [Delay; 2],
    tape: Tape,
    vintage: Vintage,
}

impl Colour {
    pub fn new(fs: f64) -> Self {
        Self { os: [Os2::new(), Os2::new()], dry: [Delay::new(); 2], tape: Tape::new(fs), vintage: Vintage::new(fs) }
    }
    pub const fn latency_samples() -> usize {
        OS_LATENCY
    }
    pub fn reset(&mut self) {
        self.os.iter_mut().for_each(Os2::reset);
        self.dry.iter_mut().for_each(Delay::reset);
        self.tape.reset();
        self.vintage.reset();
    }
    pub fn set(&mut self, t: &TapeSettings, v: &VintageSettings) {
        self.tape.set(t);
        self.vintage.set(v);
    }
    pub fn active(&self) -> bool {
        self.tape.active() || self.vintage.active()
    }

    #[inline]
    pub fn process(&mut self, l: f64, r: f64) -> (f64, f64) {
        let (dl, dr) = (self.dry[0].process(l), self.dry[1].process(r));
        let ((la, lb), (ra, rb)) = (self.os[0].up(l), self.os[1].up(r));
        let active = self.active();
        let (mut oa, mut ob) = ((la, ra), (lb, rb));
        if active {
            oa = self.tape.process_os(oa.0, oa.1);
            oa = self.vintage.process_os(oa.0, oa.1);
            ob = self.tape.process_os(ob.0, ob.1);
            ob = self.vintage.process_os(ob.0, ob.1);
        }
        let (yl, yr) = (self.os[0].down(oa.0, ob.0), self.os[1].down(oa.1, ob.1));
        if active {
            (yl, yr)
        } else {
            (dl, dr)
        }
    }
}
