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


NEUTRAL = dict(EQ=0, Glue=0, Tape=0, Mono_Bass=0, Limiter=1, Limiter_Push=0, Ceiling=1.0)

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
    (ra, rb, _), tref = ref_bounce("music")
    rc, o, t = run_script("t_transparent", [imp("music"), ins("music", P(**NEUTRAL)), bounce("t_transparent.wav")])
    need(rc, o, "transparent")
    a, b, fs = fetch("t_transparent.wav")
    lag = best_lag(ra, a)
    d = maxdiff(ra, a, lag)
    check("latency: aligned with the dry signal (SoundCraft compensates)", lag == 0, f"lag {lag} samples (plugin reports its own latency); lengths ref {len(ra)} out {len(a)}")
    check("neutral settings are transparent", d < 2e-5, f"max diff {d:.2e} ({dbv(d):.1f} dBFS)")
    return t, tref


def t_limiter():
    p = P(**{**NEUTRAL, "Limiter_Push": lin(12, 0, 18), "Ceiling": lin(-1, -12, 0)})
    rc, o, t = run_script("t_limiter", [imp("music"), ins("music", p), bounce("t_limiter.wav")])
    need(rc, o, "limiter")
    a, b, _ = fetch("t_limiter.wav")
    pk = max(peak(a), peak(b))
    check("limiter: +12 dB push never passes the -1 dB ceiling", pk <= 10 ** (-1 / 20) + 1e-6, f"peak {dbv(pk):.3f} dBFS (ceiling -1.000)")
    rr = rms(a)
    (ra, _, _), _ = ref_bounce("music")
    check("limiter: material is louder than the dry one", rr > rms(ra) * 1.5, f"rms {dbv(rr):.1f} dBFS vs dry {dbv(rms(ra)):.1f}")
    # sanity: not just a hard clip. Count how many samples sit exactly on the ceiling.
    on = sum(1 for v in a if abs(abs(v) - 10 ** (-1 / 20)) < 1e-6)
    check("limiter: gain riding, not hard clipping", on < len(a) * 0.002, f"{on} samples on the ceiling ({100 * on / len(a):.3f} %)")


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
    p = P(**{**NEUTRAL, "EQ": 1, "LF_Gain": 1.0})
    rc, o, t = run_script("t_eq", [imp("sine30"), ins("sine30", p), bounce("t_eq.wav")])
    need(rc, o, "eq")
    a, _, _ = fetch("t_eq.wav")
    (ra, _, _), _ = ref_bounce("sine30")
    g = dbv(rms(tail(a))) - dbv(rms(tail(ra)))
    check("eq: +12 dB low shelf lifts 30 Hz by ~11 dB", 9.0 <= g <= 12.5, f"{g:.2f} dB")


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
             "Tape_Drive": lin(6, 0, 18), "EQ": 1, "HF_Gain": lin(3, -12, 12), "Ceiling": lin(-2, -12, 0)})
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
    p = P(**{**NEUTRAL, "Limiter_Push": lin(12, 0, 18), "Ceiling": lin(-6, -12, 0), "Limiter": 1})
    rc, o, _ = run_script("t_bypass", [imp("music"), ins("music", p), "mix.insert_bypass " + json.dumps({"track": "music", "slot": 0, "bypass": True}), bounce("t_bypass.wav")])
    need(rc, o, "bypass")
    a, _, _ = fetch("t_bypass.wav")
    lag = best_lag(ra, a)
    d = maxdiff(ra, a, lag)
    check("bypass: a bypassed insert leaves the audio untouched", d < 2e-5, f"max diff {d:.2e}, lag {lag}")


