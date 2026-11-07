# Hardware references

Grass Master is being adapted module by module to classic hardware. Each section lists what the
module copies, the source of every number, what is assumed because no measurement is published, and
how it is tested. "Similar" here means: it matches published specifications and documented
behaviour, checked on rendered audio. It has not been compared with a physical unit.

## Glue: SSL 4000 G bus compressor (`dsp/src/glue.rs`)

Sources
- UAD SSL 4000 G Bus Compressor manual (help.uaudio.com, article 30847649785748): ratio 2, 4, 10;
  attack 0.1, 0.3, 1, 3, 10, 30 ms; release 100 ms, 300 ms, 600 ms, 1.2 s and Auto; threshold +-15 dB;
  make up 0 to 15 dB; dominant sidechain; the knee moves with the ratio.
- Gyraf, "The SSL Mixbus Compressor Clone" (gyraf.dk), built from SSL cards 82E26 and 82E27:
  mostly feedback compressor, sidechain after the gain element, full wave rectifier with offset,
  ratio switch changes sidechain gain and offset, 0.6 V diode before the attack and release network,
  VCA distortion about -75 dB and almost all second harmonic, threshold -20 to +20 dBm,
  make up 0 to 20 dB, release list 0.1, 0.3, 0.6, 1.2 and 2.4 (Auto).
- GroupDIY thread "(G)SSL - learning about Release variations": release time constants
  84, 127, 263 and 564 ms (so the nominal 0.3, 0.6, 1.2 s are the time to reach about 90 %), and two
  published Auto constant sets: 0.352 and 0.618 s (clone values), 42 ms and 5.1 s (SSL card values).
- SSL support, "Why does the Bus Compressor reduce gain when the threshold is fully up?": at 2:1 the
  knee is extremely soft, so there is reduction even with a -20 dB peak and the threshold at +20;
  4:1 and the top ratio give no reduction there.

Modelled
- Switch positions (values from the host are snapped to the nearest one).
- Feedback detector on the louder channel, rectifier with a soft knee before the RC network, the
  capacitor voltage is the control voltage, gain reduction in dB is proportional to it.
- Fixed release: single RC with the GroupDIY time constants.
- Auto: two RC pairs (42 ms, 5.1 s) charged by the same current: fast for short peaks, slow when the
  compression lasts.
- Gain element second harmonic, -75 dB at -18 dBFS, rising 1 dB per dB of level.
- Threshold knob in dB, 0 = -18 dBFS (console alignment, 0 dBu = -18 dBFS).

Assumed (not published)
- Attack nominal value = charging time constant of the network.
- Knee width per ratio (0.5, 0.1, 0.04 of the onset amplitude) and the control gain per ratio: solved so
  the local slope of the static curve equals the nominal ratio at 6 dB of gain reduction
  (`tools/bench/calibrate_ssl.py`). The ratio then grows with gain reduction, as in a feedback
  design with a linear rectifier.
- Auto pair weights: the slow pair is sized so a very long compression releases to 90 % in about 2.4 s.
- Added on top of the original: parallel mix (default 100 %) and an optional sidechain high pass
  (UAD added it, default off).

Measured results: see `docs/TESTING.md` (section Glue) and `tools/bench/results/`.
