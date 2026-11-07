//! Limiter in the style of the Waves L2: threshold and ceiling, release range, ARC, latency. The true peak
//! tests live in dsp.rs (the true peak detector is kept on purpose, it is better than the original).
use grama_dsp::limiter::{Limiter, LimiterSettings};
use grama_dsp::{db_to_lin, lin_to_db};
use std::f64::consts::PI;

const FS: f64 = 48000.0;

fn sine(f: f64, db: f64, n: usize) -> Vec<f64> {
    (0..n).map(|i| db_to_lin(db) * (2.0 * PI * f * i as f64 / FS).sin()).collect()
}
fn run(s: &LimiterSettings, x: &[f64]) -> Vec<f64> {
    let mut l = Limiter::new(FS);
    l.set(s);
    x.iter().map(|v| l.process(*v, *v).0).collect()
}
fn peak_db(x: &[f64]) -> f64 {
    lin_to_db(x.iter().fold(0.0f64, |a, v| a.max(v.abs())))
}

#[test]
fn latency_is_64_samples_at_48_khz_like_the_l2() {
    assert_eq!(Limiter::new(48000.0).latency_samples(), 64);
}

#[test]
fn below_the_threshold_the_gain_is_ceiling_minus_threshold() {
    // threshold -12, ceiling 0: a -30 dBFS tone comes out 12 dB louder, and -12 dBFS peaks reach the ceiling
    let s = LimiterSettings { threshold_db: -12.0, ceiling_db: 0.0, arc: false, ..Default::default() };
    let y = run(&s, &sine(1000.0, -30.0, 48000));
    let g = peak_db(&y[24000..]) + 30.0;
    assert!((g - 12.0).abs() < 0.05, "gain {g} dB");
    let y = run(&s, &sine(1000.0, -12.0, 48000));
    let p = peak_db(&y[24000..]);
    assert!(p <= 0.0 && p > -0.4, "peak at the threshold {p} dBFS");
    // ceiling -6: threshold -6 means no push
    let s = LimiterSettings { threshold_db: -6.0, ceiling_db: -6.0, arc: false, ..Default::default() };
    let y = run(&s, &sine(1000.0, -20.0, 48000));
    assert!((peak_db(&y[24000..]) + 20.0).abs() < 0.05);
}

#[test]
fn never_passes_the_ceiling_with_hot_programme_and_arc() {
    let ceil = -1.0;
    let s = LimiterSettings { threshold_db: -15.0, ceiling_db: ceil, ..Default::default() };
    assert!(s.arc);
    // a drum like burst train over a loud bed
    let mut x = sine(100.0, -6.0, 96000);
    for k in 0..20 {
        for i in 0..200 {
            let n = k * 4800 + i;
            x[n] += 0.9 * (2.0 * PI * 60.0 * i as f64 / FS).sin() * (-(i as f64) / 80.0).exp();
        }
    }
    let y = run(&s, &x);
    assert!(peak_db(&y) <= ceil + 1e-6, "peak {} dBFS", peak_db(&y));
}

/// Time (ms) for the reduction to fall to 10 % of its held value after a loud part of `burst_ms`.
fn recovery_ms(s: &LimiterSettings, burst_ms: f64) -> (f64, f64) {
    let mut l = Limiter::new(FS);
    l.set(s);
    let n = (burst_ms * 1e-3 * FS) as usize;
    for v in sine(200.0, -2.0, n) {
        l.process(v, v);
    }
    let held = l.gain_reduction_db();
    for (i, v) in sine(200.0, -60.0, (3.0 * FS) as usize).into_iter().enumerate() {
        l.process(v, v);
        if l.gain_reduction_db() < 0.1 * held {
            return (held, i as f64 / FS * 1000.0);
        }
    }
    (held, f64::NAN)
}

#[test]
fn manual_release_follows_the_time_constant_over_the_l2_range() {
    for rel in [1.0, 20.0, 100.0, 1000.0] {
        let s = LimiterSettings { threshold_db: -11.0, release_ms: rel, arc: false, ..Default::default() };
        let (held, t) = recovery_ms(&s, 400.0);
        assert!(held > 6.0, "burst did not limit: {held}");
        // 90 % recovery of an exponential is 2.3 time constants (plus the lookahead window)
        assert!((t - 2.3 * rel).abs() < 0.2 * 2.3 * rel + 3.0, "release {rel} ms: 90 % after {t} ms, wanted {}", 2.3 * rel);
    }
    // 0.01 ms is the shortest the L2 offers: the gain follows the lookahead average at once
    let s = LimiterSettings { threshold_db: -11.0, release_ms: 0.01, arc: false, ..Default::default() };
    let (_, t) = recovery_ms(&s, 400.0);
    assert!(t < 3.0, "0.01 ms release took {t} ms");
}

#[test]
fn arc_releases_fast_after_a_transient_and_slowly_after_sustained_energy() {
    let s = LimiterSettings { threshold_db: -11.0, ..Default::default() };
    assert!(s.arc);
    let (h_short, t_short) = recovery_ms(&s, 15.0);
    let (h_long, t_long) = recovery_ms(&s, 1500.0);
    eprintln!("ARC: 15 ms burst held {h_short:.1} dB, 90 % back after {t_short:.1} ms; 1.5 s part held {h_long:.1} dB, {t_long:.1} ms");
    assert!(h_short > 4.0 && h_long > 4.0);
    assert!(t_short < 60.0, "after a transient ARC took {t_short} ms");
    assert!(t_long > 250.0 && t_long > 5.0 * t_short, "after sustained energy ARC took {t_long} ms vs {t_short} ms");
}
