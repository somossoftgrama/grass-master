"""Grass Master test bench: runs SoundCraft (soundcraft-cli.exe) on the home PC, bounces audio through the
installed Windows .clap and checks the results here. Pure stdlib.

usage: pc_tests.py [test names...]   (default: all)
"""
import json, math, os, struct, subprocess, sys, time
from array import array

SCR = os.path.expanduser(os.environ.get("GM_WORK", "~/gm-work"))
LOCAL = os.path.join(SCR, "pctest")
KEY = os.path.expanduser(os.environ.get("GM_PC_KEY", "~/.ssh/id_ed25519"))
PC = os.environ["GM_PC"]
PCUSER = os.environ.get("GM_PC_USERDIR", "C:/Users/YOUR_USER")  # Windows user folder on the test PC
PCDIR = PCUSER + "/AppData/Local/Temp/gt"
PCDIR_W = PCDIR.replace("/", "\\")
CLI = r'"C:\Program Files\SoundCraft\soundcraft-cli.exe"'
PLUGIN = "clap:com.softgrama.grass-master"
FS = 48000

# --- parameter ids by name (tools/params.txt, from the Linux probe: PARAMDUMP=1 sc-probe <dir>; ids are hashes of the stable param ids) ---
IDS = {}
for line in open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "params.txt")):
    _, rest = line.strip().split(" ", 1)
    pid, name = rest.split("|")[:2]
    IDS[name] = pid


def P(**kw):
    """name -> normalized value; keys use underscores for spaces."""
    return {IDS[k.replace("_", " ")]: v for k, v in kw.items()}


# plain -> normalized helpers (nih-plug exposes normalized values to the host)
def lin(v, lo, hi):
    return (v - lo) / (hi - lo)


# --- remote helpers ---
def ssh(cmd, timeout=240):
    r = subprocess.run(["ssh", "-i", KEY, "-o", "BatchMode=yes", "-o", "ConnectTimeout=15", PC, cmd],
                       capture_output=True, text=True, timeout=timeout)
    return r.returncode, (r.stdout + r.stderr).replace("\r", "")


def scp_to(local, remote):
    r = subprocess.run(["scp", "-q", "-i", KEY, "-o", "BatchMode=yes", local, f"{PC}:{remote}"], capture_output=True, text=True)
    assert r.returncode == 0, r.stderr


def scp_from(remote, local):
    r = subprocess.run(["scp", "-q", "-i", KEY, "-o", "BatchMode=yes", f"{PC}:{remote}", local], capture_output=True, text=True)
    assert r.returncode == 0, r.stderr


def run_script(name, lines, extra="", timeout=300):
    path = os.path.join(LOCAL, name + ".txt")
    open(path, "w").write("\n".join(lines) + "\n")
    scp_to(path, f"{PCDIR}/{name}.txt")
    t0 = time.time()
    rc, out = ssh(f'{CLI} script "{PCDIR_W}\\{name}.txt" {extra}', timeout=timeout)
    return rc, out, time.time() - t0


def fetch(name):
    local = os.path.join(LOCAL, name)
    scp_from(f"{PCDIR}/{name}", local)
    return read_wav(local)


