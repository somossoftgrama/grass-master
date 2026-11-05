"""Generate test audio for Grass Master (32-bit float stereo WAV, 48 kHz). Pure stdlib."""
import math, os, random, struct, sys
from array import array

FS = 48000
OUT = os.path.join(os.path.expanduser(os.environ.get("GM_WORK", "~/gm-work")), "pctest")
os.makedirs(OUT, exist_ok=True)


def write_wav(path, left, right):
    n = len(left)
    data = array("f")
    for i in range(n):
        data.append(left[i])
        data.append(right[i])
    raw = data.tobytes()
    with open(path, "wb") as f:
        f.write(b"RIFF" + struct.pack("<I", 36 + len(raw)) + b"WAVE")
        f.write(b"fmt " + struct.pack("<IHHIIHH", 16, 3, 2, FS, FS * 8, 8, 32))
        f.write(b"data" + struct.pack("<I", len(raw)) + raw)


def db(x):
    return 10 ** (x / 20.0)


def sine(f, amp, secs, phase=0.0):
    return [amp * math.sin(2 * math.pi * f * i / FS + phase) for i in range(int(FS * secs))]


def music(secs=20.0, peak_db=-0.5, seed=7):
    """Kick + bass + chords + hats with a hot, dynamic envelope. Deterministic."""
    rnd = random.Random(seed)
    n = int(FS * secs)
    L = [0.0] * n
    R = [0.0] * n
    bpm = 110.0
    beat = 60.0 / bpm
    chords = [(110.0, 138.6, 164.8), (98.0, 123.5, 146.8), (87.3, 110.0, 130.8), (98.0, 123.5, 146.8)]
    hat_state = 0.0
    for i in range(n):
        t = i / FS
        b = t / beat
        bar = int(b // 4)
        ch = chords[bar % 4]
        # kick on every beat
        kt = (b % 1.0) * beat
        kick = math.sin(2 * math.pi * (50 + 90 * math.exp(-kt * 40)) * kt) * math.exp(-kt * 9) * 0.9
        # bass follows chord root an octave down, eighth notes
        bt = ((b * 2) % 1.0) * beat / 2
        bass = math.sin(2 * math.pi * ch[0] / 2 * t) * math.exp(-bt * 5) * 0.5
        # chords: sum of three saw-ish voices, slow swell
        sw = 0.5 + 0.5 * math.sin(2 * math.pi * t / 8.0)
        pad = 0.0
        for k, fr in enumerate(ch):
            for h in (1, 2, 3, 4):
                pad += math.sin(2 * math.pi * fr * h * t + k) / h
        pad *= 0.10 * (0.35 + 0.65 * sw)
        # hats on off-beats
        ht = ((b + 0.5) % 1.0) * beat
        hat_state = 0.6 * hat_state + (rnd.random() - 0.5)
        hat = hat_state * math.exp(-ht * 60) * 0.18
        m = kick + bass
        L[i] = m + pad * 1.0 + hat * 0.8
        R[i] = m + pad * 0.8 + hat * 1.0
    pk = max(max(abs(x) for x in L), max(abs(x) for x in R))
    g = db(peak_db) / pk
    return [x * g for x in L], [x * g for x in R]


if __name__ == "__main__":
    L, R = music()
    write_wav(os.path.join(OUT, "music.wav"), L, R)
    s = sine(1000.0, db(-12), 4.0)
    write_wav(os.path.join(OUT, "sine1k.wav"), s, s)
    s = sine(30.0, db(-12), 4.0)
    write_wav(os.path.join(OUT, "sine30.wav"), s, s)
    s = sine(50.0, db(-12), 4.0)
    write_wav(os.path.join(OUT, "side50.wav"), s, [-x for x in s])
    # vintage stage tests
    for name, fr, lvl in (("sine60", 60.0, -12), ("sine2k", 2000.0, -12), ("sine1k_8", 1000.0, -8), ("sine9k_8", 9000.0, -8),
                          ("small1k", 1000.0, -50), ("small10k", 10000.0, -50)):
        s = sine(fr, db(lvl), 4.0)
        write_wav(os.path.join(OUT, name + ".wav"), s, s)
    for f in sorted(os.listdir(OUT)):
        print(f, os.path.getsize(os.path.join(OUT, f)))
