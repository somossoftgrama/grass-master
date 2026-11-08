# Testing Grass Master

Every claim below was measured. This file has a current part (the hardware adaptation of 7 November 2026,
sections "Glue", "Tape", "EQ and Era Console", "Limiter") and an older part (the first beta, 4 to 5
November, sections marked historical). Where the two disagree, the current part wins.

## Current state (7 November 2026)

- `cargo test -p grama-dsp --release`: all pass (glue 10, tape 6, EQ 6, Era 5, colour 4, limiter 5, plus the
  general DSP tests with the true peak limiter checks).
- CI (Linux and Windows): build, DSP tests and `clap-validator` green on every commit listed in the
  vault runbook.
- Bounce tests in SoundCraft on Windows (`tools/pc_tests.py`): 27 of 27 checks, listed below. Each one
  compares the installed `.clap` with the offline renderer of the same DSP (`dsp/examples/render.rs`).
- Editor layout (8 November 2026): one row in signal order, 1242x392. Checked on a screenshot of the
  standalone build (no clipped or overlapping text, both VU needles visible from the pivot). The saved
  window size uses a new state key (`editor-state-v2`), so old sessions open at the new size.
- Not tested by a machine: listening against a real console, tape machine or L2 (no audio of those units
  was available), mouse use of the new EQ panel, the switch knobs and the ARC button, high DPI, Shift for
  fine adjustment.

| Check (SoundCraft against the offline renderer unless said) | Result |
|---|---|
| Scan finds the plugin | found |
| Output aligned with the dry signal (plugin reports 103 samples) | lag 0 |
| Era Console only: level within 0.15 dB of dry | -0.018 dB |
| Limiter, ARC on and off: +12 dB push, ceiling -1 dB, music stem | peak -1.100 dBFS, 0 samples on the ceiling |
| Limiter level against the renderer, ARC on / off | -6.82 / -6.79 dBFS rms, both identical to the renderer |
| Glue 2:1, 4:1, 10:1, -12 dBFS tone | 1.93 / 4.38 / 5.50 dB of reduction, identical to the renderer |
| Glue 50 % parallel mix | between dry and wet |
| Tape 15 and 30 ips: H3 and level at +16 dB over 0 VU | -37.6 dBc and -11.4 dBFS, identical |
| Tape: bass follows the speed (30 Hz, 15 against 30 ips) | 1.18 dB, identical |
| EQ: +12 dB low shelf, +12 dB mid bell, 160 Hz high pass | 11.95 / 5.16 / -43.66 dB (renderer 11.99 / 5.16 / -43.62) |
| Mono bass removes an out of phase 50 Hz | -15.0 dBFS off, -45.4 dBFS on |
| Save and reopen a session | identical audio |
| Custom ceiling respected after the whole chain | peak -5.28 dBFS (the chain also trims and compresses) |
| Bypass | identical audio, max difference 0.0 |
| Era Console pushed +12 dB, 1 kHz and 30 Hz | H2 and H3 identical to the renderer (-72.0 / -67.5 and -76.0 / -62.5 dBc) |
| Era Console harmonic content at +22 dBu | THD 0.049 % |
| Speed: 20 s bounce with the full chain | 3.2 s wall clock including ssh |

## Layers (historical, first beta)

| Layer | Where it runs | What it proves |
|---|---|---|
| DSP unit tests (`cargo test -p grama-dsp`) | CI on Windows and Linux, and locally | The audio maths: filters, glue slope, tape harmonics, limiter ceiling and latency, LUFS and true peak meters |
| `clap-validator` | CI on Windows and Linux | The plugin follows the CLAP spec (34 passed, 0 failed, 10 skipped) |
| Host load test (`soundcraft-clap-host`) | Linux, local | A real host can scan, instantiate, set parameters, process and save state |
| Bounce tests (`tools/pc_tests.py`) | Windows PC, SoundCraft engine | The installed `.clap` inside a real DAW engine, measured on the rendered audio |
| Editor tests (`tools/pc_gui.py`, `tools/windows/input.ps1`) | Windows PC, SoundCraft desktop app | The editor opens, draws, and answers real mouse input |

## Bounce tests in SoundCraft on Windows (historical: first beta, 16 of 16 passed)