# --- audio helpers ---
def read_wav(path):
    b = open(path, "rb").read()
    assert b[:4] == b"RIFF"
    pos = 12
    fmt = None
    while pos < len(b):
        cid = b[pos:pos + 4]
        sz = struct.unpack_from("<I", b, pos + 4)[0]
        if cid == b"fmt ":
            fmt = struct.unpack_from("<HHIIHH", b, pos + 8)
            if fmt[0] == 0xFFFE and sz >= 40:
                sub = struct.unpack_from("<H", b, pos + 8 + 24)[0]
                fmt = (sub,) + fmt[1:]
        elif cid == b"data":
            raw = b[pos + 8:pos + 8 + sz]
            tag, ch, fs, _, _, bits = fmt
            if tag == 3 and bits == 32:
                a = array("f")
                a.frombytes(raw[: len(raw) // 4 * 4])
                vals = list(a)
            elif tag == 1 and bits == 24:
                vals = []
                for i in range(0, len(raw) - 2, 3):
                    v = raw[i] | (raw[i + 1] << 8) | (raw[i + 2] << 16)
                    if v & 0x800000:
                        v -= 1 << 24
                    vals.append(v / 8388608.0)
            elif tag == 1 and bits == 16:
                a = array("h")
                a.frombytes(raw[: len(raw) // 2 * 2])
                vals = [v / 32768.0 for v in a]
            else:
                raise ValueError(f"unsupported wav {fmt}")
            return vals[0::ch], vals[1::ch] if ch > 1 else vals[0::ch], fs
        pos += 8 + sz + (sz & 1)
    raise ValueError("no data")


def peak(x):
    return max(abs(v) for v in x)


def rms(x):
    return math.sqrt(sum(v * v for v in x) / len(x))


def dbv(x):
    return 20 * math.log10(max(x, 1e-12))


def tail(x, frac=0.5):
    return x[int(len(x) * frac):]


def goertzel(x, f):
    re = im = 0.0
    w = 2 * math.pi * f / FS
    c, s = math.cos(w), math.sin(w)
    # recurrence for speed
    cr, ci = 1.0, 0.0
    for v in x:
        re += v * cr
        im -= v * ci
        cr, ci = cr * c - ci * s, ci * c + cr * s
    return 2 * math.hypot(re, im) / len(x)


def best_lag(a, b, maxlag=300, n=20000, start=24000):
    """lag k such that b[i+k] ~ a[i]."""
    seg = a[start:start + n]
    best = None
    for k in range(-maxlag, maxlag + 1):
        s = 0.0
        bb = b[start + k:start + k + n]
        for i in range(0, n, 3):
            s += seg[i] * bb[i]
        if best is None or s > best[1]:
            best = (k, s)
    return best[0]


def maxdiff(a, b, lag=0):
    n = min(len(a), len(b)) - abs(lag) - 10
    m = 0.0
    for i in range(10, n):
        j = i + lag
        d = abs(a[i] - b[j])
        if d > m:
            m = d
    return m


# --- session snippets ---
def imp(stem):
    return f'file.import_audio {{"path":"{PCDIR}/{stem}.wav"}}'


def ins(stem, params, slot=0):
    return "mix.insert " + json.dumps({"track": stem, "slot": slot, "plugin": PLUGIN, "params": params})


def bounce(out):
    return "file.bounce_mix " + json.dumps({"path": f"{PCDIR}/{out}", "format": "wav", "bit_depth": "32f", "normalize": False, "dither": False})


NEUTRAL = dict(EQ=0, Glue=0, Tape=0, Mono_Bass=0, Limiter=1, Limiter_Threshold=1.0, Ceiling=1.0)

RESULTS = []


def check(name, ok, detail):
    RESULTS.append((name, ok, detail))
    print(("PASS " if ok else "FAIL ") + name + "  " + detail, flush=True)


def need(rc, out, what):
    if rc != 0 or "error" in out.lower().split("\n")[-1].lower():
        print("SCRIPT PROBLEM in", what, "rc", rc, out[-600:])
    return rc == 0


def ref_bounce(stem):
    out = f"ref_{stem}.wav"
    rc, o, t = run_script(f"ref_{stem}", [imp(stem), bounce(out)])
    assert rc == 0, o
    return fetch(out), t


def t_load():
    rc, out = ssh(f'{CLI} run --cmd engine.clap_plugins')
    check("scan: SoundCraft on the PC finds Grass Master", PLUGIN in out, "found" if PLUGIN in out else out[:200])


def t_transparent():
    """Everything off except the Era Console, which is always on and cannot be switched off: the chain must stay
    aligned with the dry signal and keep its level (the stage is clean at normal levels)."""
    (ra, rb, _), tref = ref_bounce("music")
    rc, o, t = run_script("t_transparent", [imp("music"), ins("music", P(**NEUTRAL)), bounce("t_transparent.wav")])
    need(rc, o, "transparent")
    a, b, fs = fetch("t_transparent.wav")
    lag = best_lag(ra, a)
    n = min(len(ra), len(a))
    idx = range(2000, n, 3)
    rel = dbv(math.sqrt(sum((a[i] - ra[i]) ** 2 for i in idx) / len(idx)) / rms(ra))
    lvl = dbv(rms(a)) - dbv(rms(ra))
    check("latency: aligned with the dry signal (SoundCraft compensates)", lag == 0, f"lag {lag} samples (plugin reports its own latency); lengths ref {len(ra)} out {len(a)}")
    # the 3 Hz coupling high pass shifts the phase of the bass a few degrees, so the sample difference is only about -23 dB;
    # the level is what must stay put
    check("era console only: level within 0.15 dB of the dry signal", abs(lvl) < 0.15, f"level {lvl:+.3f} dB, sample difference {rel:.1f} dB (phase of the bass)")
    return t, tref


def t_limiter():
    """Waves L2 style limiter. Threshold and ceiling are separate (0 to -30 dB); the gain pushed in is
    ceiling - threshold. SoundCraft against the offline Rust renderer on the music stem, ARC on and off.
    The release knob is skewed (nih-plug: normalized = ((v - min) / (max - min)) ^ 2^-2.5, range 0.01 to 1000 ms)."""
    sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "bench"))
    import gmbench
    src = gmbench.read_wav(os.path.join(SCR, "pctest", "music.wav"))
    rel_norm = 0.5
    rel_ms = 0.01 + 999.99 * rel_norm ** (1 / 2 ** -2.5)
    ref = None
    for arc in (1, 0):
        n = f"t_limiter_arc{arc}"
        p = P(**{**NEUTRAL, "Limiter_Threshold": lin(-13, -30, 0), "Ceiling": lin(-1, -30, 0), "Limiter_ARC": arc, "Limiter_Release": rel_norm})
        rc, o, t = run_script(n, [imp("music"), ins("music", p), bounce(n + ".wav")])
        need(rc, o, n)
        a, b, _ = fetch(n + ".wav")
        pk = max(peak(a), peak(b))
        check(f"limiter ARC {'on' if arc else 'off'}: +12 dB push never passes the -1 dB ceiling", pk <= 10 ** (-1 / 20) + 1e-6, f"peak {dbv(pk):.3f} dBFS (ceiling -1.000)")
        on = sum(1 for v in a if abs(abs(v) - 10 ** (-1 / 20)) < 1e-6)
        check(f"limiter ARC {'on' if arc else 'off'}: gain riding, not hard clipping", on < len(a) * 0.002, f"{on} samples on the ceiling ({100 * on / len(a):.3f} %)")
        y = gmbench.render(src, en_glue=0, en_tape=0, en_lim=1, ceil=-1, thrl=-13, arc=arc, limrel=rel_ms)[:, 0]
        la, lo = dbv(rms(a)), dbv(gmbench.rms(y))
        check(f"limiter ARC {'on' if arc else 'off'}: SoundCraft level agrees with the offline renderer", abs(la - lo) < 0.05, f"SoundCraft {la:.2f} dBFS rms, offline {lo:.2f} dBFS rms (release {rel_ms:.1f} ms)")


def t_glue():
    """SSL style glue. The same tone goes through SoundCraft (the installed .clap) and through the offline
    Rust renderer (tools/bench, same dsp crate); the two must agree. Switch knobs are integer params, which a CLAP host
    sets with the plain index (floats use 0..1): ratio 0 = 2:1, 1 = 4:1, 2 = 10:1; attack 0..5 = 0.1 .. 30 ms;
    release 0..3 = 0.1 .. 1.2 s. Threshold 0 dB = -18 dBFS."""
    sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "bench"))
    import gmbench
    x = gmbench.sine(1000.0, -12.0, 4.0)

    def off(**kw):
        y = gmbench.render(x, en_glue=1, **kw)[:, 0]
        n = int(0.6 * 48000)
        return 20 * math.log10(max(gmbench.rms(x[-n:]), 1e-12)) - 20 * math.log10(max(gmbench.rms(y[-n:]), 1e-12))

    base = {**NEUTRAL, "Glue": 1, "Glue_Threshold": 0.5, "Glue_Attack": 2, "Glue_Release": 1, "Ceiling": 1.0, "Limiter": 0}
    (ra, _, _), _ = ref_bounce("sine1k")
    ref = dbv(rms(tail(ra)))
    cases = [("4:1", dict(Glue_Ratio=1), dict(ratio=4)), ("10:1", dict(Glue_Ratio=2), dict(ratio=10)),
             ("2:1", dict(Glue_Ratio=0), dict(ratio=2))]
    for name, pk, ok in cases:
        n = "t_glue_" + name.replace(":", "_")
        rc, o, t = run_script(n, [imp("sine1k"), ins("sine1k", P(**{**base, **pk})), bounce(n + ".wav")])
        need(rc, o, n)
        a, _, _ = fetch(n + ".wav")
        gr = ref - dbv(rms(tail(a, 0.6)))
        want = off(thr=0, att=1, rel=300, **ok)
        check(f"glue {name}: SoundCraft agrees with the offline renderer on a -12 dBFS tone", abs(gr - want) < 0.3 and gr > 0.5, f"SoundCraft {gr:.2f} dB, offline {want:.2f} dB")
    n = "t_glue_mix"
    rc, o, t = run_script(n, [imp("sine1k"), ins("sine1k", P(**{**base, "Glue_Ratio": 1, "Glue_Mix": 0.5})), bounce(n + ".wav")])
    a2, _, _ = fetch(n + ".wav")
    r2 = dbv(rms(tail(a2, 0.6)))
    n = "t_glue_wet"
    rc, o, t = run_script(n, [imp("sine1k"), ins("sine1k", P(**{**base, "Glue_Ratio": 1})), bounce(n + ".wav")])
    aw, _, _ = fetch(n + ".wav")
    check("glue: 50 % parallel mix sits between dry and fully compressed", dbv(rms(tail(aw, 0.6))) < r2 < ref, f"dry {ref:.1f}, mix50 {r2:.1f}, wet {dbv(rms(tail(aw, 0.6))):.1f} dBFS")


