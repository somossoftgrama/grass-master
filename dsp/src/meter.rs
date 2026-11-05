use crate::biquad::{Biquad, Coeffs};
use crate::lin_to_db;
use std::f64::consts::PI;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

pub const SILENCE_DB: f64 = -120.0;

#[derive(Clone, Copy, Debug, Default)]
pub struct Readings {
    pub peak_l_db: f32,
    pub peak_r_db: f32,
    pub peak_hold_db: f32,
    pub true_peak_db: f32,
    pub true_peak_hold_db: f32,
    pub rms_db: f32,
    pub lufs_m: f32,
    pub lufs_s: f32,
    pub lufs_i: f32,
    pub correlation: f32,
    pub glue_gr_db: f32,
    pub limiter_gr_db: f32,
}

const N: usize = 12;

/// Lock free bridge between the audio thread (writer) and the editor (reader).
pub struct SharedMeters {
    v: [AtomicU32; N],
    reset: AtomicU32,
}
impl Default for SharedMeters {
    fn default() -> Self {
        Self { v: std::array::from_fn(|_| AtomicU32::new(SILENCE_DB as f32 as u32)), reset: AtomicU32::new(0) }
    }
}
impl SharedMeters {
    pub fn new() -> Arc<Self> {
        let s = Self::default();
        for a in &s.v {
            a.store((SILENCE_DB as f32).to_bits(), Ordering::Relaxed);
        }
        Arc::new(s)
    }
    fn put(&self, r: &Readings) {
        let a = [
            r.peak_l_db, r.peak_r_db, r.peak_hold_db, r.true_peak_db, r.true_peak_hold_db, r.rms_db, r.lufs_m,
            r.lufs_s, r.lufs_i, r.correlation, r.glue_gr_db, r.limiter_gr_db,
        ];
        for (x, v) in self.v.iter().zip(a) {
            x.store(v.to_bits(), Ordering::Relaxed);
        }
    }
    pub fn snapshot(&self) -> Readings {
        let g = |i: usize| f32::from_bits(self.v[i].load(Ordering::Relaxed));
        Readings {
            peak_l_db: g(0),
            peak_r_db: g(1),
            peak_hold_db: g(2),
            true_peak_db: g(3),
            true_peak_hold_db: g(4),
            rms_db: g(5),
            lufs_m: g(6),
            lufs_s: g(7),
            lufs_i: g(8),
            correlation: g(9),
            glue_gr_db: g(10),
            limiter_gr_db: g(11),
        }
    }
    /// Editor side: ask the audio thread to clear holds and integrated loudness.
    pub fn request_reset(&self) {
        self.reset.store(1, Ordering::Relaxed);
    }
}

const TP_TAPS: usize = 12;
const BINS: usize = 800; // -70 .. +10 LUFS in 0.1 LU steps

pub struct Meter {
    shared: Arc<SharedMeters>,
    kw: [[Biquad; 2]; 2],
    tp_h: [[f64; TP_TAPS]; 2],
    tp_pos: usize,
    tp_w: [[f64; TP_TAPS]; 3],
    pub_len: usize,
    pub_cnt: usize,
    w_peak: [f64; 2],
    w_tp: f64,
    w_gr_glue: f64,
    w_gr_lim: f64,
    peak_hold: f64,
    tp_hold: f64,
    ms_avg: f64,
    ms_c: f64,
    c_lr: f64,
    c_ll: f64,
    c_rr: f64,
    sub_len: usize,
    sub_cnt: usize,
    sub_sum: f64,
    ring: [f64; 30],
    ring_pos: usize,
    filled: usize,
    bin_n: Vec<u32>,
    bin_e: Vec<f64>,
    lufs_m: f64,
    lufs_s: f64,
    lufs_i: f64,
    last: Readings,
}

fn kweight(fs: f64) -> [Coeffs; 2] {
    let (f0, g, q) = (1681.974450955533, 3.999843853973347, 0.7071752369554196);
    let k = (PI * f0 / fs).tan();
    let vh = 10f64.powf(g / 20.0);
    let vb = vh.powf(0.4996667741545416);
    let a0 = 1.0 + k / q + k * k;
    let s1 = Coeffs {
        b0: (vh + vb * k / q + k * k) / a0,
        b1: 2.0 * (k * k - vh) / a0,
        b2: (vh - vb * k / q + k * k) / a0,
        a1: 2.0 * (k * k - 1.0) / a0,
        a2: (1.0 - k / q + k * k) / a0,
    };
    let (f0, q) = (38.13547087602444, 0.5003270373238773);
    let k = (PI * f0 / fs).tan();
    let a0 = 1.0 + k / q + k * k;
    let s2 = Coeffs { b0: 1.0, b1: -2.0, b2: 1.0, a1: 2.0 * (k * k - 1.0) / a0, a2: (1.0 - k / q + k * k) / a0 };
    [s1, s2]
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-12 {
        1.0
    } else {
        (PI * x).sin() / (PI * x)
    }
}

