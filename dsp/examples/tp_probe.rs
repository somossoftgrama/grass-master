use grama_dsp::limiter::{Limiter, LimiterSettings};
use grama_dsp::{db_to_lin, lin_to_db};
use std::f64::consts::PI;
const FS: f64 = 48000.0;
fn tp_ref(x: &[f64], r: usize, h: i64) -> f64 {
    let sinc = |u: f64| if u.abs() < 1e-12 { 1.0 } else { (PI * u).sin() / (PI * u) };
    let mut peak = 0.0f64;
    for m in (h as usize)..x.len() - h as usize - 1 {
        for k in 1..r {
            let f = k as f64 / r as f64;
            let mut acc = 0.0;
            for t in 0..(2 * h) {
                let u = (t - (h - 1)) as f64 - f;
                acc += x[m + t as usize - (h as usize - 1)] * sinc(u) * 0.5 * (1.0 + (PI * u / h as f64).cos());
            }
            peak = peak.max(acc.abs());
        }
        peak = peak.max(x[m].abs());
    }
    lin_to_db(peak)
}
fn main() {
    let mut seed = 987654321u64;
    let mut x = vec![];
    for i in 0..96_000 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let n = ((seed >> 33) as f64 / (1u64 << 31) as f64) * 2.0 - 1.0;
        x.push(n * if (i / 12_000) % 2 == 0 { 1.0 } else { 0.1 });
    }
    let ceil_db = -1.0;
    let c = db_to_lin(ceil_db);
    let mut lim = Limiter::new(FS);
    lim.set(&LimiterSettings { enabled: true, push_db: 12.0, ceiling_db: ceil_db, release_ms: 120.0 });
    let lat = lim.latency_samples();
    let mut y = vec![];
    let mut gmin = 0.0f64;
    for v in &x {
        y.push(lim.process(*v, *v).0);
        gmin = gmin.max(lim.gain_reduction_db());
    }
    let y = &y[lat..];
    let clamped = y.iter().filter(|v| (v.abs() - c).abs() < 1e-12).count();
    let sp = lin_to_db(y.iter().fold(0.0f64, |a, v| a.max(v.abs())));
    println!("latency {lat}, max GR {gmin:.1} dB, samples sitting exactly on ceiling: {clamped} of {}", y.len());
    println!("sample peak {sp:.3} dB");
    for (r, h) in [(4, 8), (8, 16), (16, 32), (16, 64)] {
        println!("ref {r}x {} taps: {:.3} dB", 2 * h, tp_ref(&y[12_000..], r, h));
    }
    // same measure on a signal known to be band limited: a sum of sines below 0.4 fs
    let mut z = vec![0.0; 96_000];
    for (i, v) in z.iter_mut().enumerate() {
        let t = i as f64 / FS;
        *v = (0..40).map(|k| (2.0 * PI * (700.0 + 431.0 * k as f64) * t + k as f64).sin()).sum::<f64>() / 8.0;
    }
    let mut lim = Limiter::new(FS);
    lim.set(&LimiterSettings { enabled: true, push_db: 6.0, ceiling_db: ceil_db, release_ms: 120.0 });
    let lat = lim.latency_samples();
    let o: Vec<f64> = z.iter().map(|v| lim.process(*v, *v).0).collect();
    let o = &o[lat..];
    println!("--- band limited multi sine (up to 17.5 kHz), ceiling -1");
    for (r, h) in [(4, 8), (16, 64)] {
        println!("ref {r}x {} taps: {:.3} dB", 2 * h, tp_ref(&o[12_000..], r, h));
    }
}
