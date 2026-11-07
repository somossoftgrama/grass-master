# Development notes

## Layout

    dsp/        pure Rust DSP core (no dependencies), unit tests in dsp/tests
    plugin/     CLAP wrapper (nih-plug) and the egui editor
    patches/    local patch for nih-plug and the pinned revision
    tools/      test harness, CI helpers and Windows scripts
    docs/       this folder

## Signal flow

Trim and bass cut, 4 band EQ, glue compressor with parallel mix, tape, stereo (mid/side width with the
side signal high passed for mono bass), look ahead limiter (2 ms lookahead plus 16 samples for the 8x true peak detector, reported as 112 samples at 48 kHz),
meters. Meters read the output and publish through a lock free bridge (`SharedMeters`) that the editor
polls, so the editor costs nothing on the audio thread.

## The limiter

Gain is a moving average of a sliding minimum over `lookahead + 1` samples, so the gain is already down
when the peak arrives. The peak it reads is the stereo linked true peak from `TruePeak` in
`dsp/src/limiter.rs`: 8x oversampling, a 32 tap Hann windowed sinc, normalised to unity at DC. Phase 0 is
the sample itself, so the sample peak is always covered. The detector needs 16 samples after the sample
it judges (`TP_DELAY`), so the delay line is `lookahead + 16` and the reported latency follows it.
It aims `TP_MARGIN_DB` (0.05 dB) under the ceiling, and a final clamp at the exact ceiling is a safety net
that never engages in the tests.

Tests use an independent measurer (16x, 64 taps, written separately in `dsp/tests/dsp.rs`) so the limiter
is never graded by its own ruler. `dsp/examples/tp_probe.rs` prints how different reference resolutions
read the same output.

## nih-plug patch (`patches/nih-plug-state-safety.patch`)

nih-plug is fetched at the revision in `patches/NIH_PLUG_REV` and patched. CI does this, and the README
shows the commands for a local build. The patch has five hunks in three files:

1. `src/wrapper/clap/wrapper.rs`, state load: refuse a state larger than 16 MiB. A corrupt state used
   to request an absurd allocation and abort the whole host (`clap-validator` `state-invalid-random`).
2. Same file: ask the host to rescan parameters after a state load, as the CLAP spec asks
   (`state-reproducibility-*`).
3. Same file, `gui.show` and `gui.hide`: return `true`. They returned `false`, and SoundCraft treats
   that as a failure and refuses to open the embedded editor ("the plugin could not show its editor").
4. `nih_plug_egui/Cargo.toml` and `src/editor.rs`: a `screenshot_no_srgb` feature for local screenshots
   on a virtual display with no sRGB capable GLX configuration. It is only enabled by the `standalone`
   feature of this plugin and never in a release.

The unpatched official `gain` example fails the same four validator tests, so the issue is in the
framework, not in this plugin. If the patch stops applying after a nih-plug update, regenerate it
against the pinned revision first.

## Local screenshots of the editor (Linux, no desktop needed)

The `standalone` feature builds a small program that opens the editor on a virtual display:

    cargo build -p grass-master --release --features standalone --bin grass-master-standalone
    GRASS_TEST_TONE=1 tools/shot.sh out.png 9     # plays a test signal and saves a screenshot
    tools/drive.sh prefix                          # also moves the mouse with XTest and saves before/after

The build needs X11, GL, JACK and ALSA development packages (see the CI workflow for the X11 and GL list; the standalone also links JACK and ALSA). On a
machine where you cannot install packages, extract the `.deb` files into a private folder and point
`PKG_CONFIG_PATH`, `LIBRARY_PATH` and `RUSTFLAGS` at it.

Rules the scripts follow, learned the hard way: use a private display number (`:97`), check it is free,
and kill only the process ids the script started.

## Release checklist

1. `cargo test -p grama-dsp --release` is green.
2. Push to `main`. The CI builds, tests and validates on Windows and Linux. Wait for it to be green.
3. Download the Windows artifact, verify its SHA-256 against the `.sha256` file in the artifact.
4. Install it (`tools/install_win.py <commit>` copies it to the per user CLAP folder and compares the
   hash on the PC).
5. Run `tools/pc_tests.py` and the editor checks in `docs/TESTING.md`.
6. Only then tell anyone it works.

## Ideas, not done

- Expose gain reduction as an output parameter so hosts can show it.
- Inter-sample peak aware limiter (oversampled detection).
- Resizable editor and high DPI checks.
- Presets.
