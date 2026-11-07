//! EQ (Neve 1084 model): positions, ranges and filters from the AMS Neve manual.
use grama_dsp::eq::{Eq, EqSettings, HF_HZ, HPF_HZ, LF_HZ, LPF_HZ, MID_HZ};
use std::f64::consts::PI;

const FS: f64 = 48000.0;

fn gain(s: &EqSettings, f: f64) -> f64 {
    let mut e = Eq::new(FS);
    e.set(s);
    let n = 48_000;
    let x: Vec<f64> = (0..n).map(|i| 0.1 * (2.0 * PI * f * i as f64 / FS).sin()).collect();
    let y: Vec<f64> = x.iter().map(|v| e.process(*v, *v).0).collect();
    let rms = |v: &[f64]| (v[n / 2..].iter().map(|a| a * a).sum::<f64>() / (n / 2) as f64).sqrt();
    20.0 * (rms(&y) / rms(&x)).log10()
}
fn flat() -> EqSettings {
    EqSettings::default()
}

#[test]
fn flat_is_bit_exact() {
    let mut e = Eq::new(FS);
    e.set(&flat());
    assert_eq!(e.process(0.37, -0.12), (0.37, -0.12));
}

#[test]
fn mid_band_hits_its_gain_at_every_position() {
    for f in MID_HZ {
        for db in [-18.0, -9.0, 9.0, 18.0] {
            let g = gain(&EqSettings { mid_db: db, mid_hz: f, ..flat() }, f);
            assert!((g - db).abs() < 0.3, "{f} Hz {db} dB: got {g}");
        }
    }
    // the Hi Q switch narrows the bell: less gain an octave away
    let wide = gain(&EqSettings { mid_db: 12.0, mid_hz: 1600.0, ..flat() }, 800.0);
    let narrow = gain(&EqSettings { mid_db: 12.0, mid_hz: 1600.0, mid_hiq: true, ..flat() }, 800.0);
    assert!(narrow < wide - 0.4, "hi Q {narrow} dB vs {wide} dB");
}

#[test]
fn shelves_reach_their_gain_and_stop_at_the_ranges() {
    for f in LF_HZ {
        let g = gain(&EqSettings { lf_db: 16.0, lf_hz: f, ..flat() }, f / 8.0);
        assert!((g - 16.0).abs() < 1.5, "low shelf {f} Hz: {g} dB an octave below");
        let half = gain(&EqSettings { lf_db: 16.0, lf_hz: f, ..flat() }, f);
        assert!(half > 5.0 && half < 11.0, "low shelf {f} Hz at the corner {half} dB");
    }
    for f in HF_HZ {
        let g = gain(&EqSettings { hf_db: -16.0, hf_hz: f, ..flat() }, (f * 1.9).min(21000.0));
        assert!(g < -11.0, "high shelf {f} Hz: {g} dB above it");
    }
    // range clamp: 30 dB asked on the low shelf is 16 dB
    let g = gain(&EqSettings { lf_db: 30.0, lf_hz: 60.0, ..flat() }, 10.0);
    assert!(g < 17.5, "clamp {g}");
}

#[test]
fn filters_are_18_db_per_octave() {
    for f in HPF_HZ {
        let s = EqSettings { hpf_hz: f, ..flat() };
        let (at, oct) = (gain(&s, f), gain(&s, f / 2.0));
        assert!((at + 3.0).abs() < 0.5, "hpf {f}: {at} dB at the corner");
        assert!((oct + 18.1).abs() < 1.2, "hpf {f}: {oct} dB an octave below");
    }
    for f in LPF_HZ {
        let s = EqSettings { lpf_hz: f, ..flat() };
        let at = gain(&s, f);
        assert!((at + 3.0).abs() < 0.6, "lpf {f}: {at} dB at the corner");
        if f <= 8000.0 {
            // bilinear warping makes the digital filter steeper than the analog one near Nyquist: compare at 1.4 f
            let analog = -10.0 * (1.0 + 1.4f64.powi(6)).log10();
            let got = gain(&s, f * 1.4);
            assert!((got - analog).abs() < 3.5, "lpf {f}: {got} dB at 1.4 f, analog {analog}");
        }
    }
}

#[test]
fn values_snap_to_the_switch_positions() {
    let a = EqSettings { lf_db: 8.0, lf_hz: 70.0, mid_db: 6.0, mid_hz: 1500.0, hf_db: 5.0, hf_hz: 11000.0, ..flat() };
    let b = EqSettings { lf_db: 8.0, lf_hz: 60.0, mid_db: 6.0, mid_hz: 1600.0, hf_db: 5.0, hf_hz: 12000.0, ..flat() };
    for f in [50.0, 500.0, 1600.0, 9000.0] {
        assert_eq!(gain(&a, f), gain(&b, f));
    }
}

#[test]
fn response_db_matches_the_measured_filter() {
    // the editor curve must show what the audio does
    let s = EqSettings { enabled: true, lf_db: 9.0, lf_hz: 110.0, mid_db: -7.0, mid_hz: 3200.0, mid_hiq: true, hf_db: 5.0, hf_hz: 12000.0, hpf_hz: 70.0, lpf_hz: 14000.0 };
    for f in [40.0, 100.0, 500.0, 3200.0, 9000.0, 13000.0] {
        let shown = grama_dsp::eq::response_db(&s, 48000.0, f);
        let got = gain(&s, f);
        assert!((shown - got).abs() < 0.05, "{f} Hz: curve {shown} dB, filter {got} dB");
    }
}
