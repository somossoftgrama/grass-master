use grama_dsp::{Chain, ChainSettings, SharedMeters};

fn main() {
    let fs = 48000.0f64;
    let shared = SharedMeters::new();
    let mut c = Chain::new(fs, shared.clone());
    let s = ChainSettings::default();
    c.set(&s);
    let tau = 2.0 * std::f64::consts::PI;
    let mut max_glue = 0.0f32;
    let mut max_lim = 0.0f32;
    for i in 0..(48000 * 6) {
        let t = i as f64 / fs;
        let env = 0.55 + 0.45 * (tau * 0.8 * t).sin();
        let a = (0.5 * (tau * 110.0 * t).sin() + 0.3 * (tau * 440.0 * t).sin() + 0.15 * (tau * 2100.0 * t).sin()) * env * 0.9;
        let b = (0.5 * (tau * 110.0 * t).sin() + 0.3 * (tau * 523.0 * t).sin() + 0.15 * (tau * 1700.0 * t).sin()) * env * 0.9;
        c.process(a, 0.5 * a + 0.5 * b);
        if i % 4800 == 0 {
            let r = shared.snapshot();
            max_glue = max_glue.max(r.glue_gr_db);
            max_lim = max_lim.max(r.limiter_gr_db);
            println!("t={:.1}s peakL={:.1} glueGR={:.2} limGR={:.2} meter.readings.glue={:.2}", t, r.peak_l_db, r.glue_gr_db, r.limiter_gr_db, c.meter().readings().glue_gr_db);
        }
    }
    println!("max glue GR seen = {max_glue:.2} dB, max limiter GR = {max_lim:.2} dB");
}
