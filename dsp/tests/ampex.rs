//! Tape stage (Ampex ATR-102 model) against the published data. Sources and the fit:
//! docs/HARDWARE_REFERENCES.md, tools/bench/fit_tape_curve.py, tools/bench/reference/.
use grama_dsp::colour::Colour;
use grama_dsp::tape::TapeSettings;
use grama_dsp::vintage::VintageSettings;
use std::f64::consts::PI;

const FS: f64 = 48000.0;
/// 0 VU is -12 dBFS.
const OP_DB: f64 = -12.0;

fn run(f: f64, over_op_db: f64, s: TapeSettings, secs: f64) -> Vec<f64> {
    let mut c = Colour::new(FS);
    c.set(&s, &VintageSettings::default());
    let a = 10f64.powf((OP_DB + over_op_db) / 20.0);
    let n = (secs * FS) as usize;
    let y: Vec<f64> = (0..n).map(|i| c.process(a * (2.0 * PI * f * i as f64 / FS).sin(), a * (2.0 * PI * f * i as f64 / FS).sin()).0).collect();
    y[n / 2..].to_vec()
}
fn tone(y: &[f64], f: f64, start: usize) -> f64 {
    // amplitude of the component at f (Goertzel by correlation over whole cycles is not needed: long window)
    let (mut re, mut im) = (0.0, 0.0);
    for (i, v) in y.iter().enumerate() {
        let ph = 2.0 * PI * f * (i + start) as f64 / FS;
        re += v * ph.cos();
        im += v * ph.sin();
    }
    (re * re + im * im).sqrt() * 2.0 / y.len() as f64
}
fn db(x: f64) -> f64 {
    20.0 * x.max(1e-15).log10()
}
fn on(ips: f64, drive: f64) -> TapeSettings {
    TapeSettings { enabled: true, ips, drive_db: drive, mix: 1.0 }
}
/// Gain (dB) of the fundamental for a tone `over_op_db` above 0 VU.
fn gain(f: f64, over_op_db: f64, s: TapeSettings) -> f64 {
    let secs = 1.0;
    let y = run(f, over_op_db, s, secs);
    let a = 10f64.powf((OP_DB + over_op_db) / 20.0);
    db(tone(&y, f, (secs * FS) as usize / 2)) - db(a)
}

#[test]
fn small_signal_gain_is_unity_and_drive_is_level_matched() {
    for drive in [0.0, 6.0, 12.0] {
        let g = gain(1000.0, -40.0 - drive, on(30.0, drive));
        assert!(g.abs() < 0.1, "drive {drive}: gain {g} dB at 1 kHz");
    }
}

#[test]
fn third_harmonic_follows_the_data_sheet() {
    // ATR master tape sheet, ATR-102 at 30 ips, 1 kHz: 0.032, 0.096, 0.28, 0.49 and 3 % at 0, 6, 10, 12, 18 dB.
    let table = [(0.0, 0.032, 0.65, 1.35), (6.0, 0.096, 0.8, 1.35), (10.0, 0.28, 0.8, 1.35), (12.0, 0.49, 0.8, 1.3), (18.0, 3.0, 0.55, 1.2)];
    for (lvl, pct, lo, hi) in table {
        let y = run(1000.0, lvl, on(30.0, 0.0), 1.0);
        let st = (FS as usize) / 2;
        let h3 = 100.0 * tone(&y, 3000.0, st) / tone(&y, 1000.0, st);
        assert!(h3 > pct * lo && h3 < pct * hi, "+{lvl} dB: H3 {h3:.3} % vs data sheet {pct} %");
    }
}

#[test]
fn highs_saturate_earlier_than_the_mids() {
    // Saturation output level (linearity within 1 dB): 23.5 dB at 1 kHz, 16.1 dB at 10 kHz, 15.2 dB at 16 kHz.
    let sat = |f: f64| {
        let small = gain(f, -30.0, on(30.0, 0.0));
        let mut l = 0.0;
        while gain(f, l, on(30.0, 0.0)) > small - 1.0 && l < 40.0 {
            l += 0.25;
        }
        l
    };
    let (s1, s10, s16) = (sat(1000.0), sat(10000.0), sat(16000.0));
    eprintln!("1 dB compression at 1 kHz +{s1} dB, 10 kHz +{s10}, 16 kHz +{s16}");
    assert!(s1 - s10 > 5.5 && s1 - s10 < 9.5, "1 kHz vs 10 kHz headroom gap {} dB (data sheet 7.4)", s1 - s10);
    assert!(s10 - s16 > -0.5 && s10 - s16 < 2.5, "10 kHz vs 16 kHz gap {} dB (data sheet 0.9)", s10 - s16);
}

#[test]
fn response_at_30_ips_matches_the_digitised_atr_102_curve() {
    // Jack Endino's measured ATR-102, 30 ips (digitised, +-0.1 dB). dB relative to 1 kHz.
    let pts = [(20.0, -4.31), (25.0, -2.05), (30.0, -0.84), (40.0, -0.34), (60.0, -0.36), (80.0, 0.40), (100.0, 0.18), (200.0, -0.30), (300.0, -0.32), (4000.0, -0.12), (10000.0, -0.12), (16000.0, 0.12), (20000.0, 0.06)];
    let r1k = gain(1000.0, -40.0, on(30.0, 0.0));
    for (f, want) in pts {
        let g = gain(f, -40.0, on(30.0, 0.0)) - r1k;
        assert!((g - want).abs() < 0.45, "{f} Hz: {g:.2} dB, measured {want} dB");
    }
}

#[test]
fn response_at_15_ips() {
    let r1k = gain(1000.0, -40.0, on(15.0, 0.0));
    let g16 = gain(16000.0, -40.0, on(15.0, 0.0)) - r1k;
    let g20 = gain(20000.0, -40.0, on(15.0, 0.0)) - r1k;
    assert!((g16 + 1.2).abs() < 0.4 && (g20 + 3.0).abs() < 0.6, "16 kHz {g16:.2} dB, 20 kHz {g20:.2} dB (reported -1.2 and -3)");
    // the head bump sits an octave lower than at 30 ips
    let peak = |ips: f64| {
        let mut best = (0.0, -9.0);
        let mut f = 30.0;
        while f < 160.0 {
            let g = gain(f, -40.0, on(ips, 0.0)) - r1k;
            if g > best.1 {
                best = (f, g);
            }
            f *= 1.05;
        }
        best
    };
    let (f15, f30) = (peak(15.0).0, peak(30.0).0);
    assert!(f15 < f30 * 0.65, "bump at {f15} Hz (15 ips) vs {f30} Hz (30 ips)");
}

#[test]
fn output_holds_when_driven_hard_and_mix_zero_is_dry() {
    let g24 = gain(1000.0, 24.0, on(30.0, 0.0)) + 24.0;
    let g40 = gain(1000.0, 40.0, on(30.0, 0.0)) + 40.0;
    assert!(g40 > g24 - 0.5, "output fell when overdriven: {g24} dB then {g40} dB");
    let y = run(1000.0, 12.0, TapeSettings { mix: 0.0, ..on(15.0, 0.0) }, 1.0);
    let a = 10f64.powf((OP_DB + 12.0) / 20.0);
    assert!((db(tone(&y, 1000.0, (FS as usize) / 2)) - db(a)).abs() < 0.05, "mix 0 is not the dry signal");
}
