//! Era Console (fixed Neve style transformer and class A path). Calibration targets and sources:
//! dsp/src/era.rs, docs/HARDWARE_REFERENCES.md.
use grama_dsp::era::EraConsole;
use std::f64::consts::PI;

const FS: f64 = 48000.0;
/// 0 dBu = -18 dBFS.
fn dbu(x: f64) -> f64 {
    10f64.powf((x - 18.0) / 20.0)
}
fn run(f: f64, level_dbu: f64, secs: f64) -> Vec<f64> {
    let mut e = EraConsole::new(FS);
    let a = dbu(level_dbu);
    let n = (secs * FS) as usize;
    let y: Vec<f64> = (0..n).map(|i| e.process(a * (2.0 * PI * f * i as f64 / FS).sin(), 0.0).0).collect();
    y[n / 2..].to_vec()
}
fn tone(y: &[f64], f: f64, start: usize) -> f64 {
    let (mut re, mut im) = (0.0, 0.0);
    for (i, v) in y.iter().enumerate() {
        let p = 2.0 * PI * f * (i + start) as f64 / FS;
        re += v * p.cos();
        im += v * p.sin();
    }
    2.0 * (re * re + im * im).sqrt() / y.len() as f64
}
/// (THD in %, H2 %, H3 %) of a tone, through the stage.
fn thd(f: f64, level_dbu: f64) -> (f64, f64, f64) {
    let secs = 2.0;
    let y = run(f, level_dbu, secs);
    let st = (secs * FS) as usize / 2;
    let f1 = tone(&y, f, st);
    let hs: Vec<f64> = (2..=7).filter(|k| f * *k as f64 <= 20000.0).map(|k| 100.0 * tone(&y, f * k as f64, st) / f1).collect();
    let tot = hs.iter().map(|h| h * h).sum::<f64>().sqrt();
    (tot, hs[0], hs.get(1).copied().unwrap_or(0.0))
}
fn gain_db(f: f64, level_dbu: f64) -> f64 {
    let y = run(f, level_dbu, 2.0);
    20.0 * (tone(&y, f, 48000) / dbu(level_dbu)).log10()
}

#[test]
fn distortion_meets_the_published_limits() {
    // AMS Neve: not more than 0.07 % from 50 Hz to 10 kHz at +20 dBu; under 0.02 % at 1 kHz (line level).
    for f in [50.0, 100.0, 1000.0, 5000.0, 10000.0] {
        let (t, _, _) = thd(f, 20.0);
        assert!(t < 0.07, "{f} Hz at +20 dBu: THD {t} %");
    }
    let (t, _, _) = thd(1000.0, 4.0);
    assert!(t < 0.02, "1 kHz at +4 dBu: THD {t} %");
    // and it is really there at +20 dBu, not a disguised bypass
    let (t, h2, h3) = thd(1000.0, 20.0);
    assert!(t > 0.015 && h2 > 0.005 && h3 > 0.005, "1 kHz +20 dBu: THD {t} % (H2 {h2}, H3 {h3})");
}

#[test]
fn distortion_grows_toward_the_low_end_with_the_flux() {
    let (t50, _, h50) = thd(50.0, 20.0);
    let (t30, _, _) = thd(30.0, 20.0);
    let (t1k, _, _) = thd(1000.0, 20.0);
    let (t20_26, _, h20_26) = thd(20.0, 26.0);
    eprintln!("+20 dBu: 50 Hz {t50:.4} %, 30 Hz {t30:.4} %, 1 kHz {t1k:.4} % ; 20 Hz at +26 dBu {t20_26:.3} % (H3 {h20_26:.3})");
    assert!(t30 > t50 * 1.5, "30 Hz {t30} vs 50 Hz {t50}");
    assert!(h50 > 0.02, "50 Hz H3 {h50} %");
    assert!(t20_26 > 0.5 && t20_26 < 6.0, "20 Hz at +26 dBu: {t20_26} % (about 1 % to a few %)");
}

#[test]
fn unity_gain_and_flat_in_the_normal_range() {
    for f in [20.0, 50.0, 100.0, 1000.0, 10000.0, 20000.0] {
        let g = gain_db(f, 4.0);
        assert!(g.abs() < 0.1, "{f} Hz at +4 dBu: {g} dB (spec +-0.25 dB 20 Hz to 20 kHz)");
    }
}

#[test]
fn clips_softly_at_plus_26_dbu_and_never_blows_up() {
    let g = gain_db(1000.0, 26.0);
    assert!(g < -0.2 && g > -3.0, "gain at the clip point {g} dB");
    let g30 = gain_db(1000.0, 36.0);
    assert!(g30 + 36.0 < 28.5, "output {} dBu at +36 dBu in", g30 + 36.0);
    // subsonic content at high level stays bounded
    let mut e = EraConsole::new(FS);
    let mut peak = 0.0f64;
    for i in 0..96_000 {
        let (l, _) = e.process(2.0 * (2.0 * PI * 2.0 * i as f64 / FS).sin(), 0.0);
        assert!(l.is_finite());
        peak = peak.max(l.abs());
    }
    assert!(peak < 4.0, "subsonic output peak {peak}");
}

#[test]
fn no_dc_and_nan_does_not_poison() {
    let mut e = EraConsole::new(FS);
    let mut sum = 0.0;
    for i in 0..96_000 {
        let (l, _) = e.process(0.9 * (2.0 * PI * 1000.0 * i as f64 / FS).sin(), 0.0);
        if i > 48_000 {
            sum += l;
        }
    }
    assert!((sum / 48_000.0).abs() < 1e-5, "DC {}", sum / 48_000.0);
    let (l, r) = e.process(f64::NAN, 0.0);
    assert!(l.is_finite() && r.is_finite());
    for _ in 0..100 {
        let (l, r) = e.process(0.1, 0.1);
        assert!(l.is_finite() && r.is_finite());
    }
}
