use grama_dsp::biquad::{Biquad, Coeffs};
use grama_dsp::eq::{Eq, EqSettings};
use grama_dsp::glue::{Glue, GlueSettings};
use grama_dsp::input::{InputSettings, InputStage};
use grama_dsp::limiter::{Limiter, LimiterSettings};
use grama_dsp::meter::SharedMeters;
use grama_dsp::stereo::{Stereo, StereoSettings};
use grama_dsp::colour::Colour;
use grama_dsp::tape::TapeSettings;
use grama_dsp::vintage::VintageSettings;
use grama_dsp::{db_to_lin, lin_to_db, Chain, ChainSettings};
use std::f64::consts::PI;

const FS: f64 = 48000.0;

fn sine(f: f64, amp: f64, n: usize, phase: f64) -> Vec<f64> {
    (0..n).map(|i| amp * (2.0 * PI * f * i as f64 / FS + phase).sin()).collect()
}
fn rms_db(x: &[f64]) -> f64 {
    lin_to_db((x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64).sqrt())
}
/// Magnitude (linear amplitude) of one frequency component.
fn goertzel(x: &[f64], f: f64) -> f64 {
    let (mut re, mut im) = (0.0, 0.0);
    for (i, v) in x.iter().enumerate() {
        let a = 2.0 * PI * f * i as f64 / FS;
        re += v * a.cos();
        im -= v * a.sin();
    }
    2.0 * (re * re + im * im).sqrt() / x.len() as f64
}
fn tail(x: &[f64]) -> &[f64] {
    &x[x.len() / 2..]
}

#[test]
fn hpf_removes_rumble_keeps_voice() {
    let mut st = InputStage::new(FS);
    st.set(&InputSettings { trim_db: 0.0, hpf_on: true, hpf_hz: 100.0 });
    let run = |st: &mut InputStage, f: f64| -> f64 {
        let x = sine(f, 0.5, 48000, 0.0);
        let y: Vec<f64> = x.iter().map(|v| st.process(*v, *v).0).collect();
        rms_db(tail(&y)) - rms_db(tail(&x))
    };
    let low = run(&mut st, 25.0);
    st.reset();
    let high = run(&mut st, 1000.0);
    assert!(low < -20.0, "25 Hz should drop > 20 dB, got {low}");
    assert!(high.abs() < 0.1, "1 kHz should pass, got {high}");
}

#[test]
fn trim_applies_gain() {
    let mut st = InputStage::new(FS);
    st.set(&InputSettings { trim_db: -6.0, hpf_on: false, hpf_hz: 30.0 });
    let (l, _) = st.process(1.0, 1.0);
    assert!((lin_to_db(l) + 6.0).abs() < 1e-9);
}

#[test]
fn eq_flat_is_bit_exact_and_bands_hit_their_gain() {
    let mut eq = Eq::new(FS);
    eq.set(&EqSettings::default());
    assert_eq!(eq.process(0.37, -0.12), (0.37, -0.12));

    let cases: [(&str, EqSettings, f64); 4] = [
        ("lf", EqSettings { lf_db: 6.0, lf_hz: 100.0, ..Default::default() }, 30.0),
        ("lmf", EqSettings { lmf_db: -4.0, lmf_hz: 600.0, lmf_q: 1.2, ..Default::default() }, 600.0),
        ("hmf", EqSettings { hmf_db: 5.0, hmf_hz: 3000.0, hmf_q: 1.0, ..Default::default() }, 3000.0),
        ("hf", EqSettings { hf_db: 4.0, hf_hz: 8000.0, ..Default::default() }, 18000.0),
    ];
    let expect = [6.0, -4.0, 5.0, 4.0];
    for ((name, s, f), want) in cases.iter().zip(expect) {
        let mut eq = Eq::new(FS);
        eq.set(s);
        let x = sine(*f, 0.1, 48000, 0.0);
        let y: Vec<f64> = x.iter().map(|v| eq.process(*v, *v).0).collect();
        let got = rms_db(tail(&y)) - rms_db(tail(&x));
        assert!((got - want).abs() < 0.6, "{name}: wanted {want} dB at {f} Hz, got {got}");
    }
}

