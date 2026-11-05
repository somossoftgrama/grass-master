use grama_dsp::{Chain, ChainSettings, SharedMeters};
use std::time::Instant;
fn main() {
    let vintage = std::env::args().nth(1).as_deref() == Some("vintage");
    let fs = 48000.0;
    let mut c = Chain::new(fs, SharedMeters::new());
    let mut s = ChainSettings::default();
    s.eq.lf_db = 2.0; s.eq.lmf_db = -1.5; s.eq.hmf_db = 1.5; s.eq.hf_db = 2.0;
    s.glue.threshold_db = -18.0; s.glue.mix = 0.6;
    s.tape.drive_db = 6.0; s.tape.bump_db = 1.5; s.tape.tone_hz = 14000.0;
    s.limiter.push_db = 6.0;
    if vintage {
        s.vintage = grama_dsp::vintage::VintageSettings { enabled: true, mode: grama_dsp::vintage::VintageMode::Tape, drive_db: 8.0, mix: 1.0 };
    }
    c.set(&s);
    let secs = 300usize;
    let n = (fs as usize) * secs;
    let mut acc = 0.0;
    let t = Instant::now();
    for i in 0..n {
        let x = ((i as f64) * 0.05).sin() * 0.4 + ((i as f64) * 0.37).sin() * 0.2;
        let (l, r) = c.process(x, x * 0.8);
        acc += l + r;
    }
    let el = t.elapsed().as_secs_f64();
    println!("{} s of stereo audio in {:.3} s -> {:.1}x realtime, CPU ~{:.2}% of one core (acc {:.3})", secs, el, secs as f64 / el, 100.0 * el / secs as f64, acc);
}