Test audio: a 20 s deterministic mix (kick, bass, chords, hats, peak -0.5 dBFS) plus calibrated tones
(`tools/pctest_gen.py`). Every check reads the rendered WAV, not the screen.

| Check | Result |
|---|---|
| SoundCraft scans and finds the plugin | found |
| Latency (plugin reports 151 samples at 48 kHz) | output aligned with the dry signal, lag 0 |
| Neutral settings are transparent | max difference 0.0 (bit exact) |
| Limiter, +12 dB push, ceiling -1 dB | peak -1.000 dBFS, 0.02 % of samples on the ceiling (gain riding, not clipping) |
| Limiter makes material louder | RMS -8.2 dBFS against -15.2 dry |
| Glue 2:1, threshold -30 dB, -12 dB tone | 8.58 dB of gain reduction (about 9 expected) |
| Glue 50 % parallel mix | between dry and fully compressed (-15.0, -18.3, -23.6 dBFS) |
| Tape, 3rd harmonic | -39.9 dB at 3 dB drive, -23.7 dB at 12 dB drive, DC 5e-10 |
| EQ low shelf +12 dB at 30 Hz | +11.69 dB |
| Mono bass, out of phase 50 Hz | -15.0 dBFS off, -45.4 dBFS on |
| Save and reopen a session | identical audio, max difference 0.0 |
| Bypass | identical audio, max difference 0.0 |
| Speed, 20 s bounce, full chain | 2.1 s wall clock including ssh and copy (dry reference 1.5 s) |

One check initially looked wrong (a custom -2 dB ceiling gave a peak of -5.2 dBFS). That is expected: the
test also applied -3 dB of input trim and glue compression, so the limiter never reached the ceiling.
The ceiling itself is covered by the limiter test above.

## Editor tests inside SoundCraft on Windows

- The editor opens in a native window of about 960 x 680 and renders completely (no black areas, no
  clipped text). Meters show real values while audio plays.
- Mouse, verified by reading the session parameters (not by looking at the picture):
  drag moved TRIM from 0.0 to +4.5 dB, the wheel raised LF GAIN to +2.0 dB, clicks toggled BASS CUT,
  EQ ON and GLUE ON, and a double click returned TRIM to its default (0.6875 to 0.5000).
- SoundCraft redraws at about 4 frames per second on that PC (about 250 ms per frame measured through
  its control channel). Gestures shorter than about half a second are dropped. Real use is fine, but a
  scripted test has to move slowly (`sdrag`, `sclick` and `swheel` in `input.ps1` pause on purpose).
- Not tested: Shift for fine adjustment, keyboard focus, resizing, high DPI, closing and reopening the
  window many times, and two instances at once.

## True peak (build `35bb15e`, still valid: the detector was kept)

The limiter used to look only at sample peaks. On a real mix (The Peacemakers, no master chain, peaks at
+2.4 dBFS going in) a -1 dB ceiling gave -0.55 dBTP, so 0.45 dB leaked between samples. The limiter now
judges an 8x oversampled true peak (32 tap windowed sinc) and aims 0.10 dB under the ceiling (margin raised from 0.05 in the Vintage build). It costs
16 samples of latency (112 at 48 kHz in total) and about 1.3 points of CPU (3.6 % of one core).

| Measurement | Before | After |
|---|---|---|
| Peacemakers mix through the plugin, default settings, SoundCraft's own meter | -0.55 dBTP | -1.05 dBTP |
| Same file measured with ffmpeg (EBU R128) | not measured | -1.0 dBTP |
| Same file measured with a 16x scipy polyphase oversampler | not measured | -1.04 dBTP |
| Sine at fs/4, 45 degrees (samples read -3 dB, waveform reaches 0 dB), -1 dB ceiling | 0 dBTP (passes untouched) | -1.05 dBTP |
| 200 sine program material up to 17.5 kHz, +6/+9/+12 dB push, ceilings -0.3/-1/-2 dB (independent 16x, 64 tap reference) | not measured | 0.006 to 0.018 dB under the ceiling |

Loudness cost on the Peacemakers file: 0.04 LU (-15.40 to -15.44 LUFS).