def t_tape():
    """Ampex style tape. SoundCraft (the installed .clap) against the offline Rust renderer (same dsp crate).
    Speed is an integer param (plain index: 0 = 15 ips, 1 = 30 ips). 0 VU is -12 dBFS."""
    sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "bench"))
    import gmbench

    def pc(stem, speed, drive):
        n = f"t_tape_{stem}_{speed}_{int(drive)}"
        p = P(**{**NEUTRAL, "Tape": 1, "Tape_Speed": speed, "Tape_Drive": lin(drive, 0, 18)})
        rc, o, t = run_script(n, [imp(stem), ins(stem, p), bounce(n + ".wav")])
        need(rc, o, n)
        a, _, _ = fetch(n + ".wav")
        return tail(a)

    def off(f, lvl, speed, drive):
        y = gmbench.render(gmbench.sine(f, lvl, 4.0), en_glue=0, en_tape=1, ips=15 if speed == 0 else 30, drive=drive)[:, 0]
        return list(y[len(y) // 2:])

    # harmonic content at drive: +16 dB over 0 VU (a -8 dBFS tone and 12 dB of drive)
    for speed in (0, 1):
        a, b = pc("sine1k_8", speed, 12), off(1000.0, -8.0, speed, 12)
        h3a, h3b = dbv(goertzel(a, 3000) / goertzel(a, 1000)), dbv(goertzel(b, 3000) / goertzel(b, 1000))
        la, lb = dbv(rms(a)), dbv(rms(b))
        check(f"tape {15 if speed == 0 else 30} ips: SoundCraft agrees with the offline renderer (H3 and level, +16 dB over 0 VU)", abs(h3a - h3b) < 0.5 and abs(la - lb) < 0.1, f"H3 {h3a:.1f} / {h3b:.1f} dBc, level {la:.2f} / {lb:.2f} dBFS")
    # the machine response changes with the speed: 30 Hz is down more at 30 ips
    l15, l30 = dbv(rms(pc("sine30", 0, 0))), dbv(rms(pc("sine30", 1, 0)))
    o15, o30 = dbv(rms(off(30.0, -12.0, 0, 0))), dbv(rms(off(30.0, -12.0, 1, 0)))
    check("tape: the head bump and low end follow the speed (30 Hz tone, 15 vs 30 ips)", l15 - l30 > 0.8 and abs((l15 - l30) - (o15 - o30)) < 0.2, f"SoundCraft {l15 - l30:.2f} dB, offline {o15 - o30:.2f} dB")


def t_eq():
    """Neve 1084 style EQ. SoundCraft (the installed .clap) against the offline Rust renderer (same dsp crate).
    Switch positions are integer params (plain index): LF 0..3 = 35, 60, 110, 220 Hz; mid 0..5 = 0.36 .. 7.2 kHz;
    HF 0..2 = 10, 12, 16 kHz. Gains are normalized over their range (LF and HF +-16 dB, mid +-18 dB)."""
    sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "bench"))
    import gmbench

    def pc(stem, **kw):
        n = "t_eq_" + stem + "_" + "_".join(f"{k}{v}" for k, v in kw.items()).replace(".", "p")
        rc, o, t = run_script(n, [imp(stem), ins(stem, P(**{**NEUTRAL, "EQ": 1, "Limiter": 0, **kw})), bounce(n + ".wav")])
        need(rc, o, n)
        a, _, _ = fetch(n + ".wav")
        return dbv(rms(tail(a)))

    def off(f, lvl, **kw):
        y = gmbench.render(gmbench.sine(f, lvl, 4.0), en_glue=0, en_tape=0, **kw)[:, 0]
        return dbv(rms(list(y[len(y) // 2:])))

    ref30, ref1k = dbv(rms(tail(ref_bounce("sine30")[0][0]))), dbv(rms(tail(ref_bounce("sine1k")[0][0])))
    g = pc("sine30", LF_Gain=lin(12, -16, 16), LF_Freq=3) - ref30
    go = off(30.0, -12.0, lf=12, lfhz=220) - off(30.0, -12.0)
    check("eq: +12 dB low shelf at 220 Hz lifts 30 Hz, SoundCraft agrees with the offline renderer", g > 10 and abs(g - go) < 0.3, f"SoundCraft {g:.2f} dB, offline {go:.2f} dB")
    g = pc("sine1k", Mid_Gain=lin(12, -18, 18), Mid_Freq=2) - ref1k
    go = off(1000.0, -12.0, mid=12, midhz=1600) - off(1000.0, -12.0)
    check("eq: +12 dB mid peak at 1.6 kHz (1 kHz tone, 0.7 octave below), SoundCraft agrees with the offline renderer", g > 4 and abs(g - go) < 0.3, f"SoundCraft {g:.2f} dB, offline {go:.2f} dB")
    g = pc("sine30", EQ_High_Pass=3) - ref30
    go = off(30.0, -12.0, eqhpf=160) - off(30.0, -12.0)
    check("eq: 160 Hz high pass (18 dB/oct) takes 30 Hz down, SoundCraft agrees with the offline renderer", g < -30 and abs(g - go) < 0.5, f"SoundCraft {g:.2f} dB, offline {go:.2f} dB")


def t_monobass():
    def level(on):
        p = P(**{**NEUTRAL, "Mono_Bass": on})
        n = f"t_mb_{on}"
        rc, o, t = run_script(n, [imp("side50"), ins("side50", p), bounce(n + ".wav")])
        need(rc, o, n)
        a, _, _ = fetch(n + ".wav")
        return dbv(rms(tail(a)))
    off, on = level(0), level(1)
    check("stereo: mono bass removes out of phase 50 Hz", on < off - 25, f"off {off:.1f} dBFS, on {on:.1f} dBFS")


def t_state():
    p = P(**{**NEUTRAL, "Input_Trim": lin(-3, -12, 12), "Glue": 1, "Glue_Threshold": lin(0, -20, 20), "Tape": 1,
             "Tape_Drive": lin(6, 0, 18), "EQ": 1, "HF_Gain": lin(3, -16, 16), "Limiter_Threshold": lin(-2, -30, 0), "Ceiling": lin(-2, -30, 0)})
    rc, o, _ = run_script("t_state_a", [imp("music"), ins("music", p), bounce("t_state_a.wav")])
    need(rc, o, "state a")
    a, _, _ = fetch("t_state_a.wav")
    rc, o, _ = run_script("t_state_save", [imp("music"), ins("music", p)], extra=f'--save "{PCDIR_W}\\gm_state.scraft"')
    need(rc, o, "save")
    rc, o, _ = run_script("t_state_load", [bounce("t_state_b.wav")], extra=f'--in "{PCDIR_W}\\gm_state.scraft"')
    need(rc, o, "load")
    b, _, _ = fetch("t_state_b.wav")
    d = maxdiff(a, b)
    check("state: a saved and reopened session sounds identical", d < 1e-6 and abs(len(a) - len(b)) < 2, f"max diff {d:.2e}, lengths {len(a)}/{len(b)}")
    pk = peak(a)
    check("state: custom ceiling (-2 dB) respected after the whole chain", pk <= 10 ** (-2 / 20) + 1e-6, f"peak {dbv(pk):.3f} dBFS")


def t_bypass():
    (ra, _, _), _ = ref_bounce("music")
    p = P(**{**NEUTRAL, "Limiter_Threshold": lin(-18, -30, 0), "Ceiling": lin(-6, -30, 0), "Limiter": 1})
    rc, o, _ = run_script("t_bypass", [imp("music"), ins("music", p), "mix.insert_bypass " + json.dumps({"track": "music", "slot": 0, "bypass": True}), bounce("t_bypass.wav")])
    need(rc, o, "bypass")
    a, _, _ = fetch("t_bypass.wav")
    lag = best_lag(ra, a)
    d = maxdiff(ra, a, lag)
    check("bypass: a bypassed insert leaves the audio untouched", d < 2e-5, f"max diff {d:.2e}, lag {lag}")


def t_era():
    """Era Console (always on). SoundCraft against the offline Rust renderer on tones pushed with the input trim.
    Trim +12 dB (normalized 1.0). A -8 dBFS tone is +10 dBu, +22 dBu after the trim (the clip point is +26 dBu)."""
    sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "bench"))
    import gmbench

    def pc(stem):
        n = "t_era_" + stem
        rc, o, t = run_script(n, [imp(stem), ins(stem, P(**{**NEUTRAL, "Limiter": 0, "Input_Trim": 1.0})), bounce(n + ".wav")])
        need(rc, o, n)
        a, _, _ = fetch(n + ".wav")
        return tail(a)

    def off(f, lvl):
        y = gmbench.render(gmbench.sine(f, lvl, 4.0), en_glue=0, en_tape=0, trim=12)[:, 0]
        return list(y[len(y) // 2:])

    for stem, f, lvl in (("sine1k_8", 1000.0, -8.0), ("sine30", 30.0, -12.0)):
        a, b = pc(stem), off(f, lvl)
        h2a, h2b = dbv(goertzel(a, 2 * f) / goertzel(a, f)), dbv(goertzel(b, 2 * f) / goertzel(b, f))
        h3a, h3b = dbv(goertzel(a, 3 * f) / goertzel(a, f)), dbv(goertzel(b, 3 * f) / goertzel(b, f))
        check(f"era console, {int(f)} Hz pushed +12 dB: SoundCraft agrees with the offline renderer", abs(h2a - h2b) < 0.7 and abs(h3a - h3b) < 0.7, f"H2 {h2a:.1f} / {h2b:.1f} dBc, H3 {h3a:.1f} / {h3b:.1f} dBc")
    a = pc("sine1k_8")
    thd = math.sqrt(sum(goertzel(a, 1000 * k) ** 2 for k in range(2, 8))) / goertzel(a, 1000) * 100
    check("era console: harmonic content is present but small at +22 dBu (1 kHz)", 0.01 < thd < 0.5, f"THD {thd:.3f} %")


def t_perf():
    (ra, _, _), tref = ref_bounce("music")
    p = P(**{**NEUTRAL, "EQ": 1, "Glue": 1, "Tape": 1, "Mono_Bass": 1, "Limiter": 1, "LF_Gain": 0.6, "Tape_Drive": 0.3})
    rc, o, t = run_script("t_perf", [imp("music"), ins("music", p), bounce("t_perf.wav")])
    need(rc, o, "perf")
    check("speed: bouncing 20 s with the full chain is quick", t < 30, f"{t:.1f} s wall (incl. ssh, copy and startup), dry reference {tref:.1f} s")


TESTS = dict(load=t_load, transparent=t_transparent, limiter=t_limiter, glue=t_glue, tape=t_tape, eq=t_eq,
             monobass=t_monobass, state=t_state, bypass=t_bypass, era=t_era, perf=t_perf)

if __name__ == "__main__":
    names = sys.argv[1:] or list(TESTS)
    for n in names:
        try:
            TESTS[n]()
        except Exception as e:
            check(n + " (harness)", False, repr(e)[:300])
    ok = sum(1 for r in RESULTS if r[1])
    print(f"\n{ok}/{len(RESULTS)} checks passed")
    json.dump(RESULTS, open(os.path.join(SCR, "pc_results.json"), "w"))
    sys.exit(0 if ok == len(RESULTS) else 1)
