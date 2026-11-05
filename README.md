# Grass Master

A classic mastering chain as a CLAP plugin, built for indie, blues and rock and roll records that
should not sound ultra polished. Light on CPU and predictable.

Signal flow: input trim and bass cut, 4 band EQ, glue compressor with parallel mix, tape saturation,
stereo width with mono bass, look ahead limiter with ceiling, and meters (sample peak, true peak,
RMS, LUFS momentary / short term / integrated, correlation, gain reduction).

- Format: CLAP (stereo effect). No VST3, so no GPL licensing issues.
- Latency: 2 ms, reported to the host (the limiter look ahead). Everything else is zero latency.
- Tested: DSP unit tests (`cargo test -p grama-dsp`) and `clap-validator` on Windows and Linux in CI.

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

Beta. The editor (egui, 960x540) has a vintage layout: hand drawn knobs (drag, Shift for fine, wheel,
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