def t_vintage():
    """The vintage stage: three voicings, measured on bounced audio. Mode is a plain index (0 console, 1 tube, 2 tape)."""
    def run(stem, mode, drive, tag):
        p = P(**{**NEUTRAL, "Vintage": 1, "Vintage_Mode": mode, "Vintage_Drive": lin(drive, 0, 18), "Vintage_Mix": 1.0})
        n = f"t_v_{tag}"
        rc, o, _ = run_script(n, [imp(stem), ins(stem, p), bounce(n + ".wav")])
        need(rc, o, n)
        a, _, _ = fetch(n + ".wav")
        return tail(a)

    def thd(y, f):
        return dbv(math.sqrt(sum(goertzel(y, f * k) ** 2 for k in range(2, 7))) / goertzel(y, f))

    tl = thd(run("sine60", 0, 12, "c60"), 60)
    th = thd(run("sine2k", 0, 12, "c2k"), 2000)
    check("vintage console: lows saturate far more than highs", tl > th + 10, f"60 Hz THD {tl:.1f} dB, 2 kHz THD {th:.1f} dB (-12 dBFS, 12 dB drive)")

    y = run("sine1k_8", 1, 6, "tube")
    h2, h3 = dbv(goertzel(y, 2000)), dbv(goertzel(y, 3000))
    check("vintage tube: second harmonic beats the third", h2 > h3 + 6, f"H2 {h2:.1f} dBFS, H3 {h3:.1f} dBFS (-8 dBFS tone, 6 dB drive)")
    dc = sum(y) / len(y)
    check("vintage tube: no DC leak", abs(dc) < 1e-3, f"DC {dc:.1e}")

    g1 = dbv(goertzel(run("sine1k_8", 2, 14, "t1k"), 1000)) - (-8.0)
    g9 = dbv(goertzel(run("sine9k_8", 2, 14, "t9k"), 9000)) - (-8.0)
    check("vintage tape: loud highs are compressed more than mids", g9 < g1 - 1.0, f"gain at 9 kHz {g9:+.2f} dB, at 1 kHz {g1:+.2f} dB (-8 dBFS, 14 dB drive)")

    worst = 0.0
    for mode, name in ((0, "console"), (1, "tube"), (2, "tape")):
        a1 = dbv(goertzel(run("small1k", mode, 12, f"s1_{name}"), 1000))
        a10 = dbv(goertzel(run("small10k", mode, 12, f"s10_{name}"), 10000))
        worst = max(worst, abs(a10 - a1))
    check("vintage: small signals stay flat in every voicing (no treble loss)", worst < 0.15, f"10 kHz vs 1 kHz at -50 dBFS, worst {worst:.3f} dB over 3 voicings")

    # latency, measured where the stage cannot distort: mix 0 (only the oversampler is in the path) and
    # a quiet signal (the curves are linear). Cross correlation on loud, saturated music is biased by the
    # distortion itself, so it is not a valid latency test.
    (ra, rb, _), tref = ref_bounce("music")
    p = P(**{**NEUTRAL, "Vintage": 1, "Vintage_Mode": 0, "Vintage_Drive": lin(12, 0, 18), "Vintage_Mix": 0.0})
    rc, o, _ = run_script("t_v_lat0", [imp("music"), ins("music", p), bounce("t_v_lat0.wav")])
    need(rc, o, "vintage latency mix 0")
    a, _, _ = fetch("t_v_lat0.wav")
    lag = best_lag(ra, a)
    n = min(len(ra), len(a))
    # skip the first 2000 samples: the synthetic music starts with a step (0.14 at sample 0) and the half band
    # filter rings on it (up to 0.08 for about 2000 samples). In steady state the error is the filter ripple.
    idx = range(2000, n, 3)
    rel = dbv(math.sqrt(sum((a[i] - ra[i]) ** 2 for i in idx) / len(idx)) / rms(ra))
    check("vintage on, mix 0: aligned with the dry signal and passes it unchanged", lag == 0 and rel < -55, f"lag {lag} samples, steady state difference {rel:.0f} dB relative to the signal (filter ripple)")

    quiet = {**NEUTRAL, "Input_Trim": 0.0}   # -12 dB trim (the minimum), then the stage at a hair over its threshold
    rc, o, _ = run_script("t_v_q_ref", [imp("music"), ins("music", P(**quiet)), bounce("t_v_q_ref.wav")])
    need(rc, o, "quiet reference")
    qa, _, _ = fetch("t_v_q_ref.wav")
    rc, o, _ = run_script("t_v_q", [imp("music"), ins("music", P(**{**quiet, "Vintage": 1, "Vintage_Mode": 1, "Vintage_Drive": lin(0.1, 0, 18)})), bounce("t_v_q.wav")])
    need(rc, o, "quiet vintage")
    qb, _, _ = fetch("t_v_q.wav")
    # first difference: look above the bass, where the 2 Hz DC blocker has no phase to speak of
    da = [qa[i] - qa[i - 1] for i in range(1, len(qa))]
    db_ = [qb[i] - qb[i - 1] for i in range(1, len(qb))]
    lag = best_lag(da, db_)
    check("vintage on, quiet music: still aligned with the dry signal (above the bass)", lag == 0, f"lag {lag} samples")


def t_perf():
    (ra, _, _), tref = ref_bounce("music")
    p = P(**{**NEUTRAL, "EQ": 1, "Glue": 1, "Tape": 1, "Mono_Bass": 1, "Limiter": 1, "LF_Gain": 0.6, "Tape_Drive": 0.3})
    rc, o, t = run_script("t_perf", [imp("music"), ins("music", p), bounce("t_perf.wav")])
    need(rc, o, "perf")
    check("speed: bouncing 20 s with the full chain is quick", t < 30, f"{t:.1f} s wall (incl. ssh, copy and startup), dry reference {tref:.1f} s")


TESTS = dict(load=t_load, transparent=t_transparent, limiter=t_limiter, glue=t_glue, tape=t_tape, eq=t_eq,
             monobass=t_monobass, state=t_state, bypass=t_bypass, vintage=t_vintage, perf=t_perf)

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
