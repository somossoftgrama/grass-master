use grama_dsp::{Chain, ChainSettings, SharedMeters};
use std::time::Instant;
fn main() {
    let fs = 48000.0;
    let mut c = Chain::new(fs, SharedMeters::new());
    let mut s = ChainSettings::default();
    s.eq.lf_db = 2.0; s.eq.mid_db = -1.5; s.eq.hf_db = 2.0;
    s.glue.threshold_db = -18.0; s.glue.mix = 0.6;
    s.tape.enabled = true; s.tape.drive_db = 6.0;
    s.limiter = grama_dsp::limiter::LimiterSettings::pushed(6.0, -1.0, 120.0); s.limiter.arc = true;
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
