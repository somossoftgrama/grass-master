"""Measurement bench for Grass Master modules (offline, runs the dsp crate through
dsp/examples/render.rs). Needs numpy. Run from a folder that has no stray enum.py.
Every measurement function takes the render keys of the module under test, so the same code
measures the plugin before and after each hardware adaptation, and can be pointed at a reference
WAV rendered by something else (render_ref hook) later."""
import json, os, struct, subprocess, tempfile
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
BIN = os.path.join(REPO, "target", "release", "examples", "render")
FS = 48000


def write_wav(path, x, fs=FS):
    x = np.asarray(x, dtype=np.float32)
    if x.ndim == 1:
        x = np.stack([x, x], axis=1)
    data = x.astype("<f4").tobytes()
    hdr = b"RIFF" + struct.pack("<I", 36 + len(data)) + b"WAVEfmt " + struct.pack("<IHHIIHH", 16, 3, 2, fs, fs * 8, 8, 32) + b"data" + struct.pack("<I", len(data))
    open(path, "wb").write(hdr + data)


def read_wav(path):
    b = open(path, "rb").read()
    i = 12
    while i + 8 <= len(b):
        cid, sz = b[i:i + 4], struct.unpack("<I", b[i + 4:i + 8])[0]
        if cid == b"data":
            a = np.frombuffer(b[i + 8:i + 8 + sz], dtype="<f4").astype(np.float64)
            return a.reshape(-1, 2)
        i += 8 + sz + (sz & 1)
    raise ValueError("no data chunk")


def render(x, **kw):
    """x: mono or stereo float array. kw: render.rs keys. Returns stereo array aligned with input."""
    with tempfile.TemporaryDirectory() as d:
        a, b = os.path.join(d, "in.wav"), os.path.join(d, "out.wav")
        write_wav(a, x)
        args = [BIN, a, b] + [f"{k}={v}" for k, v in kw.items()]
        r = subprocess.run(args, capture_output=True, text=True, check=True)
        return read_wav(b)


def db(x):
    return 20 * np.log10(np.maximum(x, 1e-12))


def sine(f, level_db, secs, fs=FS):
    t = np.arange(int(secs * fs)) / fs
    return 10 ** (level_db / 20) * np.sin(2 * np.pi * f * t)


def rms(x):
    return float(np.sqrt(np.mean(np.square(x))))


def static_curve(levels=range(-40, 1, 4), f=1000.0, **kw):
    """Steady state gain (dB) of a 1 kHz tone at each input level. Last 0.6 s of 2 s."""
    out = []
    for lv in levels:
        x = sine(f, lv, 2.0)
        y = render(x, **kw)[:, 0]
        n = int(0.6 * FS)
        out.append((lv, round(db(rms(y[-n:])) - db(rms(x[-n:])), 3)))
    return out


def envelope_db(y, win_ms=1.0):
    """Peak-hold envelope per window, in dB."""
    n = max(1, int(win_ms * FS / 1000))
    m = len(y) // n
    return db(np.abs(y[:m * n]).reshape(m, n).max(axis=1))


def step_response(lo_db=-30.0, hi_db=-10.0, f=1000.0, **kw):
    """Tone at lo for 1 s, hi for 1.5 s, lo for 3 s. Returns gain change (dB) vs time and the times
    (ms) to reach 63 % and 90 % of the final gain reduction after the up step, and 63 % / 90 % of the
    recovery after the down step."""
    x = np.concatenate([sine(f, lo_db, 1.0), sine(f, hi_db, 1.5), sine(f, lo_db, 3.0)])
    y = render(x, **kw)[:, 0]
    # gain in dB per 0.5 ms window using peak envelope (sine peak = level)
    ex, ey = envelope_db(x, 0.5), envelope_db(y, 0.5)
    g = ey - ex
    w = 0.5e-3
    base = np.median(g[int(0.5 / w):int(0.95 / w)])
    t_up0 = int(1.0 / w)
    t_dn0 = int(2.5 / w)
    final_gr = np.median(g[t_dn0 - int(0.1 / w):t_dn0]) - base
    rec_end = np.median(g[-int(0.3 / w):]) - base
    def first_cross(seg, start, target, below):
        for i, v in enumerate(seg):
            if (v <= target) if below else (v >= target):
                return round(i * w * 1000, 2)
        return None
    up = g[t_up0:t_dn0] - base
    dn = g[t_dn0:] - base
    res = {"base_gain_db": round(float(base), 3), "gr_hold_db": round(float(final_gr), 3)}
    if final_gr < -0.05:
        res["attack_63_ms"] = first_cross(up, 0, 0.63 * final_gr, True)
        res["attack_90_ms"] = first_cross(up, 0, 0.90 * final_gr, True)
        tgt = lambda p: final_gr + p * (rec_end - final_gr)
        res["release_63_ms"] = first_cross(dn, 0, tgt(0.63), False)
        res["release_90_ms"] = first_cross(dn, 0, tgt(0.90), False)
        res["overshoot_db"] = round(float(np.min(up) - final_gr), 3)
    return res


def freq_response(freqs, level_db=-30.0, **kw):
    """Gain (dB) at each frequency (tone, steady state)."""
    out = []
    for f in freqs:
        x = sine(f, level_db, 1.2)
        y = render(x, **kw)[:, 0]
        n = int(0.5 * FS)
        out.append((f, round(db(rms(y[-n:])) - db(rms(x[-n:])), 3)))
    return out


def thd(f, level_db, nharm=8, **kw):
    """THD (dBc), and harmonic levels (dBc to the fundamental) of a sine through the chain."""
    secs = 1.0
    x = sine(f, level_db, secs)
    y = render(x, **kw)[:, 0]
    n = int(0.5 * FS)
    seg = y[-n:] * np.hanning(n)
    sp = np.abs(np.fft.rfft(seg))
    fr = np.fft.rfftfreq(n, 1 / FS)
    def peak(fq):
        k = int(round(fq * n / FS))
        return sp[max(0, k - 3):k + 4].max()
    fund = peak(f)
    hs = [peak(f * h) / fund for h in range(2, nharm + 1) if f * h < FS / 2 - 500]
    tot = np.sqrt(np.sum(np.square(hs)))
    return {"thd_db": round(float(db(tot)), 2), "h": [round(float(db(h)), 1) for h in hs]}


def save(name, obj):
    p = os.path.join(HERE, "results", name + ".json")
    json.dump(obj, open(p, "w"), indent=1)
    return p
