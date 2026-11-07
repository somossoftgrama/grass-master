"""EQ (Neve 1084 model) and Era Console measurement suite. usage: eqera_suite.py <tag>.
Writes results/eq_era_<tag>.json. Run with a python that has numpy, from a folder without a stray enum.py."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import gmbench as b

tag = sys.argv[1] if len(sys.argv) > 1 else "after"
base = dict(en_glue=0, en_tape=0)
R = {"tag": tag}
LF, MID, HF = [35, 60, 110, 220], [360, 700, 1600, 3200, 4800, 7200], [10000, 12000, 16000]
ref = lambda f: dict(b.freq_response([f], level_db=-30, **base))[f]
R["mid_gain_at_centre_+18"] = {str(f): round(dict(b.freq_response([f], level_db=-30, mid=18, midhz=f, **base))[f] - ref(f), 2) for f in MID}
def bw(f, hiq):
    """-3 dB (relative to the peak) bandwidth of a +12 dB bell, in octaves, and the resulting Q."""
    import numpy as np
    fr = [f * 2 ** (x / 12) for x in range(-24, 25)]
    g = [c for _, c in b.freq_response(fr, level_db=-30, mid=12, midhz=f, hiq=hiq, **base)]
    pk = max(g); half = pk - 3.0
    lo = next(fr[i] for i in range(len(fr)) if g[i] >= half)
    hi = next(fr[i] for i in reversed(range(len(fr))) if g[i] >= half)
    return round(float(np.log2(hi / lo)), 2), round(f / (hi - lo), 2)
R["mid_bandwidth_octaves_and_Q_at_+12"] = {str(f): bw(f, 0) for f in MID}
R["mid_bandwidth_hiQ"] = {str(f): bw(f, 1) for f in (1600, 7200)}
R["lf_shelf_+16_gain_at_corner_and_far"] = {str(f): (round(dict(b.freq_response([f], level_db=-30, lf=16, lfhz=f, **base))[f], 2), round(dict(b.freq_response([f / 8], level_db=-30, lf=16, lfhz=f, **base))[f / 8], 2)) for f in LF}
R["hf_shelf_-16_gain_at_corner_and_1.9x"] = {str(f): (round(dict(b.freq_response([f], level_db=-30, hf=-16, hfhz=f, **base))[f], 2), round(dict(b.freq_response([min(f * 1.9, 21000)], level_db=-30, hf=-16, hfhz=f, **base))[min(f * 1.9, 21000)], 2)) for f in HF}
R["hpf_gain_at_corner_and_octave_below"] = {str(f): (round(dict(b.freq_response([f], level_db=-30, eqhpf=f, **base))[f], 2), round(dict(b.freq_response([f / 2], level_db=-30, eqhpf=f, **base))[f / 2], 2)) for f in (45, 70, 160, 360)}
R["lpf_gain_at_corner"] = {str(f): round(dict(b.freq_response([f], level_db=-30, eqlpf=f, **base))[f], 2) for f in (6000, 8000, 10000, 14000, 18000)}
# Era console: distortion, dBu = dBFS + 18
def thd_pct(f, dbu):
    t = b.thd(f, dbu - 18, **base)
    h = [10 ** (x / 20) * 100 for x in t["h"]]
    return {"thd_pct": round(10 ** (t["thd_db"] / 20) * 100, 4), "h2_pct": round(h[0], 4), "h3_pct": round(h[1], 4) if len(h) > 1 else None}
R["era_thd_by_dbu"] = {f"{f}Hz_{lv}dBu": thd_pct(f, lv) for f in (30, 50, 1000, 10000) for lv in (4, 20)}
R["era_20Hz_+26dBu"] = thd_pct(20, 26)
R["era_gain_db_at_+4dBu"] = {str(f): round(dict(b.freq_response([f], level_db=4 - 18, **base))[f] - (4 - 18) + (4 - 18), 3) for f in (20, 50, 1000, 10000, 20000)}
R["era_gain_db_1kHz_by_dbu"] = {str(lv): round(dict(b.freq_response([1000], level_db=lv - 18, **base))[1000], 2) for lv in (4, 20, 26, 32)}
print(b.save(f"eq_era_{tag}", R))
