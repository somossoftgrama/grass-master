# Grass Master

A classic mastering chain as a CLAP plugin, built for indie, blues and rock and roll records that
should not sound ultra polished. Light on CPU and predictable.

Signal flow: input trim and bass cut, a fixed 1970s console stage (Era Console), Neve 1084 style EQ, SSL G style glue compressor, Ampex ATR-102 style tape (15 or 30 ips),
stereo width with mono bass, look ahead limiter with ceiling, and meters (sample peak, true peak,
RMS, LUFS momentary / short term / integrated, correlation, gain reduction).

- Format: CLAP (stereo effect). No VST3, so no GPL licensing issues.
- Latency: 151 samples (about 3.1 ms at 48 kHz), reported to the host: 112 for the limiter look ahead and
  true peak detector, 39 for the 2x oversampler of the colour stage. It is constant, so switching stages
  never moves the audio.
- CPU: about 4.5 % of one core at 48 kHz with everything on (measured with `dsp/examples/bench.rs`).
- Tested: DSP unit tests (`cargo test -p grama-dsp`) and `clap-validator` on Windows and Linux in CI.

## Era Console

A fixed Neve style transformer and class A stage, always on, with no controls. It is clean at normal
levels (about 0.03 % distortion at +20 dBu) and gets harder when the input trim pushes it toward the
+26 dBu clip point. See `docs/HARDWARE_REFERENCES.md`.

![Grass Master editor in SoundCraft on Windows](docs/grass-master-ui-windows.png)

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

Beta. The editor (egui, 960x540) has a vintage look: hand drawn knobs (drag, Shift for fine, wheel,
double click to reset), LED toggles per module, VU needles for glue and limiter gain reduction, LCD
readouts for LUFS (integrated, short term, momentary), true peak and RMS, LED ladders and a
correlation bar. The standalone build (`--features standalone`) is for local screenshots only and is
never part of the release.

## Documentation

- [docs/TESTING.md](docs/TESTING.md): what was tested, how, and the measured results (and the gaps).
- [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md): layout, the nih-plug patch, local screenshots, release checklist.

![Grass Master editor inside SoundCraft on Windows](docs/grass-master-ui-windows.png)

## License

MIT. Built with [nih-plug](https://github.com/robbert-vdh/nih-plug) (ISC).