Limits, stated plainly: white noise with energy right up to Nyquist hides peaks that no finite filter
finds. A very fine reference (16x, 64 taps) still reads that signal 0.8 dB over the ceiling, and 128
taps read it even higher. Real masters are band limited (an MP3 at 256 kbps stops near 20 kHz), and on
band limited material the limiter is within 0.02 dB. The white noise test only prints this number.
Re-encoding to MP3 adds its own overshoot: the same masters measure 0.25 to 0.65 dB above the WAV after
a 256 kbps encode (-0.8, -0.7 and -0.4 dBTP for the three Peacemakers versions).

## Against a reference master (The Peacemakers, 5 November 2026)

Same mix, rendered with the original Ozone chain on one side and Grass Master in SoundCraft on the other.
Tone is the long term spectrum in octave bands, level removed.

| Version | LUFS | LRA | True peak (WAV) |
|---|---|---|---|
| Original chain (UADx Oxide, Pultec, LA-2A, Ozone 11 Maximizer) | -7.6 | 2.1 LU | +1.1 dBTP in the MP3 |
| Grass Master, light | -12.5 | 2.8 LU | -1.05 |
| Grass Master, medium | -9.7 | 2.3 LU | -1.04 |
| Grass Master, loud | -7.8 | 1.4 LU | -1.04 |
| Mix without master | -14.7 | 3.3 LU | +2.6 dBFS |

The loud version's EQ was matched to the reference by measuring and correcting twice: every octave band
from 20 Hz to 16 kHz ended within 0.9 dB. The first attempt, before matching, was 3 dB short in the sub
and the top octave and 2.5 dB hot between 600 Hz and 5 kHz.

What the numbers say about the limiter: at the same loudness the loud version is more squashed than the
reference (crest 9.8 dB against 11.3, LRA 1.4 against 2.1). A slow release gives the crest back (11.5 dB)
but costs 1.8 LU of loudness, and more push saturates near -8.1 LUFS. The Ozone Maximizer reaches -7.6
while keeping the dynamics, so a program dependent release is the next thing to build. These are
measurements; nobody has listened yet.

## Known gaps

- True peak is an estimate for content up to Nyquist, see above.
- SoundCraft classifies the plugin as an EQ and does not show the glue gain reduction in its own strip.
  The editor shows it.
- No listening test against a reference master yet. Everything above is measurement.

## Running the tests

Linux, anywhere:

    cargo test -p grama-dsp --release
    clap-validator validate dist/grass-master.clap

Windows PC through SSH (see `tools/`):

    export GM_PC=user@pc-address GM_PC_USERDIR=C:/Users/you GM_WORK=$HOME/gm-work GM_PC_KEY=~/.ssh/key
    python3 tools/pctest_gen.py          # test audio, copy it to %LOCALAPPDATA%\Temp\gt on the PC
    python3 tools/pc_tests.py            # all bounce tests, or name some: limiter glue tape

The editor tests also need three scheduled tasks on the PC created with `/it` (interactive), because a
process started over SSH cannot reach the desktop: one runs `tools/windows/launch.ps1`, one
`shot.ps1`, one `input.ps1`. Delete them when done (`schtasks /delete /tn <name> /f`).

## Lessons from the harness

- SoundCraft writes WAV with the extensible format tag (65534). A reader must look at the sub-format.
- `Move` is an alias of `Move-Item` in PowerShell, so a function with that name never ran. The cursor
  did not move and the first mouse test failed for that reason, not because of the plugin.
- Never run a test display on `:99` if a remote desktop service owns it.
- Do not use `pkill -f` inside a script: it matches its own shell.

## Vintage stage (historical: removed on 7 November 2026, replaced by the Era Console)

Bounce tests on Windows, 7 of 7 (23 of 23 for the whole bench):

| Test | Result |
|---|---|
| Console: lows saturate more than highs | 60 Hz THD -19.0 dB, 2 kHz THD -37.9 dB (12 dB drive) |
| Tube: second harmonic beats the third | H2 -27.9 dBFS, H3 -38.6 dBFS; DC 2.8e-09 |
| Tape: loud highs compress more than mids | -11.75 dB at 9 kHz, -5.02 dB at 1 kHz (14 dB drive) |
| Small signals stay flat in all voicings | 10 kHz vs 1 kHz at -50 dBFS, worst 0.001 dB |
| Vintage on, mix 0 | lag 0, difference -60 dB (filter ripple) |
| Vintage on, quiet music | lag 0 above the bass |

