"""Glue (SSL G model) measurement suite. Writes results/glue_ssl_<tag>.json. usage: glue_suite.py <tag>
Run with a python that has numpy, from a folder without a stray enum.py (for example /tmp)."""
import os, sys
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import gmbench as b

tag = sys.argv[1] if len(sys.argv) > 1 else "after"
R = {"tag": tag}
for ratio in (2, 4, 10):
    R[f"static_ratio{ratio}_thr0"] = b.static_curve(levels=range(-40, 1, 3), thr=0, ratio=ratio, en_glue=1, att=0.3, rel=300)
    R[f"static_ratio{ratio}_thr+20"] = b.static_curve(levels=(-40, -30, -20, -10, 0), thr=20, ratio=ratio, en_glue=1, att=10, rel=300)
g = dict(en_glue=1, thr=0, ratio=4)
R["attack"] = {str(a): b.step_response(lo_db=-30, hi_db=-10, att=a, rel=300, **g) for a in (0.1, 0.3, 1, 3, 10, 30)}
R["release"] = {str(r): b.step_response(lo_db=-30, hi_db=-10, att=1, rel=r, **g) for r in (100, 300, 600, 1200)}


def rel90(burst, **kw):
    x = np.concatenate([b.sine(1000, -30, 0.5), b.sine(1000, -10, burst), b.sine(1000, -30, 10.0)])
    y = b.render(x, en_glue=1, thr=0, ratio=4, att=1, **kw)[:, 0]
    gg = b.envelope_db(y, 1.0) - b.envelope_db(x, 1.0)
    t0 = int((0.5 + burst) * 1000)
    base = np.median(gg[:400]); held = base - np.median(gg[t0 - 50:t0])
    for i, v in enumerate(gg[t0:] - base):
        if v > -0.1 * held:
            return {"gr_db": round(float(held), 2), "release90_ms": i}


R["auto_release_by_burst_s"] = {str(s): rel90(s, auto=1, rel=300) for s in (0.15, 1.5, 12)}
R["thd"] = {f"{lv}dBFS": b.thd(1000, lv, en_glue=1, thr=20, ratio=4, att=10, rel=300) for lv in (-30, -18, -6)}
print(b.save(f"glue_ssl_{tag}", R))
