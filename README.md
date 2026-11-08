# Grass Master

A classic mastering chain as a CLAP plugin, built for indie, blues and rock and roll records that
should not sound ultra polished. Light on CPU and predictable.

Signal flow: input trim and bass cut, a fixed 1970s console stage (Era Console), a Neve 1084 style EQ,
an SSL 4000 G style glue compressor, Ampex ATR-102 style tape (15 or 30 ips), stereo width with mono
bass, a Waves L2 style look ahead limiter (true peak, ARC), and meters (sample peak, true peak, RMS,
LUFS momentary / short term / integrated, correlation, gain reduction).

![Grass Master editor](docs/grass-master-ui.png)

| Stage | Model of | Controls |
|---|---|---|
| Input | none (trim and high pass) | trim, bass cut and its frequency |
| Era Console | Neve 1970s console path (transformer, class A) | none: always on, drive it with TRIM |
| EQ | Neve 1084 | LF shelf (35, 60, 110, 220 Hz), one mid bell (0.36 to 7.2 kHz, Hi Q), HF shelf (10, 12, 16 kHz), high pass 45 to 360 Hz, low pass 6 to 18 kHz, response curve |
| Glue | SSL 4000 G bus compressor | threshold, ratio 2/4/10, attack 0.1 to 30 ms, release 0.1 to 1.2 s or Auto, makeup, mix, sidechain high pass |
| Tape | Ampex ATR-102 | drive, speed 15 or 30 ips, mix (off by default) |
| Stereo | none | width, mono bass below a frequency |
| Limiter | Waves L2 Ultramaximizer, with true peak detection | threshold, ceiling, release 0.01 to 1000 ms, ARC |

The models follow published specifications and measured curves (manuals, schematics, data sheets), not
the audio of the real units. `docs/HARDWARE_REFERENCES.md` lists, for every stage, the sources, what is
modelled and what is only assumed. Read it before trusting a number.

- Format: CLAP (stereo effect). No VST3, so no GPL licensing issues.
- Latency: 103 samples (about 2.1 ms at 48 kHz), reported to the host: 64 for the limiter look ahead and
  true peak detector, 39 for the 2x oversampler of the colour stages. It is constant, so switching stages
  never moves the audio.
- CPU: about 4.5 % of one core at 48 kHz with everything on (measured with `dsp/examples/bench.rs`).
- Tested: DSP unit tests (`cargo test -p grama-dsp`), `clap-validator` on Windows and Linux in CI, and
  bounce tests inside SoundCraft on Windows that compare the plugin with an offline renderer of the
  same DSP (`tools/pc_tests.py`).
- Sessions saved with builds before the hardware adaptation sound different: Vintage and the four band
  EQ are gone, and several knobs became switch positions.

## Build

CI does everything: see `.github/workflows/build.yml`. Locally:

    mkdir -p vendor && git clone https://github.com/robbert-vdh/nih-plug.git vendor/nih-plug
    git -C vendor/nih-plug checkout $(cat patches/NIH_PLUG_REV) && rm -rf vendor/nih-plug/.git
    patch -p1 -d vendor/nih-plug < patches/nih-plug-state-safety.patch
    # Linux needs X11 and GL dev packages for the editor (see the workflow)
    cargo build -p grass-master --release

The patch makes nih-plug refuse absurd state sizes (a corrupt state could abort the host) and
tells the host to rescan parameters after a state load, as the CLAP spec asks.

## Install

Copy `grass-master.clap` to `%COMMONPROGRAMFILES%\CLAP` (all users) or
`%LOCALAPPDATA%\Programs\Common\CLAP` (current user), then rescan plugins in your host.

## Status

Beta. The editor (egui, 1242x392) is one row in signal order, with small arrows between the stages:
INPUT, EQ, GLUE, TAPE, STEREO, LIMITER, METERS. Hand drawn knobs (drag, Shift for fine, wheel, double
click to reset; switch knobs step one position per 24 px of drag), LED toggles per module, an EQ response
curve, VU needles for glue and limiter gain reduction inside their own panels, LED ladders for peak and
true peak, and LCD readouts for LUFS (integrated, short term, momentary), true peak and RMS. The Era
Console has no panel: it has no controls and is always on. The standalone build (`--features standalone`)
is for local screenshots only and is never part of the release.

## Documentation

- [docs/TESTING.md](docs/TESTING.md): what was tested, how, and the measured results (and the gaps).
- [docs/HARDWARE_REFERENCES.md](docs/HARDWARE_REFERENCES.md): the hardware each stage follows, the sources, what is modelled and what is assumed.
- [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md): layout, the nih-plug patch, local screenshots, release checklist.

## License

MIT. Built with [nih-plug](https://github.com/robbert-vdh/nih-plug) (ISC).
