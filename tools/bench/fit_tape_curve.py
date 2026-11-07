"""Fits the memoryless tape curve of dsp/src/tape.rs, f(x) = x / (1 + |x|^p)^(q/p), to the ATR master
tape data sheet (reference/ampex_atr102.json): third harmonic of a 1 kHz tone at 0, 6, 10, 12 and
18 dB over operating level, plus a soft target of 1 dB compression at 23.5 dB. The compression target
has a wide tolerance because a static curve cannot give 3 % third harmonic at +18 dB and only 1 dB of
compression at +23.5 dB (the real tape has hysteresis). Pure numpy, random search. Prints p, q and the
level of 0 VU on the curve input (dB), which are the constants P, Q and X0_DB in tape.rs."""
import random
import numpy as np

N = 2048
TH = np.arange(N) * 2 * np.pi / N
SN = np.sin(TH)
TARGETS = [(0, 0.032), (6, 0.096), (10, 0.28), (12, 0.49), (18, 3.0)]
COMP_SIGMA_DB = 4.0


def meas(f, a):
    y = f(a * SN)
    F = np.fft.rfft(y) / (N / 2)
    h1 = abs(F[1])
    return abs(F[3]) / h1 * 100, 20 * np.log10(h1 / a)


def curve(p, q):
    return lambda x: x / (1 + np.abs(x) ** p) ** (q / p)


def cost(p, q, x0db):
    x0 = 10 ** (x0db / 20)
    e = 0.0
    for lvl, pct in TARGETS:
        h3, _ = meas(curve(p, q), x0 * 10 ** (lvl / 20))
        e += np.log(max(h3, 1e-6) / pct) ** 2
    _, c = meas(curve(p, q), x0 * 10 ** (23.5 / 20))
    return e + ((c + 1.0) / COMP_SIGMA_DB) ** 2


if __name__ == "__main__":
    random.seed(2)
    best = (1e9,)
    for _ in range(3000):
        p, q, x = random.uniform(1.2, 12), random.uniform(0.2, 3.0), random.uniform(-45, -5)
        c = cost(p, q, x)
        if c < best[0]:
            best = (c, p, q, x)
    c, p, q, x = best
    for _ in range(3000):
        cand = (p + random.gauss(0, 0.2), q + random.gauss(0, 0.05), x + random.gauss(0, 0.4))
        if cand[0] < 1.1 or cand[1] < 0.1:
            continue
        cc = cost(*cand)
        if cc < c:
            c, p, q, x = cc, *cand
    print(f"cost {c:.3f}  P = {p:.2f}  Q = {q:.2f}  X0_DB = {x:.2f}")
    x0 = 10 ** (x / 20)
    for lvl, pct in TARGETS + [(23.5, None), (30, None)]:
        h3, comp = meas(curve(p, q), x0 * 10 ** (lvl / 20))
        print(f"  +{lvl} dB: H3 {h3:.4f} % (data sheet {pct}), compression {comp:.2f} dB")
