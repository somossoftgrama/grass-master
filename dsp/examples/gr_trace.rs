//! Runs a float32 WAV through the chain and prints glue and limiter gain reduction over time.
//! usage: gr_trace <in.wav> [key=value ...]   keys: trim hpf lf lfhz lmf lmfhz hmf hmfhz hf hfhz
//!   thr ratio att rel makeup mix drive bump push ceil limrel  (glue/limiter/tape, plain units)
use grama_dsp::{Chain, ChainSettings, SharedMeters};
use std::collections::HashMap;

fn read_wav(p: &str) -> (Vec<[f64; 2]>, f64) {
    let b = std::fs::read(p).unwrap();
    let (mut i, mut ch, mut fs, mut data) = (12usize, 2usize, 44100.0, &b[0..0]);
    while i + 8 <= b.len() {
        let id = &b[i..i + 4];
        let sz = u32::from_le_bytes([b[i + 4], b[i + 5], b[i + 6], b[i + 7]]) as usize;
        if id == b"fmt " {
            ch = u16::from_le_bytes([b[i + 10], b[i + 11]]) as usize;
            fs = u32::from_le_bytes([b[i + 12], b[i + 13], b[i + 14], b[i + 15]]) as f64;
            assert_eq!(u16::from_le_bytes([b[i + 22], b[i + 23]]), 32, "need float32");
        }
        if id == b"data" {
            data = &b[i + 8..i + 8 + sz];
            break;
        }
        i += 8 + sz + (sz & 1);
    }
    let v: Vec<f32> = data.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    (v.chunks_exact(ch).map(|f| [f[0] as f64, f[ch - 1] as f64]).collect(), fs)
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (x, fs) = read_wav(&a[1]);
    let kv: HashMap<String, f64> = a[2..].iter().filter_map(|s| s.split_once('=')).map(|(k, v)| (k.to_string(), v.parse().unwrap())).collect();
    let g = |k: &str, d: f64| *kv.get(k).unwrap_or(&d);
    let mut s = ChainSettings::default();
    s.input.trim_db = g("trim", 0.0);
    s.input.hpf_on = true;
    s.input.hpf_hz = g("hpf", 30.0);
    s.eq.lf_db = g("lf", 0.0); s.eq.lf_hz = g("lfhz", 80.0);
    s.eq.lmf_db = g("lmf", 0.0); s.eq.lmf_hz = g("lmfhz", 500.0);
    s.eq.hmf_db = g("hmf", 0.0); s.eq.hmf_hz = g("hmfhz", 3000.0);
    s.eq.hf_db = g("hf", 0.0); s.eq.hf_hz = g("hfhz", 10000.0);
    s.glue.threshold_db = g("thr", -8.0); s.glue.ratio = g("ratio", 2.0);
    s.glue.attack_ms = g("att", 10.0); s.glue.release_ms = g("rel", 300.0);
    s.glue.makeup_db = g("makeup", 0.0); s.glue.mix = g("mix", 1.0);
    s.glue.sc_hpf_hz = g("schp", 90.0);
    s.tape.enabled = kv.contains_key("drive"); s.tape.drive_db = g("drive", 0.0);
    s.limiter.push_db = g("push", 0.0); s.limiter.ceiling_db = g("ceil", -1.0); s.limiter.release_ms = g("limrel", 120.0);
    let sh = SharedMeters::new();
    let mut c = Chain::new(fs, sh);
    c.set(&s);
    let win = fs as usize; // 1 s windows
    let (mut gs, mut ls, mut gmax, mut lmax, mut n) = (0.0, 0.0, 0.0f64, 0.0f64, 0usize);
    let (mut g_all, mut l_all, mut tot) = (0.0, 0.0, 0usize);
    let mut rows = vec![];
    let mut outbuf: Vec<f32> = Vec::new();
    let want_out = std::env::var("OUT").ok();
    for (i, f) in x.iter().enumerate() {
        let (ol, or) = c.process(f[0], f[1]);
        if want_out.is_some() { outbuf.push(ol as f32); outbuf.push(or as f32); }
        let r = c.meter().readings();
        // instantaneous values live in the shared bridge; use the meter's windowed reading as an upper bound
        let (gr, lr) = (r.glue_gr_db as f64, r.limiter_gr_db as f64);
        gs += gr; ls += lr; gmax = gmax.max(gr); lmax = lmax.max(lr); n += 1;
        g_all += gr; l_all += lr; tot += 1;
        if (i + 1) % win == 0 {
            rows.push((i / win, gs / n as f64, gmax, ls / n as f64, lmax));
            gs = 0.0; ls = 0.0; gmax = 0.0; lmax = 0.0; n = 0;
        }
    }
    println!("sec   glue avg/max dB   limiter avg/max dB   (settings: {:?})", kv);
    for (t, ga, gm, la, lm) in &rows {
        if (6..14).contains(t) || t % 30 == 0 { println!("{t:3}   {ga:5.2} / {gm:5.2}      {la:5.2} / {lm:5.2}"); }
    }
    if let Some(path) = want_out {
        let n = (outbuf.len() * 4) as u32;
        let mut w = Vec::new();
        w.extend_from_slice(b"RIFF"); w.extend_from_slice(&(36 + n).to_le_bytes()); w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes()); w.extend_from_slice(&3u16.to_le_bytes()); w.extend_from_slice(&2u16.to_le_bytes());
        w.extend_from_slice(&(fs as u32).to_le_bytes()); w.extend_from_slice(&((fs as u32) * 8).to_le_bytes());
        w.extend_from_slice(&8u16.to_le_bytes()); w.extend_from_slice(&32u16.to_le_bytes()); w.extend_from_slice(b"data"); w.extend_from_slice(&n.to_le_bytes());
        for v in &outbuf { w.extend_from_slice(&v.to_le_bytes()); }
        std::fs::write(path, w).unwrap();
    }
    let r = c.meter().readings();
    println!("LUFS integrado {:.1}  true peak max {:.2} dBTP", r.lufs_i, r.true_peak_hold_db);
    println!("TOTAL avg glue {:.2} dB, avg limiter {:.2} dB over {} s", g_all / tot as f64, l_all / tot as f64, tot / win);
}