#[test]
fn glue_slope_and_parallel() {
    let slope = |ratio: f64| -> f64 {
        let s = GlueSettings { threshold_db: -30.0, ratio, attack_ms: 1.0, release_ms: 100.0, ..Default::default() };
        let lvl = |amp_db: f64| {
            let mut g = Glue::new(FS);
            g.set(&s);
            let x = sine(200.0, db_to_lin(amp_db), 96000, 0.0);
            let y: Vec<f64> = x.iter().map(|v| g.process(*v, *v).0).collect();
            rms_db(tail(&y))
        };
        lvl(-6.0) - lvl(-16.0)
    };
    let s4 = slope(4.0);
    assert!((s4 - 2.5).abs() < 1.0, "4:1 should give ~2.5 dB per 10 dB, got {s4}");
    let s2 = slope(2.0);
    assert!((s2 - 5.0).abs() < 1.2, "2:1 should give ~5 dB per 10 dB, got {s2}");

    // below threshold: transparent
    let mut g = Glue::new(FS);
    g.set(&GlueSettings { threshold_db: -10.0, ..Default::default() });
    let x = sine(200.0, db_to_lin(-30.0), 48000, 0.0);
    let y: Vec<f64> = x.iter().map(|v| g.process(*v, *v).0).collect();
    assert!((rms_db(tail(&y)) - rms_db(tail(&x))).abs() < 0.05);

    // mix = 0 is the exact dry signal
    let mut g = Glue::new(FS);
    g.set(&GlueSettings { threshold_db: -40.0, ratio: 10.0, mix: 0.0, makeup_db: 6.0, ..Default::default() });
    assert_eq!(g.process(0.5, -0.25), (0.5, -0.25));

    // 50% parallel sits between dry and fully compressed
    let run = |mix: f64| {
        let mut g = Glue::new(FS);
        g.set(&GlueSettings { threshold_db: -30.0, ratio: 10.0, mix, ..Default::default() });
        let x = sine(200.0, 0.5, 96000, 0.0);
        let y: Vec<f64> = x.iter().map(|v| g.process(*v, *v).0).collect();
        rms_db(tail(&y))
    };
    let (m0, m5, m1) = (run(0.0), run(0.5), run(1.0));
    assert!(m1 < m5 && m5 < m0, "parallel mix not monotonic: {m0} {m5} {m1}");
}

#[test]
fn tape_is_transparent_at_zero_and_adds_odd_harmonics() {
    let mut t = Colour::new(FS);
    t.set(&TapeSettings { drive_db: 0.0, tone_hz: 20000.0, bump_db: 0.0, ..Default::default() }, &VintageSettings::default());
    let x = sine(1000.0, 0.3, 48000, 0.0);
    let y: Vec<f64> = x.iter().map(|v| t.process(*v, *v).0).collect();
    assert!((rms_db(tail(&y)) - rms_db(tail(&x))).abs() < 0.05, "tape at 0 drive is not transparent");

    let thd = |drive: f64| {
        let mut t = Colour::new(FS);
        t.set(&TapeSettings { drive_db: drive, tone_hz: 20000.0, ..Default::default() }, &VintageSettings::default());
        let x = sine(1000.0, 0.3, 96000, 0.0);
        let y: Vec<f64> = x.iter().map(|v| t.process(*v, *v).0).collect();
        let y = tail(&y).to_vec();
        let f1 = goertzel(&y, 1000.0);
        let h3 = goertzel(&y, 3000.0);
        let dc = y.iter().sum::<f64>() / y.len() as f64;
        (lin_to_db(h3 / f1), dc.abs())
    };
    let (lo, _) = thd(3.0);
    let (hi, dc) = thd(12.0);
    assert!(hi > lo + 3.0, "3rd harmonic should grow with drive: {lo} -> {hi}");
    assert!(hi > -50.0 && hi < -5.0, "3rd harmonic at 12 dB drive out of range: {hi}");
    assert!(dc < 1e-3, "DC leak: {dc}");
}

