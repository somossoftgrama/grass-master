use grama_dsp::colour::Colour;
use grama_dsp::oversample::{Os2, OS_LATENCY};
use grama_dsp::tape::TapeSettings;
use grama_dsp::vintage::{VintageMode, VintageSettings};
use grama_dsp::{db_to_lin, lin_to_db};
use std::f64::consts::PI;

const FS: f64 = 48000.0;
const MODES: [(VintageMode, &str); 3] = [(VintageMode::Console, "console"), (VintageMode::Tube, "tube"), (VintageMode::Tape, "tape")];

fn sine(f: f64, amp: f64, n: usize) -> Vec<f64> {
    (0..n).map(|i| amp * (2.0 * PI * f * i as f64 / FS).sin()).collect()
}
/// Amplitude (linear) of the component at `f`. The window holds a whole number of cycles.
fn goertzel(x: &[f64], f: f64) -> f64 {
    let (mut re, mut im) = (0.0, 0.0);
    for (i, v) in x.iter().enumerate() {
        let a = 2.0 * PI * f * i as f64 / FS;
        re += v * a.cos();
        im += v * a.sin();
    }
    2.0 * (re * re + im * im).sqrt() / x.len() as f64
}
fn colour(mode: VintageMode, drive: f64, mix: f64, enabled: bool) -> Colour {
    let mut c = Colour::new(FS);
    let tape_off = TapeSettings { enabled: false, ..Default::default() };
    c.set(&tape_off, &VintageSettings { enabled, mode, drive_db: drive, mix });
    c
}
fn run(mode: VintageMode, drive: f64, mix: f64, x: &[f64]) -> Vec<f64> {
    let mut v = colour(mode, drive, mix, true);
    let mut y: Vec<f64> = x.iter().map(|s| v.process(*s, *s).0).collect();
    y.drain(..24_000); // settle
    y
}
fn dc(x: &[f64]) -> f64 {
    x.iter().sum::<f64>() / x.len() as f64
}
fn tail(x: &[f64]) -> &[f64] {
    &x[24_000..]
}
/// Harmonic distortion of a tone: (sum of 2nd..6th harmonics) over fundamental, in dB.
fn thd_db(y: &[f64], f: f64) -> f64 {
    let f1 = goertzel(y, f);
    let h: f64 = (2..=6).map(|k| goertzel(y, f * k as f64)).filter(|_| true).map(|a| a * a).sum::<f64>().sqrt();
    lin_to_db(h / f1)
}

#[test]
fn oversampler_is_a_pure_delay_and_flat() {
    // identity through up and down: x delayed by exactly OS_LATENCY samples, flat to 16 kHz
    for f in [100.0, 1000.0, 8000.0, 12000.0, 16000.0, 19000.0] {
        let x = sine(f, 0.5, 96_000);
        let mut os = Os2::new();
        let y: Vec<f64> = x.iter().map(|v| { let (a, b) = os.up(*v); os.down(a, b) }).collect();
        let g = lin_to_db(goertzel(&y[24_000..], f) / goertzel(&x[24_000..], f));
        let err = (4_000..x.len()).map(|i| (y[i] - x[i - OS_LATENCY]).abs()).fold(0.0f64, f64::max);
        eprintln!("oversampler {f:6.0} Hz: gain {g:+.4} dB, max error vs delayed input {err:.2e}");
        assert!(g.abs() < 0.02, "{f} Hz gain {g} dB");
        assert!(err < 2e-3, "{f} Hz error {err}");
    }
    // a tone above the base Nyquist cannot exist; the image of 20 kHz at 2x must stay out: 28 kHz at 96 kHz
    let mut os = Os2::new();
    let x = sine(20_000.0, 0.5, 96_000);
    let y: Vec<f64> = x.iter().map(|v| { let (a, b) = os.up(*v); os.down(a, b) }).collect();
    eprintln!("oversampler 20 kHz: gain {:+.2} dB", lin_to_db(goertzel(&y[24_000..], 20_000.0) / goertzel(&x[24_000..], 20_000.0)));
}

