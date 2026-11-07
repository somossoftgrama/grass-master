//! Glue compressor (SSL 4000 G model): checks against the published behaviour. See
//! docs/HARDWARE_REFERENCES.md for the sources and tools/bench for the same measurements on audio.
use grama_dsp::db_to_lin;
use grama_dsp::glue::{Glue, GlueSettings};
use std::f64::consts::PI;

const FS: f64 = 48000.0;

fn sine(f: f64, amp: f64, n: usize) -> Vec<f64> {
    (0..n).map(|i| amp * (2.0 * PI * f * i as f64 / FS).sin()).collect()
}
fn rms_db(x: &[f64]) -> f64 {
    20.0 * (x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64).sqrt().max(1e-12).log10()
}
fn gain_db(s: &GlueSettings, level_db: f64, secs: f64) -> f64 {
    let mut g = Glue::new(FS);
    g.set(s);
    let n = (secs * FS) as usize;
    let x = sine(1000.0, db_to_lin(level_db), n);
    let y: Vec<f64> = x.iter().map(|v| g.process(*v, *v).0).collect();
    let t = n * 3 / 4;
    rms_db(&y[t..]) - rms_db(&x[t..])
}
fn base() -> GlueSettings {
    GlueSettings { threshold_db: 0.0, attack_ms: 0.3, release_ms: 300.0, ..Default::default() }
}

#[test]
fn ratio_slope_matches_the_nominal_ratio_at_6_db_of_reduction() {
    for (ratio, tol) in [(2.0, 0.25), (4.0, 0.2), (10.0, 0.25)] {
        let s = GlueSettings { ratio, ..base() };
        // find the level with 6 dB of reduction, then measure 1 dB around it
        let mut lvl = -30.0;
        while gain_db(&s, lvl, 1.5) > -6.0 {
            lvl += 0.25;
        }
        let (a, b) = (gain_db(&s, lvl - 0.5, 1.5), gain_db(&s, lvl + 0.5, 1.5));
        let slope = 1.0 / (1.0 - (a - b).abs());
        assert!((slope - ratio).abs() < ratio * tol, "ratio {ratio}: local slope {slope}");
    }
}

#[test]
fn snaps_to_the_switch_positions() {
    let a = GlueSettings { ratio: 3.1, attack_ms: 7.0, release_ms: 400.0, ..base() };
    let b = GlueSettings { ratio: 4.0, attack_ms: 10.0, release_ms: 300.0, ..base() };
    assert_eq!(gain_db(&a, -6.0, 1.0), gain_db(&b, -6.0, 1.0));
}

#[test]
fn soft_knee_at_2_to_1_and_none_below_threshold_at_4_and_10() {
    // Threshold fully up (+20): onset above full scale.
    let top = GlueSettings { threshold_db: 20.0, ..base() };
    let g2 = gain_db(&GlueSettings { ratio: 2.0, ..top }, -20.0, 1.0);
    assert!(g2 < -0.05 && g2 > -1.0, "2:1 must show a little reduction far below the onset: {g2}");
    for ratio in [4.0, 10.0] {
        let g = gain_db(&GlueSettings { ratio, ..top }, -10.0, 1.0);
        assert!(g > -0.02, "{ratio}:1 with the threshold up must not reduce at -10 dBFS: {g}");
    }
}

#[test]
fn higher_ratio_reduces_more_once_past_the_onset() {
    let g = |ratio| gain_db(&GlueSettings { ratio, ..base() }, -6.0, 1.5);
    assert!(g(2.0) > g(4.0) && g(4.0) > g(10.0), "{} {} {}", g(2.0), g(4.0), g(10.0));
}

#[test]
fn threshold_moves_the_onset_one_db_per_db() {
    let lvl = |thr: f64| {
        let s = GlueSettings { threshold_db: thr, ratio: 4.0, ..base() };
        let mut l = -45.0;
        while gain_db(&s, l, 1.0) > -1.0 {
            l += 0.25;
        }
        l
    };
    let (a, b) = (lvl(-10.0), lvl(10.0));
    assert!(((b - a) - 20.0).abs() < 0.8, "20 dB of knob moved the onset {} dB", b - a);
}

/// Time (ms) for the gain reduction to fall 90 % of the way back after a loud burst.
fn release_90_ms(s: &GlueSettings, burst_s: f64) -> f64 {
    let mut g = Glue::new(FS);
    g.set(s);
    let loud = sine(1000.0, db_to_lin(-10.0), (burst_s * FS) as usize);
    for v in &loud {
        g.process(*v, *v);
    }
    let held = g.gain_reduction_db();
    assert!(held > 3.0, "burst did not compress: {held}");
    let quiet = sine(1000.0, db_to_lin(-60.0), (6.0 * FS) as usize);
    for (i, v) in quiet.iter().enumerate() {
        g.process(*v, *v);
        if g.gain_reduction_db() < 0.1 * held {
            return i as f64 / FS * 1000.0;
        }
    }
    f64::NAN
}

