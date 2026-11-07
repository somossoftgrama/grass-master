"""Limiter (Waves L2 style) measurements. usage: limiter_suite.py <tag>. Writes results/limiter_<tag>.json."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import numpy as np
import gmbench as b

tag = sys.argv[1] if len(sys.argv) > 1 else "after"
R = {"tag": tag}
off = dict(en_glue=0, en_tape=0, en_lim=1)
# 1. static transfer: constant gain ceiling - threshold below the threshold, ceiling above
for thr, ceil in ((-12, 0), (-6, -6), (-20, -2)):
    row = {}
    for lv in (-50, -30, -24, -20, -10, -2):
        x = b.sine(1000.0, lv, 3.0)
        y = b.render(x, thrl=thr, ceil=ceil, arc=0, limrel=100, **off)[:, 0]
        row[str(lv)] = round(float(20 * np.log10(np.max(np.abs(y[len(y) // 2:])))) - lv, 2)
    R[f"gain_by_input_level_thr{thr}_ceil{ceil}"] = row
# 2. true peak: 11.025 kHz at 45 degrees (samples peak at 0.707 of the real peak)
fs = b.FS
n = np.arange(int(3 * fs))
x = np.sin(2 * np.pi * 12000 * n / fs + np.pi / 4) * 10 ** (-0.0 / 20)
y = b.render(x, thrl=0, ceil=-1, arc=1, **off)[:, 0]
R["true_peak_ceiling_-1_12kHz_sample_peak_dbfs_(true_peak_is_3.1_dB_above_the_sample_peak)"] = round(float(20 * np.log10(np.max(np.abs(y[len(y) // 2:])))), 3)
R["arc_note"] = "release behaviour of ARC and of the manual range is measured by dsp/tests/limiter_l2.rs (burst of 15 ms vs 1.5 s)"
print(b.save(f"limiter_{tag}", R))