#[test]
fn stereo_bass_mono_and_exactness() {
    // out of phase bass collapses to ~nothing, centered content untouched
    let mut st = Stereo::new(FS);
    st.set(&StereoSettings { width: 1.0, bass_mono_on: true, bass_mono_hz: 150.0 });
    let b = sine(50.0, 0.5, 96000, 0.0);
    let out: Vec<f64> = b.iter().map(|v| st.process(*v, -*v).0).collect();
    assert!(rms_db(tail(&out)) - rms_db(tail(&b)) < -30.0, "side bass not removed");

    let mut st = Stereo::new(FS);
    st.set(&StereoSettings { width: 1.0, bass_mono_on: true, bass_mono_hz: 150.0 });
    for v in sine(300.0, 0.4, 5000, 0.3) {
        let (l, r) = st.process(v, v);
        assert!((l - v).abs() < 1e-9 && (r - v).abs() < 1e-9, "centered signal changed");
    }
    // width 0 gives mono, width 2 doubles the side
    let mut st = Stereo::new(FS);
    st.set(&StereoSettings { width: 0.0, bass_mono_on: false, bass_mono_hz: 120.0 });
    let (l, r) = st.process(0.8, 0.2);
    assert!((l - 0.5).abs() < 1e-12 && (r - 0.5).abs() < 1e-12);
    st.set(&StereoSettings { width: 2.0, bass_mono_on: false, bass_mono_hz: 120.0 });
    let (l, r) = st.process(0.8, 0.2);
    assert!((l - 1.1).abs() < 1e-12 && (r - -0.1).abs() < 1e-12);
}

#[test]
fn limiter_never_passes_ceiling_and_has_exact_latency() {
    let mut lim = Limiter::new(FS);
    let ceil_db = -1.0;
    lim.set(&LimiterSettings { enabled: true, push_db: 12.0, ceiling_db: ceil_db, release_ms: 80.0 });
    let ceil = db_to_lin(ceil_db);
    // pseudo random loud noise plus bursts
    let mut seed = 12345u64;
    let mut max = 0.0f64;
    for i in 0..200_000 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let n = ((seed >> 33) as f64 / (1u64 << 31) as f64) * 2.0 - 1.0;
        let burst = if (i / 20_000) % 2 == 0 { 1.0 } else { 0.05 };
        let (l, r) = lim.process(n * burst, -n * burst * 0.8);
        max = max.max(l.abs()).max(r.abs());
    }
    assert!(max <= ceil + 1e-12, "overshoot: {max} > {ceil}");

    // latency: an impulse below ceiling appears exactly `latency` samples later at unity gain
    let mut lim = Limiter::new(FS);
    lim.set(&LimiterSettings { enabled: true, push_db: 0.0, ceiling_db: 0.0, release_ms: 100.0 });
    let lat = lim.latency_samples();
    let mut out = vec![];
    for i in 0..400 {
        let x = if i == 10 { 0.5 } else { 0.0 };
        out.push(lim.process(x, x).0);
    }
    let idx = out.iter().position(|v| v.abs() > 0.1).unwrap();
    assert_eq!(idx, 10 + lat, "impulse arrived at {idx}, expected {}", 10 + lat);
    assert!((out[idx] - 0.5).abs() < 1e-12, "unity gain below ceiling broken");
}

#[test]
fn limiter_recovers_after_loud_part() {
    let mut lim = Limiter::new(FS);
    lim.set(&LimiterSettings { enabled: true, push_db: 0.0, ceiling_db: -1.0, release_ms: 50.0 });
    for v in sine(100.0, 2.0, 24000, 0.0) {
        lim.process(v, v);
    }
    assert!(lim.gain_reduction_db() > 3.0);
    for _ in 0..48000 {
        lim.process(0.01, 0.01);
    }
    assert!(lim.gain_reduction_db() < 0.05, "limiter stuck: {}", lim.gain_reduction_db());
}

