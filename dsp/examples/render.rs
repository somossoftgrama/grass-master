//! Offline renderer for the measurement bench (tools/bench). Reads a float32 WAV, runs it through the
//! chain with key=value settings, writes a float32 WAV aligned with the input (latency removed).
//! usage: render <in.wav> <out.wav> [key=value ...]
//! Module switches (1 on, 0 off, default on): en_eq en_glue en_tape en_vint en_lim. Defaults: every
//! module that changes level or tone is neutral (EQ 0 dB, tape and vintage off unless asked).
//! Keys: trim hpf lf lfhz lmf lmfhz lmfq hmf hmfhz hmfq hf hfhz thr ratio att rel auto makeup mix schp
//!   drive tone bump tmix vmode(0 console,1 tube,2 tape) vdrive vmix push ceil limrel
//! Prints one line: latency=<samples> fs=<Hz>.
use grama_dsp::vintage::VintageMode;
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

fn write_wav(path: &str, fs: f64, out: &[[f64; 2]]) {
    let n = (out.len() * 8) as u32;
    let mut w = Vec::new();
    w.extend_from_slice(b"RIFF"); w.extend_from_slice(&(36 + n).to_le_bytes()); w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes()); w.extend_from_slice(&3u16.to_le_bytes()); w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&(fs as u32).to_le_bytes()); w.extend_from_slice(&((fs as u32) * 8).to_le_bytes());
    w.extend_from_slice(&8u16.to_le_bytes()); w.extend_from_slice(&32u16.to_le_bytes()); w.extend_from_slice(b"data"); w.extend_from_slice(&n.to_le_bytes());
    for f in out { for v in f { w.extend_from_slice(&(*v as f32).to_le_bytes()); } }
    std::fs::write(path, w).unwrap();
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (x, fs) = read_wav(&a[1]);
    let kv: HashMap<String, f64> = a[3..].iter().filter_map(|s| s.split_once('=')).map(|(k, v)| (k.to_string(), v.parse().unwrap())).collect();
    let g = |k: &str, d: f64| *kv.get(k).unwrap_or(&d);
    let on = |k: &str, d: f64| g(k, d) > 0.5;
    let mut s = ChainSettings::default();
    s.input.trim_db = g("trim", 0.0);
    s.input.hpf_on = kv.contains_key("hpf");
    s.input.hpf_hz = g("hpf", 30.0);
    s.eq.enabled = on("en_eq", 1.0);
    s.eq.lf_db = g("lf", 0.0); s.eq.lf_hz = g("lfhz", 80.0);
    s.eq.lmf_db = g("lmf", 0.0); s.eq.lmf_hz = g("lmfhz", 500.0); s.eq.lmf_q = g("lmfq", 1.0);
    s.eq.hmf_db = g("hmf", 0.0); s.eq.hmf_hz = g("hmfhz", 3000.0); s.eq.hmf_q = g("hmfq", 1.0);
    s.eq.hf_db = g("hf", 0.0); s.eq.hf_hz = g("hfhz", 10000.0);
    s.glue.enabled = on("en_glue", 1.0);
    s.glue.threshold_db = g("thr", -8.0); s.glue.ratio = g("ratio", 2.0);
    s.glue.attack_ms = g("att", 10.0); s.glue.release_ms = g("rel", 300.0);
    s.glue.auto_release = on("auto", 0.0);
    s.glue.makeup_db = g("makeup", 0.0); s.glue.mix = g("mix", 1.0);
    s.glue.sc_hpf_hz = g("schp", 90.0);
    s.tape.enabled = on("en_tape", 0.0);
    s.tape.drive_db = g("drive", 0.0); s.tape.tone_hz = g("tone", 16000.0); s.tape.bump_db = g("bump", 0.0); s.tape.mix = g("tmix", 1.0);
    s.vintage.enabled = on("en_vint", 0.0);
    s.vintage.mode = match g("vmode", 0.0) as i32 { 0 => VintageMode::Console, 1 => VintageMode::Tube, _ => VintageMode::Tape };
    s.vintage.drive_db = g("vdrive", 0.0); s.vintage.mix = g("vmix", 1.0);
    s.limiter.enabled = on("en_lim", 0.0);
    s.limiter.push_db = g("push", 0.0); s.limiter.ceiling_db = g("ceil", -1.0); s.limiter.release_ms = g("limrel", 120.0);
    let mut c = Chain::new(fs, SharedMeters::new());
    c.set(&s);
    let lat = c.latency_samples();
    let mut out = Vec::with_capacity(x.len());
    for i in 0..x.len() + lat {
        let f = if i < x.len() { x[i] } else { [0.0, 0.0] };
        let (l, r) = c.process(f[0], f[1]);
        if i >= lat { out.push([l, r]); }
    }
    write_wav(&a[2], fs, &out);
    println!("latency={} fs={}", lat, fs);
}