#[test]
fn fixed_release_is_about_90_percent_at_the_nominal_time() {
    // 90 % of the way back after a long burst: 2.3 time constants (84, 127, 263, 564 ms).
    for (rel, want) in [(300.0, 292.0), (600.0, 605.0), (1200.0, 1296.0)] {
        let s = GlueSettings { ratio: 4.0, attack_ms: 1.0, release_ms: rel, ..base() };
        let got = release_90_ms(&s, 1.5);
        assert!((got - want).abs() < want * 0.1, "release {rel}: {got} ms, wanted about {want}");
    }
}

#[test]
fn auto_release_gets_slower_the_longer_the_compression_lasts() {
    let s = GlueSettings { ratio: 4.0, attack_ms: 1.0, auto_release: true, ..base() };
    let short = release_90_ms(&s, 0.15);
    let long = release_90_ms(&s, 12.0);
    assert!(short < 400.0, "short burst should release fast: {short} ms");
    assert!(long > 1000.0 && long > short * 3.0, "long compression should release slowly: {short} ms vs {long} ms");
}

#[test]
fn gain_element_distortion_is_second_harmonic_near_minus_75_db() {
    let s = GlueSettings { threshold_db: 20.0, ratio: 4.0, ..base() };
    let mut g = Glue::new(FS);
    g.set(&s);
    let n = 48000;
    let x = sine(1000.0, db_to_lin(-18.0), n * 2);
    let y: Vec<f64> = x.iter().map(|v| g.process(*v, *v).0).collect();
    let tone = |f: f64| {
        let (mut re, mut im) = (0.0, 0.0);
        for i in 0..n {
            let ph = 2.0 * PI * f * i as f64 / FS;
            re += y[n + i] * ph.cos();
            im += y[n + i] * ph.sin();
        }
        20.0 * ((re * re + im * im).sqrt() * 2.0 / n as f64).log10()
    };
    let (h1, h2, h3) = (tone(1000.0), tone(2000.0), tone(3000.0));
    assert!((h2 - h1 - -75.0).abs() < 2.0, "H2 {} dBc", h2 - h1);
    assert!(h2 > h3 + 30.0, "H2 must dominate H3: {h2} vs {h3}");
}

#[test]
fn louder_channel_rules_both_channels() {
    let mut g = Glue::new(FS);
    g.set(&GlueSettings { ratio: 4.0, ..base() });
    let (mut l_out, mut r_out) = (0.0f64, 0.0f64);
    let xl = sine(1000.0, db_to_lin(-6.0), 48000);
    let xr = sine(1000.0, db_to_lin(-40.0), 48000);
    let (mut sl, mut sr) = (0.0, 0.0);
    for i in 0..xl.len() {
        let (a, b) = g.process(xl[i], xr[i]);
        if i > 36000 {
            l_out += a * a;
            r_out += b * b;
            sl += xl[i] * xl[i];
            sr += xr[i] * xr[i];
        }
    }
    let (gl, gr) = (10.0 * (l_out / sl).log10(), 10.0 * (r_out / sr).log10());
    assert!(gl < -3.0 && (gl - gr).abs() < 0.2, "gains {gl} dB and {gr} dB");
}

#[test]
fn mix_makeup_and_bypass() {
    let mut g = Glue::new(FS);
    g.set(&GlueSettings { enabled: false, ..base() });
    assert_eq!(g.process(0.5, -0.25), (0.5, -0.25));
    let mut g = Glue::new(FS);
    g.set(&GlueSettings { ratio: 10.0, mix: 0.0, makeup_db: 6.0, ..base() });
    assert_eq!(g.process(0.5, -0.25), (0.5, -0.25));
    let run = |mix: f64| gain_db(&GlueSettings { ratio: 10.0, mix, ..base() }, -6.0, 1.5);
    assert!(run(1.0) < run(0.5) && run(0.5) < run(0.0), "mix not monotonic");
    let plain = gain_db(&GlueSettings { threshold_db: 20.0, ratio: 10.0, ..base() }, -20.0, 1.0);
    let made = gain_db(&GlueSettings { threshold_db: 20.0, ratio: 10.0, makeup_db: 6.0, ..base() }, -20.0, 1.0);
    assert!((made - plain - 6.0).abs() < 0.05, "makeup {}", made - plain);
}