The bench reads `tools/params.txt` (regenerate with `PARAMDUMP=1 sc-probe <dir>` after adding parameters).
The editor window only draws its first frame after the first mouse event in SoundCraft on Windows.

Listening test (Peacemakers, strong preset, all at -7.7 LUFS): tone stays within 0.7 dB per band of Ozone
for Console and Tape. Tube adds 2.2 dB at 20 to 40 Hz (known, to be tuned).

## Glue: SSL 4000 G model (build `74cb6dc`)

Model, sources and assumptions: `docs/HARDWARE_REFERENCES.md`. Tests: `dsp/tests/glue_ssl.rs` (10 tests,
Linux and CI), `tools/bench/glue_suite.py` (audio measurements, results in
`tools/bench/results/glue_ssl_after.json`, before-adaptation numbers in `baseline_before_adaptation.json`),
and `tools/pc_tests.py glue` (SoundCraft on Windows against the offline renderer).

| Check | Result |
|---|---|
| Local slope at 6 dB of reduction, 2:1 / 4:1 / 10:1 | within 25 % / 20 % / 25 % of nominal (test) |
| Release to 90 % after a long burst, positions 0.3 / 0.6 / 1.2 s | 292 / 605 / 1267 ms (0.1 s position: 193 ms, see sources) |
| Attack, time to 63 % of the final reduction, 0.1 to 30 ms positions | 0, 0, 0.5, 1.5, 4, 10.5 ms (feedback makes it faster than the time constant) |
| Auto release, burst 0.15 s / 1.5 s / 12 s | 99 / 121 / 2037 ms to 90 % |
| Threshold knob | 20 dB of knob moves the 1 dB reduction level by 20 dB (+-0.8) |
| 2:1 with the threshold at +20 | 0.18 dB of reduction at -20 dBFS (SSL: present); 4:1 and 10:1: none at -10 dBFS |
| Distortion of the gain element | -87 / -75 / -63 dB at -30 / -18 / -6 dBFS, second harmonic only |
| Dominant sidechain | a loud left channel gives both channels the same gain (within 0.2 dB) |
| SoundCraft on Windows vs offline renderer, -12 dBFS tone | 2:1 1.94 dB, 4:1 4.38 dB, 10:1 5.49 dB reduction, identical on both (0.00 dB) |

Static curve, 1 kHz tone, threshold 0 (onset at -18 dBFS), gain in dB at -31 / -22 / -13 / -1 dBFS:
2:1 -0.26 / -0.51 / -1.73 / -6.50; 4:1 0.00 / -0.05 / -3.72 / -12.90; 10:1 0.00 / 0.00 / -4.66 / -15.61.

Not covered: no comparison with a physical SSL unit or its published measurements, only with the
published specifications and documented behaviour. The editor with the switch knobs (drag steps
through the positions) compiled and passed clap-validator but has not been tried by hand yet.

## Tape: Ampex ATR-102 model

Model, sources and assumptions: `docs/HARDWARE_REFERENCES.md`. Tests: `dsp/tests/ampex.rs` (6 tests),
`tools/bench/tape_suite.py` (results in `tools/bench/results/tape_ampex_after.json`),
`tools/pc_tests.py tape` (SoundCraft on Windows against the offline renderer). 0 VU = -12 dBFS.

| Check | Result |
|---|---|
| Third harmonic, 1 kHz, 30 ips, at 0 / +6 / +10 / +12 / +18 dB (data sheet 0.032 / 0.096 / 0.28 / 0.49 / 3 %) | 0.025 / 0.112 / 0.302 / 0.495 / 2.14 % |
| 1 dB compression, 1 / 10 / 16 kHz (data sheet 23.5 / 16.1 / 15.2 dB) | +20.75 / +13.25 / +12.25 dB (gaps 7.5 and 1.0 dB against 7.4 and 0.9) |
| 30 ips response against the digitised ATR-102 curve, 20 Hz to 20 kHz | within 0.45 dB at 13 test points (test); 20 / 25 / 30 / 80 Hz: -4.07 / -2.15 / -1.19 / +0.39 dB |
| 15 ips top end, 16 / 20 kHz (reported -1.2 / -3 dB) | -1.21 / -3.01 dB |
| 15 ips head bump | at 44 Hz, against 87 Hz at 30 ips |
| Small signal gain with 0 / 6 / 12 dB of drive | within 0.1 dB of unity (level matched) |
| Overdrive | the output holds at +40 dB, it does not fall back |
| Aliasing (6 kHz at +9 dB, 10 kHz at +6 dB, 3.1 kHz at +12 dB over 0 VU) | worst non harmonic component -97 dBc |
| CPU, whole chain with tape on | about 3.8 % of one core |

