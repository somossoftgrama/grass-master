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

## Tape: Ampex ATR-102 (`dsp/src/tape.rs`)

Sources (data in `tools/bench/reference/ampex_atr102.json`)
- ATR Master Tape Specifications (atrtape.com, web.archive.org copy), recording performance of the
  Ampex-Aria ATR-102 at 30 ips with 185 nWb/m = 0 VU: third harmonic of a 1 kHz tone 0.032 %, 0.096 %,
  0.28 %, 0.49 % at 0, +6, +10, +12 dB over operating level; 3 % at +18 dB; saturation output level (linearity
  within 1 dB) 23.5 dB at 1 kHz, 16.1 dB at 10 kHz, 15.2 dB at 16 kHz.
- Jack Endino, "Response Curves of Analog Recorders" (endino.com/graphs): measured ATR-102 half inch with
  extended low frequency heads at 30 ips. Digitised from the image (red trace, +-0.1 dB): roll off below
  40 Hz (-0.84 dB at 30 Hz, -2.05 at 25, -4.31 at 20), +0.4 dB at 80 Hz, a 0.3 dB dip near 200 Hz, flat to 20 kHz.
- UAD Ampex ATR-102 manual: the emulation works at an internal level of -12 dBFS = 0 dB on the meters.
- Gearspace (ATR-102 15 vs 30 ips, UAD/Anamod comparison thread): at 15 ips the head bump is an octave lower
  and the top is less extended; one engineer reports -1.2 dB at 16 kHz and -3 dB at 20 kHz on a hardware
  ATR-102 with 456 at 15 ips.
- Chowdhury, "Real-time Physical Modelling for Analog Tape Machines" (DAFx-19): playback loss terms and the
  Jiles-Atherton hysteresis model (not used here, see below).

Modelled
- Record shelf (+8.4 dB at 6 kHz) before the curve and its exact inverse after it: the highs saturate 7.4 to
  8.3 dB earlier (data sheet) and the small signal response stays flat.
- Memoryless curve `x / (1 + |x|^p)^(q/p)`, p = 2.17, q = 1.8, fitted to the third harmonic data
  (`tools/bench/fit_tape_curve.py`). The output holds beyond the peak of the curve.
- Machine response at 30 ips: highpass, bump and dip fitted to the digitised curve (rms error 0.19 dB).
- 15 ips: bump an octave lower, highpass at half the frequency, 2nd order low pass at 20 kHz (-1.5 dB at
  16 kHz, -3 dB at 20 kHz).
- 0 VU = -12 dBFS. The drive control raises the record level above 0 VU; the output is level matched at
  small signals.

Assumed or not modelled
- 15 ips low end (bump height 1.0 dB at 44 Hz, highpass 11 Hz, dip at 85 Hz): no published ATR-102 measurement
  was found.
- A static curve cannot reproduce both 3 % third harmonic at +18 dB and only 1 dB of compression at +23.5 dB
  (that needs hysteresis). The fit favours the distortion data: third harmonic is within about 25 % up to +12 dB
  and 29 % low at +18 dB, and 1 dB compression happens 2 to 3 dB earlier than the data sheet.
- Hysteresis memory, wow and flutter (0.02 %), tape noise (-68 dB), bias, even harmonics and the mid
  bump some emulations show at 15 ips are not modelled.
