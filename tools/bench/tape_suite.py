"""Tape (Ampex ATR-102 model) measurement suite. usage: tape_suite.py <tag>. Writes results/tape_ampex_<tag>.json.
Run with a python that has numpy, from a folder without a stray enum.py (for example /tmp)."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import gmbench as b

tag = sys.argv[1] if len(sys.argv) > 1 else "after"
base = dict(en_glue=0, en_tape=1)
R = {"tag": tag}
freqs = [20, 25, 30, 40, 60, 80, 100, 170, 300, 1000, 4000, 10000, 16000, 20000]
for ips in (30, 15):
    r = b.freq_response(freqs, level_db=-40, ips=ips, **base)
    r1k = dict(r)[1000]
    R[f"response_{ips}ips_rel_1k"] = [(f, round(g - r1k, 2)) for f, g in r]
R["h3_percent_30ips_1k_by_db_over_0VU"] = {}
for over in (0, 6, 10, 12, 18, 24):
    t = b.thd(1000, -12 + over, ips=30, **base)
    R["h3_percent_30ips_1k_by_db_over_0VU"][str(over)] = round(100 * 10 ** (t["h"][1] / 20), 3)
def comp_level(f):
    small = dict(b.freq_response([f], level_db=-42, ips=30, **base))[f]
    lvl = -12.0
    while lvl < 30:
        if dict(b.freq_response([f], level_db=lvl, ips=30, **base))[f] < small - 1.0:
            return round(lvl + 12, 2)
        lvl += 0.25
R["db_over_0VU_at_1dB_compression_30ips"] = {str(f): comp_level(f) for f in (1000, 10000, 16000)}
print(b.save(f"tape_ampex_{tag}", R))