Not covered: no comparison with a physical ATR-102 at 15 ips (no published measurement found), no hysteresis,
wow and flutter or noise.

## EQ (Neve 1084 model) and Era Console

Model and sources: `docs/HARDWARE_REFERENCES.md`. Tests: `dsp/tests/neve_eq.rs` (5), `dsp/tests/era.rs` (5),
`dsp/tests/colour.rs` (4, oversampler and tape plumbing), `tools/bench/eqera_suite.py` (results in
`tools/bench/results/eq_era_after.json`), `tools/pc_tests.py eq era` (SoundCraft on Windows against the
offline renderer).

| Check | Result |
|---|---|
| Mid peak gain at each of the six positions, +-9 and +-18 dB | within 0.3 dB (test); +18 dB gives 18.00 dB at every centre |
| Hi Q | narrows the bell (test); bandwidth at +12 dB, 1.6 kHz: 0.50 octave, 0.33 octave with Hi Q |
| Low shelf +16 dB, every position | 8.0 dB at the corner, 14.5 to 15.95 dB three octaves below |
| High shelf -16 dB, every position | -8.0 dB at the corner, -15.6 to -16.0 dB above it |
| High pass, 45 / 70 / 160 / 360 Hz | -3.0 dB at the corner, -18.1 to -18.3 dB an octave below |
| Low pass, 6 to 18 kHz | -3.0 dB at the corner; slope steeper than analog near Nyquist (bilinear) |
| Era console THD at +20 dBu: 50 Hz / 1 kHz / 10 kHz (limit 0.07 %) | 0.036 / 0.029 / 0.020 % |
| Era console THD at +4 dBu, 1 kHz (limit 0.02 %) | 0.003 % |
| Era console, 30 Hz at +20 dBu, 20 Hz at +26 dBu | 0.12 %, 1.24 % (rises toward the low end) |
| Era console gain at +4 dBu, 20 Hz / 50 Hz / 1 kHz / 20 kHz | -0.10 / -0.01 / 0.00 / 0.00 dB (sheet allows +-0.25 dB) |
| Era console, 1 kHz gain at +4 / +20 / +26 / +32 dBu | 0.00 / 0.00 / -0.24 / -4.11 dB (soft clip) |
| Subsonic 2 Hz at 2.0 amplitude | bounded, finite output |

Not covered: no comparison with a physical Neve unit, no measurement of the real mid band Q, shelf shape or
the transformer's frequency dependent distortion (only the published limits).

## Limiter (Waves L2 model)

Tests: `dsp/tests/limiter_l2.rs` (5), the true peak tests in `dsp/tests/dsp.rs`, `tools/bench/limiter_suite.py`
(results in `tools/bench/results/limiter_after.json`), `tools/pc_tests.py limiter` (SoundCraft against the
offline renderer on the music stem, ARC on and off, level within 0.05 dB).

| Check | Result |
|---|---|
| Latency at 48 kHz | 64 samples |
| Gain below the threshold (thr -12, ceil 0) | +12.0 dB at -50, -30, -24, -20 dBFS; 9.9 dB at -10, 1.9 dB at -2 (limiting) |
| Peak after +12 dB push, ceiling -1 dB, music stem | -1.10 dBFS (0.1 dB true peak margin), 0 samples on the ceiling |
| Manual release 1 / 20 / 100 / 1000 ms | 90 % recovery within 20 % of 2.3 time constants |
| ARC, 15 ms burst vs 1.5 s part | 42 ms vs 349 ms to 90 % recovery |

Not covered: no comparison with a real L2 (no audio from one); ARC curve is an assumption.