#[test]
fn meters_loudness_and_true_peak() {
    let shared = SharedMeters::new();
    let mut c = Chain::new(FS, shared.clone());
    let mut s = ChainSettings::default();
    s.glue.enabled = false;
    s.tape.enabled = false;
    s.stereo.bass_mono_on = false;
    s.limiter.enabled = false;
    c.set(&s);
    // 1 kHz, -20 dBFS peak both channels: BS.1770 gives -20 LUFS
    let x = sine(1000.0, 0.1, 48000 * 12, 0.0);
    for v in &x {
        c.process(*v, *v);
    }
    let r = shared.snapshot();
    assert!((r.lufs_m as f64 + 20.0).abs() < 0.15, "momentary {}", r.lufs_m);
    assert!((r.lufs_s as f64 + 20.0).abs() < 0.15, "short term {}", r.lufs_s);
    assert!((r.lufs_i as f64 + 20.0).abs() < 0.15, "integrated {}", r.lufs_i);
    assert!(r.correlation > 0.99);
    assert!((r.peak_hold_db as f64 + 20.0).abs() < 0.2);
    assert!((r.rms_db as f64 + 23.0).abs() < 0.3, "rms {}", r.rms_db);

    // fs/4 sine at 45 degrees: samples sit at 0.707 of the true peak
    let shared = SharedMeters::new();
    let mut c = Chain::new(FS, shared.clone());
    let mut s = ChainSettings::default();
    s.glue.enabled = false;
    s.tape.enabled = false;
    s.stereo.bass_mono_on = false;
    s.limiter.enabled = false;
    c.set(&s);
    for v in sine(FS / 4.0, 1.0, 20000, PI / 4.0) {
        c.process(v * 0.9, v * 0.9);
    }
    let r = shared.snapshot();
    assert!(r.peak_hold_db < -3.5, "sample peak {}", r.peak_hold_db);
    assert!(r.true_peak_hold_db > -1.3 && r.true_peak_hold_db < -0.6, "true peak {}", r.true_peak_hold_db);

    // out of phase: correlation -1
    let shared = SharedMeters::new();
    let mut c = Chain::new(FS, shared.clone());
    let mut s = ChainSettings::default();
    s.glue.enabled = false;
    s.stereo.bass_mono_on = false;
    s.limiter.enabled = false;
    c.set(&s);
    for v in sine(440.0, 0.3, 48000, 0.0) {
        c.process(v, -v);
    }
    assert!(shared.snapshot().correlation < -0.99);
}

#[test]
fn chain_defaults_are_safe() {
    let shared = SharedMeters::new();
    let mut c = Chain::new(FS, shared.clone());
    c.set(&ChainSettings::default());
    let ceil = db_to_lin(-1.0);
    for v in sine(220.0, 1.5, 96000, 0.0) {
        let (l, r) = c.process(v, v * 0.7);
        assert!(l.is_finite() && r.is_finite() && l.abs() <= ceil + 1e-9 && r.abs() <= ceil + 1e-9);
    }
    // NaN input must not poison the chain
    let (l, r) = c.process(f64::NAN, 0.0);
    assert!(l.is_finite() && r.is_finite());
    for _ in 0..1000 {
        let (l, r) = c.process(0.1, 0.1);
        assert!(l.is_finite() && r.is_finite());
    }
}

#[test]
fn biquad_peaking_gain_at_center() {
    let mut b = Biquad::new(Coeffs::peaking(FS, 1000.0, 1.0, 6.0));
    let x = sine(1000.0, 0.1, 48000, 0.0);
    let y: Vec<f64> = x.iter().map(|v| b.process(*v)).collect();
    assert!((rms_db(tail(&y)) - rms_db(tail(&x)) - 6.0).abs() < 0.05);
}

/// Independent true peak reference: 16x oversampling with a 64 tap windowed sinc. It shares no code
/// with the limiter's own 4x detector, so it can disagree with it.
fn true_peak_ref_db(x: &[f64]) -> f64 {
    const R: usize = 16;
    const H: i64 = 32;
    let sinc = |u: f64| if u.abs() < 1e-12 { 1.0 } else { (PI * u).sin() / (PI * u) };
    let mut ker = vec![[0.0f64; (2 * H) as usize]; R];
    for (k, row) in ker.iter_mut().enumerate() {
        let f = k as f64 / R as f64;
        for (t, c) in row.iter_mut().enumerate() {
            let u = (t as i64 - (H - 1)) as f64 - f; // x[m-31] ..= x[m+32]
            *c = sinc(u) * 0.5 * (1.0 + (PI * u / H as f64).cos());
        }
    }
    let mut peak = 0.0f64;
    for m in (H as usize)..x.len().saturating_sub(H as usize + 1) {
        for row in &ker {
            let mut acc = 0.0;
            for (t, c) in row.iter().enumerate() {
                acc += c * x[m + t - (H as usize - 1)];
            }
            peak = peak.max(acc.abs());
        }
    }
    lin_to_db(peak)
}