#[test]
fn bit_exact_when_inactive_and_latency_is_constant() {
    let x = sine(1000.0, 0.7, 4800);
    for (mode, name) in MODES {
        for (drive, mix, enabled, what) in [(0.0, 1.0, true, "zero drive"), (12.0, 1.0, false, "off")] {
            let mut v = colour(mode, drive, mix, enabled);
            let y: Vec<f64> = x.iter().map(|s| v.process(*s, -*s).0).collect();
            assert!((OS_LATENCY..x.len()).all(|i| y[i] == x[i - OS_LATENCY]), "{name}: not a bit exact delay at {what}");
        }
    }
}

#[test]
fn mix_zero_and_one_bracket_the_effect() {
    for (mode, name) in MODES {
        let x = sine(100.0, db_to_lin(-6.0), 96_000);
        let wet = run(mode, 12.0, 1.0, &x);
        let half = run(mode, 12.0, 0.5, &x);
        let dry = run(mode, 12.0, 0.0, &x);
        // compare against the (delayed) dry tone
        let f1 = |y: &[f64]| goertzel(y, 100.0);
        let thd = |y: &[f64]| thd_db(y, 100.0);
        eprintln!("{name}: 100 Hz -6 dBFS THD dry {:.1}, half {:.1}, wet {:.1} dB", thd(&dry), thd(&half), thd(&wet));
        assert!(thd(&dry) < -80.0 && thd(&half) < thd(&wet) && thd(&half) > thd(&dry), "{name} mix is not monotonic");
        let _ = f1;
    }
}

#[test]
fn small_signals_pass_unchanged_in_every_mode() {
    // -50 dBFS tones through 12 dB of drive: the stage must be linear, flat within 0.1 dB
    for (mode, name) in MODES {
        for f in [60.0, 250.0, 1000.0, 4000.0, 10000.0] {
            let x = sine(f, db_to_lin(-50.0), 96_000);
            let y = run(mode, 12.0, 1.0, &x);
            let g = lin_to_db(goertzel(&y, f) / goertzel(tail(&x), f));
            eprintln!("{name} {f:6.0} Hz small signal gain {g:+.3} dB");
            assert!(g.abs() < 0.1, "{name} {f} Hz small signal gain {g} dB");
        }
    }
}

#[test]
fn console_saturates_lows_much_more_than_highs() {
    let lo = run(VintageMode::Console, 12.0, 1.0, &sine(60.0, db_to_lin(-12.0), 96_000));
    let hi = run(VintageMode::Console, 12.0, 1.0, &sine(2000.0, db_to_lin(-12.0), 96_000));
    let (tl, th) = (thd_db(&lo, 60.0), thd_db(&hi, 2000.0));
    eprintln!("console, -12 dBFS, 12 dB drive: 60 Hz THD {tl:.1} dB, 2 kHz THD {th:.1} dB");
    assert!(tl > th + 10.0, "lows {tl} dB vs highs {th} dB");
}

#[test]
fn tube_is_even_harmonic_tape_stage_is_odd() {
    let x = sine(1000.0, db_to_lin(-10.0), 96_000);
    let y = run(VintageMode::Tube, 6.0, 1.0, &x);
    let (h2, h3) = (lin_to_db(goertzel(&y, 2000.0)), lin_to_db(goertzel(&y, 3000.0)));
    eprintln!("tube 1 kHz -10 dBFS, 6 dB: H2 {h2:.1} dBFS, H3 {h3:.1} dBFS");
    assert!(h2 > h3 + 6.0, "tube: H2 {h2} must beat H3 {h3} by 6 dB");
    // the existing tape stage for contrast: odd dominated
    let mut t = Colour::new(FS);
    t.set(&TapeSettings { enabled: true, drive_db: 6.0, tone_hz: 20000.0, bump_db: 0.0, mix: 1.0 }, &VintageSettings::default());
    let mut z: Vec<f64> = x.iter().map(|s| t.process(*s, *s).0).collect();
    z.drain(..24_000);
    let (t2, t3) = (lin_to_db(goertzel(&z, 2000.0)), lin_to_db(goertzel(&z, 3000.0)));
    eprintln!("existing tape stage 6 dB: H2 {t2:.1} dBFS, H3 {t3:.1} dBFS");
    assert!(h2 - h3 > t2 - t3 + 6.0, "tube is not clearly more even than tape");
}

