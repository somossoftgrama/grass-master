"""Solves the control gain K (dB of gain reduction per unit of detector voltage over the onset) of
the SSL style glue (dsp/src/glue.rs) for each ratio, so the local slope of the static curve equals
the nominal ratio at G0 dB of gain reduction. Pure numpy. Prints the CTRL_K array.
Model: feedback compressor, gain reduction g = K * softknee(u), u = detector voltage / onset,
softknee(u) = w ln(1 + exp((u-1)/w)). The slope of out vs in (dB) at the operating point is
1 + (ln10/20) K u softknee'(u)."""
import numpy as np

KNEE_W = {2: 0.5, 4: 0.1, 10: 0.04}
G0 = 6.0


def r(u, w):
    return w * np.log1p(np.exp((u - 1) / w))


def rp(u, w):
    return 1 / (1 + np.exp(-(u - 1) / w))


def slope_at(K, w, g0):
    lo, hi = 1e-9, 50
    for _ in range(200):
        m = (lo + hi) / 2
        lo, hi = (m, hi) if K * r(m, w) < g0 else (lo, m)
    return 1 + 0.11513 * K * lo * rp(lo, w)


if __name__ == "__main__":
    out = []
    for ratio, w in KNEE_W.items():
        lo, hi = 0.2, 500
        for _ in range(200):
            m = (lo * hi) ** 0.5
            lo, hi = (m, hi) if slope_at(m, w, G0) < ratio else (lo, m)
        out.append(round(lo, 3))
        print(ratio, "w", w, "K", round(lo, 3), "slopes at 1/3/6/10/15 dB GR:", [round(slope_at(lo, w, g), 2) for g in (1, 3, 6, 10, 15)])
    print("CTRL_K =", out)