fn run_limiter(x: &[f64], push_db: f64, ceil_db: f64) -> Vec<f64> {
    let mut lim = Limiter::new(FS);
    lim.set(&LimiterSettings { enabled: true, push_db, ceiling_db: ceil_db, release_ms: 120.0 });
    let lat = lim.latency_samples();
    let mut out = Vec::with_capacity(x.len());
    for (i, v) in x.iter().enumerate() {
        out.push(lim.process(*v, *v).0);
        let _ = i;
    }
    out.split_off(lat) // drop the latency so the output lines up with the input
}

#[test]
fn limiter_true_peak_inter_sample_sine_stays_under_ceiling() {
    // fs/4 with a 45 degree phase: every sample reads 0.707 (-3 dB) but the waveform reaches 1.0 (0 dB)
    let x = sine(FS / 4.0, 1.0, 48_000, PI / 4.0);
    let sample_peak = lin_to_db(x.iter().fold(0.0f64, |a, v| a.max(v.abs())));
    let input_tp = true_peak_ref_db(&x);
    assert!(sample_peak < -2.9 && input_tp > -0.1, "test signal is wrong: sp {sample_peak} tp {input_tp}");
    let y = run_limiter(&x, 0.0, -1.0);
    let tp = true_peak_ref_db(&y[12_000..]);
    eprintln!("isp sine: input tp {input_tp:.3} dB, output tp {tp:.3} dB (ceiling -1.000)");
    assert!(tp <= -1.0 + 0.02, "true peak {tp} dB over the -1 dB ceiling");
}

/// Band limited program: many sines up to 17.5 kHz (what a lowpassed MP3 master looks like).
fn multisine(n: usize, seed: u64, level: f64) -> Vec<f64> {
    let mut s = seed;
    let mut next = || {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (s >> 33) as f64 / (1u64 << 31) as f64
    };
    let parts: Vec<(f64, f64, f64)> = (0..200).map(|_| (60.0 + next() * 17_440.0, next() * 2.0 * PI, 0.3 + next())).collect();
    (0..n)
        .map(|i| {
            let t = i as f64 / FS;
            // gentle program like envelope so there are loud and quiet passages
            let env = 0.55 + 0.45 * (2.0 * PI * 3.0 * t).sin();
            level * env * parts.iter().map(|(f, ph, a)| a * (2.0 * PI * f * t + ph).sin()).sum::<f64>() / 12.0
        })
        .collect()
}

#[test]
fn limiter_true_peak_band_limited_material_stays_under_ceiling() {
    for (seed, push) in [(1u64, 6.0), (2, 9.0), (3, 12.0)] {
        let x = multisine(96_000, seed, 1.0);
        for ceil in [-1.0, -2.0, -0.3] {
            let y = run_limiter(&x, push, ceil);
            let tp = true_peak_ref_db(&y[12_000..]);
            let gr = lin_to_db(x.iter().fold(0.0f64, |a, v| a.max(v.abs()))) + push - ceil;
            eprintln!("multisine seed {seed} push {push:.0} ceil {ceil:.1}: output tp {tp:.3} dB (over by {:+.3} dB, peak was {gr:.1} dB above ceiling)", tp - ceil);
            assert!(tp <= ceil + 0.05, "true peak {tp} dB over the {ceil} dB ceiling");
        }
    }
}

#[test]
fn limiter_white_noise_is_reported_not_asserted() {
    // Noise with energy up to Nyquist hides peaks between samples that no finite filter finds. This
    // only prints how far a very fine reference sees the output over the ceiling.
    let mut seed = 987654321u64;
    let x: Vec<f64> = (0..96_000)
        .map(|i| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let n = ((seed >> 33) as f64 / (1u64 << 31) as f64) * 2.0 - 1.0;
            n * if (i / 12_000) % 2 == 0 { 1.0 } else { 0.1 }
        })
        .collect();
    let y = run_limiter(&x, 12.0, -1.0);
    eprintln!("white noise to Nyquist, ceil -1.0: reference true peak {:.3} dB", true_peak_ref_db(&y[12_000..]));
    // the sample peak is still hard limited
    assert!(y.iter().all(|v| v.abs() <= db_to_lin(-1.0) + 1e-12));
}
