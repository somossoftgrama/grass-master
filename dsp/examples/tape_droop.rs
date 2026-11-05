use grama_dsp::colour::Colour;
use grama_dsp::tape::TapeSettings;
use grama_dsp::vintage::VintageSettings;
use grama_dsp::lin_to_db;
use std::f64::consts::PI;
fn main() {
    let fs = 48000.0;
    for drive in [0.0, 0.04, 0.06, 0.5, 3.0] {
        let mut t = Colour::new(fs);
        t.set(&TapeSettings { enabled: true, drive_db: drive, tone_hz: 20000.0, bump_db: 0.0, mix: 1.0 }, &VintageSettings::default());
        let mut row = format!("tape drive {drive:4.2} dB, -50 dBFS tone gain:");
        for f in [1000.0, 4000.0, 8000.0, 12000.0, 16000.0] {
            let n = 96000;
            let x: Vec<f64> = (0..n).map(|i| 0.00316 * (2.0 * PI * f * i as f64 / fs).sin()).collect();
            let y: Vec<f64> = x.iter().map(|v| t.process(*v, *v).0).collect();
            let (mut a, mut b, mut c, mut d) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
            for i in 24000..n { let w = 2.0 * PI * f * i as f64 / fs; a += x[i] * w.cos(); b += x[i] * w.sin(); c += y[i] * w.cos(); d += y[i] * w.sin(); }
            row += &format!("  {:.0}k {:+.2}", f / 1000.0, lin_to_db((c * c + d * d).sqrt() / (a * a + b * b).sqrt()));
        }
        println!("{row}");
    }
}
