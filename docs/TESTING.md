# Testing Grass Master

Every claim below was measured. Numbers come from the runs of 4 to 5 November 2026 on build `5787711`
(Windows x64 `.clap`, SHA-256 `cef064443fda49ad3870da1dafb24b32455392c53b3d3aa085c3b7c7b3f1db0f`).

## Layers

| Layer | Where it runs | What it proves |
|---|---|---|
| DSP unit tests (`cargo test -p grama-dsp`) | CI on Windows and Linux, and locally | The audio maths: filters, glue slope, tape harmonics, limiter ceiling and latency, LUFS and true peak meters |
| `clap-validator` | CI on Windows and Linux | The plugin follows the CLAP spec (34 passed, 0 failed, 10 skipped) |
| Host load test (`soundcraft-clap-host`) | Linux, local | A real host can scan, instantiate, set parameters, process and save state |
| Bounce tests (`tools/pc_tests.py`) | Windows PC, SoundCraft engine | The installed `.clap` inside a real DAW engine, measured on the rendered audio |
| Editor tests (`tools/pc_gui.py`, `tools/windows/input.ps1`) | Windows PC, SoundCraft desktop app | The editor opens, draws, and answers real mouse input |

## Bounce tests in SoundCraft on Windows (16 of 16 passed)

Test audio: a 20 s deterministic mix (kick, bass, chords, hats, peak -0.5 dBFS) plus calibrated tones
(`tools/pctest_gen.py`). Every check reads the rendered WAV, not the screen.

| Check | Result |
|---|---|
| SoundCraft scans and finds the plugin | found |
| Latency (plugin reports 112 samples at 48 kHz) | output aligned with the dry signal, lag 0 |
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

- The editor opens in a native window of about 975 x 535 and renders completely (no black areas, no
  clipped text). Meters show real values while audio plays.
- Mouse, verified by reading the session parameters (not by looking at the picture):
  drag moved TRIM from 0.0 to +4.5 dB, the wheel raised LF GAIN to +2.0 dB, clicks toggled BASS CUT,
  EQ ON and GLUE ON, and a double click returned TRIM to its default (0.6875 to 0.5000).
- SoundCraft redraws at about 4 frames per second on that PC (about 250 ms per frame measured through
  its control channel). Gestures shorter than about half a second are dropped. Real use is fine, but a
  scripted test has to move slowly (`sdrag`, `sclick` and `swheel` in `input.ps1` pause on purpose).
- Not tested: Shift for fine adjustment, keyboard focus, resizing, high DPI, closing and reopening the
  window many times, and two instances at once.

## Known gaps

- True peak between samples: the limiter works on sample peaks. The meter reads true peak (4x
  oversampled), but the limiter can still pass inter-sample peaks. Use a ceiling of -1 dB or lower.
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