fn to_db(e: f64) -> f64 {
    if e <= 1e-12 {
        SILENCE_DB
    } else {
        10.0 * e.log10()
    }
}

impl Meter {
    pub fn new(fs: f64, shared: Arc<SharedMeters>) -> Self {
        let kc = kweight(fs);
        let kw = [[Biquad::new(kc[0]), Biquad::new(kc[1])], [Biquad::new(kc[0]), Biquad::new(kc[1])]];
        // 4x true peak: 12 tap windowed sinc at fractions 1/4, 2/4, 3/4 between x[t0] and x[t0+1]
        let mut tp_w = [[0.0; TP_TAPS]; 3];
        for (p, row) in tp_w.iter_mut().enumerate() {
            let frac = (p + 1) as f64 / 4.0;
            for (t, w) in row.iter_mut().enumerate() {
                let j = t as f64 - 5.0; // -5..=6
                let u = j - frac;
                let win = 0.5 * (1.0 + (PI * u / 6.0).cos());
                *w = sinc(u) * win;
            }
        }
        Self {
            shared,
            kw,
            tp_h: [[0.0; TP_TAPS]; 2],
            tp_pos: 0,
            tp_w,
            pub_len: ((0.025 * fs) as usize).max(1),
            pub_cnt: 0,
            w_peak: [0.0; 2],
            w_tp: 0.0,
            w_gr_glue: 0.0,
            w_gr_lim: 0.0,
            peak_hold: 0.0,
            tp_hold: 0.0,
            ms_avg: 0.0,
            ms_c: (-1.0 / (0.3 * fs)).exp(),
            c_lr: 0.0,
            c_ll: 0.0,
            c_rr: 0.0,
            sub_len: ((0.1 * fs) as usize).max(1),
            sub_cnt: 0,
            sub_sum: 0.0,
            ring: [0.0; 30],
            ring_pos: 0,
            filled: 0,
            bin_n: vec![0; BINS],
            bin_e: vec![0.0; BINS],
            lufs_m: SILENCE_DB,
            lufs_s: SILENCE_DB,
            lufs_i: SILENCE_DB,
            last: Readings::default(),
        }
    }

    pub fn reset_holds(&mut self) {
        self.peak_hold = 0.0;
        self.tp_hold = 0.0;
        self.bin_n.iter_mut().for_each(|x| *x = 0);
        self.bin_e.iter_mut().for_each(|x| *x = 0.0);
        self.lufs_i = SILENCE_DB;
    }

    pub fn reset(&mut self) {
        self.kw.iter_mut().flatten().for_each(Biquad::reset);
        self.tp_h = [[0.0; TP_TAPS]; 2];
        self.ring = [0.0; 30];
        self.filled = 0;
        self.sub_cnt = 0;
        self.sub_sum = 0.0;
        self.ms_avg = 0.0;
        self.c_lr = 0.0;
        self.c_ll = 0.0;
        self.c_rr = 0.0;
        self.lufs_m = SILENCE_DB;
        self.lufs_s = SILENCE_DB;
        self.reset_holds();
    }

    pub fn readings(&self) -> Readings {
        self.last
    }