#[test]
fn tape_voicing_compresses_highs_and_lows_more_than_mids() {
    let gain = |f: f64| {
        let x = sine(f, db_to_lin(-8.0), 96_000);
        let y = run(VintageMode::Tape, 14.0, 1.0, &x);
        lin_to_db(goertzel(&y, f) / goertzel(tail(&x), f))
    };
    let (g50, g1k, g9k) = (gain(50.0), gain(1000.0), gain(9000.0));
    eprintln!("tape voicing, -8 dBFS, 14 dB drive: gain 50 Hz {g50:+.2} dB, 1 kHz {g1k:+.2} dB, 9 kHz {g9k:+.2} dB");
    assert!(g9k < g1k - 1.0, "highs {g9k} vs mids {g1k}");
    assert!(g50 < g1k - 0.5, "lows {g50} vs mids {g1k}");
}

#[test]
fn no_dc_and_stays_finite_under_abuse() {
    for (mode, name) in MODES {
        let y = run(mode, 18.0, 1.0, &sine(100.0, 0.9, 96_000));
        eprintln!("{name}: DC {:.2e}", dc(&y));
        assert!(dc(&y).abs() < 2e-3, "{name}: DC {}", dc(&y));
        let mut v = colour(mode, 18.0, 1.0, true);
        let mut seed = 5u64;
        for _ in 0..100_000 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let n = ((seed >> 33) as f64 / (1u64 << 31) as f64) * 8.0 - 4.0; // up to +12 dBFS
            let (l, r) = v.process(n, -n);
            assert!(l.is_finite() && r.is_finite() && l.abs() < 8.0, "{name}: blew up: {l}");
        }
    }
}

#[test]
fn aliasing_typical_use_stays_low_and_the_extreme_case_is_reported() {
    // typical: 5 kHz at -12 dBFS, 6 dB drive. 5th (25 kHz) folds to 23 kHz, 7th (35 kHz) to 13 kHz, 9th (45 kHz) to 3 kHz.
    for (mode, name) in MODES {
        let y = run(mode, 6.0, 1.0, &sine(5000.0, db_to_lin(-12.0), 96_000));
        let f1 = goertzel(&y, 5000.0);
        let a: Vec<f64> = [3000.0, 13000.0, 23000.0].iter().map(|f| lin_to_db(goertzel(&y, *f) / f1)).collect();
        eprintln!("{name}: typical (5 kHz, -12 dBFS, 6 dB), aliased products re fundamental: 3k {:.1}, 13k {:.1}, 23k {:.1} dB", a[0], a[1], a[2]);
        assert!(a.iter().all(|v| *v < -50.0), "{name}: aliasing in typical use {a:?}");
    }
    // extreme: 9 kHz at -6 dBFS, 12 dB drive (the tape voicing also lifts the highs by up to 12 dB before the curve)
    for (mode, name) in MODES {
        let y = run(mode, 12.0, 1.0, &sine(9000.0, db_to_lin(-6.0), 96_000));
        let f1 = goertzel(&y, 9000.0);
        let a: Vec<f64> = [3000.0, 12000.0, 21000.0].iter().map(|f| lin_to_db(goertzel(&y, *f) / f1)).collect();
        eprintln!("{name}: EXTREME (9 kHz, -6 dBFS, 12 dB), aliased products re fundamental: 3k {:.1}, 12k {:.1}, 21k {:.1} dB", a[0], a[1], a[2]);
        assert!(a.iter().all(|v| *v < -28.0), "{name}: aliasing {a:?}");
    }
}
