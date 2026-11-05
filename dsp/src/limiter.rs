use crate::{db_to_lin, lin_to_db};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LimiterSettings {
    pub enabled: bool,
    /// Gain pushed into the limiter.
    pub push_db: f64,
    pub ceiling_db: f64,
    pub release_ms: f64,
}
impl Default for LimiterSettings {
    fn default() -> Self {
        Self { enabled: true, push_db: 0.0, ceiling_db: -1.0, release_ms: 120.0 }
    }
}

pub const LOOKAHEAD_MS: f64 = 2.0;

/// Look ahead brickwall limiter. Gain = moving average of a sliding minimum, so the gain always
/// reaches the needed value exactly when the peak arrives. Sample peaks never pass the ceiling.
pub struct Limiter {
    fs: f64,
    la: usize,
    win: usize,
    s: LimiterSettings,
    ready: bool,
    push: f64,
    ceil: f64,
    rel_c: f64,
    dl: Vec<f64>,
    dr: Vec<f64>,
    req: Vec<f64>,
    mn: Vec<f64>,
    pos: usize,
    gcur: f64,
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
            rel_c: 0.0,
            dl: vec![0.0; la],
            dr: vec![0.0; la],
            req: vec![1.0; win],
            mn: vec![1.0; win],
            pos: 0,
            gcur: 1.0,
        }
    }
    pub fn latency_samples(&self) -> usize {
        self.la
    }
    pub fn reset(&mut self) {
        self.dl.iter_mut().for_each(|x| *x = 0.0);
        self.dr.iter_mut().for_each(|x| *x = 0.0);
        self.req.iter_mut().for_each(|x| *x = 1.0);
        self.mn.iter_mut().for_each(|x| *x = 1.0);
        self.gcur = 1.0;
    }
    pub fn gain_reduction_db(&self) -> f64 {
        -lin_to_db(self.gcur)
    }
    pub fn set(&mut self, s: &LimiterSettings) {
        if self.ready && self.s == *s {
            return;
        }
        self.push = db_to_lin(s.push_db);
        self.ceil = db_to_lin(s.ceiling_db);
        self.rel_c = (-1.0 / (s.release_ms.max(1.0) * 1e-3 * self.fs)).exp();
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
            return (ol, or);
        }
        let (l, r) = if l.is_finite() && r.is_finite() { (l * self.push, r * self.push) } else { (0.0, 0.0) };
        let peak = l.abs().max(r.abs());
        let want = if peak > self.ceil { self.ceil / peak } else { 1.0 };

        let w = self.win;
        let p = self.pos % w;
        self.req[p] = want;
        let mut m = 1.0f64;
        for v in &self.req {
            m = m.min(*v);
        }
        self.mn[p] = m;
        let avg = self.mn.iter().sum::<f64>() / w as f64;

        self.gcur = if avg < self.gcur { avg } else { avg - (avg - self.gcur) * self.rel_c };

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
