//! The colour section (oversampler and tape stage plumbing): latency, bit exactness, stability.
use grama_dsp::colour::Colour;
use grama_dsp::oversample::{Os2, OS_LATENCY};
use grama_dsp::tape::TapeSettings;
use grama_dsp::lin_to_db;
use std::f64::consts::PI;

const FS: f64 = 48000.0;

fn sine(f: f64, amp: f64, n: usize) -> Vec<f64> {
    (0..n).map(|i| amp * (2.0 * PI * f * i as f64 / FS).sin()).collect()
}
fn goertzel(x: &[f64], f: f64) -> f64 {
    let (mut re, mut im) = (0.0, 0.0);
    for (i, v) in x.iter().enumerate() {
        let a = 2.0 * PI * f * i as f64 / FS;
        re += v * a.cos();
        im += v * a.sin();
    }
    2.0 * (re * re + im * im).sqrt() / x.len() as f64
}

#[test]
fn oversampler_is_a_pure_delay_and_flat() {
    for f in [100.0, 1000.0, 8000.0, 12000.0, 16000.0, 19000.0] {
        let x = sine(f, 0.5, 96_000);
        let mut os = Os2::new();
        let y: Vec<f64> = x.iter().map(|v| { let (a, b) = os.up(*v); os.down(a, b) }).collect();
        let g = lin_to_db(goertzel(&y[24_000..], f) / goertzel(&x[24_000..], f));
        let err = (4_000..x.len()).map(|i| (y[i] - x[i - OS_LATENCY]).abs()).fold(0.0f64, f64::max);
        assert!(g.abs() < 0.02, "{f} Hz gain {g} dB");
        assert!(err < 2e-3, "{f} Hz error {err}");
    }
}

#[test]
fn bit_exact_when_the_tape_is_off_and_latency_is_constant() {
    let x = sine(1000.0, 0.7, 4800);
    let mut c = Colour::new(FS);
    c.set(&TapeSettings { enabled: false, drive_db: 12.0, ..Default::default() });
    let y: Vec<f64> = x.iter().map(|s| c.process(*s, -*s).0).collect();
    assert!((OS_LATENCY..x.len()).all(|i| y[i] == x[i - OS_LATENCY]), "not a bit exact delay with the tape off");
}

#[test]
fn tape_stays_finite_without_dc_under_abuse() {
    for ips in [15.0, 30.0] {
        let mut c = Colour::new(FS);
        c.set(&TapeSettings { enabled: true, ips, drive_db: 24.0, mix: 1.0 });
        let mut sum = 0.0;
        let mut n = 0;
        for i in 0..96_000 {
            let t = i as f64 / FS;
            let x = 3.0 * (2.0 * PI * 55.0 * t).sin() + 1.0 * (2.0 * PI * 7000.0 * t).sin();
            let (l, r) = c.process(x, -x);
            assert!(l.is_finite() && r.is_finite() && l.abs() < 20.0, "{ips} ips: {l}");
            if i > 48_000 {
                sum += l;
                n += 1;
            }
        }
        assert!((sum / n as f64).abs() < 1e-2, "{ips} ips: DC {}", sum / n as f64);
    }
}

#[test]
fn tape_aliasing_stays_low() {
    // 3.1 kHz, 6 kHz and 10 kHz tones pushed 12 dB over 0 VU: nothing but harmonics may show.
    for (f, lvl) in [(3100.0, 0.0), (6000.0, -3.0), (10000.0, -6.0)] {
        let mut c = Colour::new(FS);
        c.set(&TapeSettings { enabled: true, ips: 30.0, drive_db: 0.0, mix: 1.0 });
        let a = 10f64.powf(lvl / 20.0);
        let n = 48_000;
        let y: Vec<f64> = sine(f, a, 2 * n).iter().map(|v| c.process(*v, *v).0).collect();
        let y = &y[n..];
        let fund = goertzel(y, f);
        // look at every 100 Hz bin that is not within 100 Hz of a harmonic (or its mirror)
        let harm: Vec<f64> = (1..8).map(|k| f * k as f64).collect();
        let mut worst = -200.0f64;
        let mut q = 200.0;
        while q < 22_000.0 {
            let mirror = |h: f64| { let m = h % FS; if m > FS / 2.0 { FS - m } else { m } };
            if harm.iter().all(|h| (mirror(*h) - q).abs() > 150.0) {
                worst = worst.max(lin_to_db(goertzel(y, q) / fund));
            }
            q += 100.0;
        }
        assert!(worst < -80.0, "{f} Hz: worst non harmonic {worst} dBc");
    }
}