    fn block_done(&mut self) {
        let e = self.sub_sum / self.sub_len as f64;
        self.sub_sum = 0.0;
        self.sub_cnt = 0;
        self.ring[self.ring_pos] = e;
        self.ring_pos = (self.ring_pos + 1) % 30;
        self.filled = (self.filled + 1).min(30);
        let mean_last = |n: usize| -> f64 {
            (0..n).map(|i| self.ring[(self.ring_pos + 30 - 1 - i) % 30]).sum::<f64>() / n as f64
        };
        if self.filled >= 4 {
            let e4 = mean_last(4);
            self.lufs_m = to_db(e4) - 0.691;
            let l = self.lufs_m;
            if l > -70.0 {
                let b = (((l + 70.0) / 0.1) as usize).min(BINS - 1);
                self.bin_n[b] += 1;
                self.bin_e[b] += e4;
            }
        }
        if self.filled >= 30 {
            self.lufs_s = to_db(mean_last(30)) - 0.691;
        } else if self.filled >= 4 {
            self.lufs_s = to_db(mean_last(self.filled)) - 0.691;
        }
        // integrated: absolute gate already applied; relative gate -10 LU
        let (n, e): (u32, f64) = (self.bin_n.iter().sum(), self.bin_e.iter().sum());
        if n > 0 {
            let thr = to_db(e / n as f64) - 0.691 - 10.0;
            let from = (((thr + 70.0) / 0.1).floor().max(0.0) as usize).min(BINS - 1);
            let (n2, e2): (u32, f64) = (self.bin_n[from..].iter().sum(), self.bin_e[from..].iter().sum());
            if n2 > 0 {
                self.lufs_i = to_db(e2 / n2 as f64) - 0.691;
            }
        }
    }

    #[inline]
    pub fn process(&mut self, l: f64, r: f64, glue_gr_db: f64, limiter_gr_db: f64) {
        let x = [l, r];
        // sample peak and 4x true peak
        let al = l.abs();
        let ar = r.abs();
        self.w_peak[0] = self.w_peak[0].max(al);
        self.w_peak[1] = self.w_peak[1].max(ar);
        let mut tp = al.max(ar);
        for ch in 0..2 {
            self.tp_h[ch][self.tp_pos] = x[ch];
        }
        let next = (self.tp_pos + 1) % TP_TAPS;
        for ch in 0..2 {
            for w in &self.tp_w {
                // oldest sample first: index next .. next+11
                let mut acc = 0.0;
                for (t, c) in w.iter().enumerate() {
                    acc += c * self.tp_h[ch][(next + t) % TP_TAPS];
                }
                tp = tp.max(acc.abs());
            }
        }
        self.tp_pos = next;
        self.w_tp = self.w_tp.max(tp);
        self.w_gr_glue = self.w_gr_glue.max(glue_gr_db);
        self.w_gr_lim = self.w_gr_lim.max(limiter_gr_db);

        // RMS and correlation (300 ms)
        let c = self.ms_c;
        self.ms_avg = c * self.ms_avg + (1.0 - c) * 0.5 * (l * l + r * r);
        self.c_lr = c * self.c_lr + (1.0 - c) * l * r;
        self.c_ll = c * self.c_ll + (1.0 - c) * l * l;
        self.c_rr = c * self.c_rr + (1.0 - c) * r * r;

        // K weighted energy
        let mut e = 0.0;
        for ch in 0..2 {
            let s1 = self.kw[ch][0].process(x[ch]);
            let y = self.kw[ch][1].process(s1);
            e += y * y;
        }
        self.sub_sum += e;
        self.sub_cnt += 1;
        if self.sub_cnt >= self.sub_len {
            self.block_done();
        }

        self.pub_cnt += 1;
        if self.pub_cnt >= self.pub_len {
            self.pub_cnt = 0;
            if self.shared.reset.swap(0, Ordering::Relaxed) != 0 {
                self.reset_holds();
            }
            let pk = self.w_peak[0].max(self.w_peak[1]);
            self.peak_hold = self.peak_hold.max(pk);
            self.tp_hold = self.tp_hold.max(self.w_tp);
            let den = (self.c_ll * self.c_rr).sqrt();
            let corr = if den > 1e-12 { (self.c_lr / den).clamp(-1.0, 1.0) } else { 0.0 };
            let db = |v: f64| lin_to_db(v).max(SILENCE_DB) as f32;
            self.last = Readings {
                peak_l_db: db(self.w_peak[0]),
                peak_r_db: db(self.w_peak[1]),
                peak_hold_db: db(self.peak_hold),
                true_peak_db: db(self.w_tp),
                true_peak_hold_db: db(self.tp_hold),
                rms_db: to_db(self.ms_avg) as f32,
                lufs_m: self.lufs_m as f32,
                lufs_s: self.lufs_s as f32,
                lufs_i: self.lufs_i as f32,
                correlation: corr as f32,
                glue_gr_db: self.w_gr_glue as f32,
                limiter_gr_db: self.w_gr_lim as f32,
            };
            self.shared.put(&self.last);
            self.w_peak = [0.0; 2];
            self.w_tp = 0.0;
            self.w_gr_glue = 0.0;
            self.w_gr_lim = 0.0;
        }
    }
}
