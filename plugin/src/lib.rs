//! Grass Master: a classic mastering chain as a CLAP plugin.
//! Trim and HPF, 4 band EQ, glue compressor with parallel mix, tape saturation, a vintage colour
//! stage (console, tube, tape voicings), stereo width with mono bass, and a look ahead limiter with a multi reading meter.
mod editor;

use grama_dsp::eq::EqSettings;
use grama_dsp::glue::GlueSettings;
use grama_dsp::input::InputSettings;
use grama_dsp::limiter::LimiterSettings;
use grama_dsp::stereo::StereoSettings;
use grama_dsp::tape::TapeSettings;
use grama_dsp::vintage::{VintageMode, VintageSettings};
use grama_dsp::{Chain, ChainSettings, SharedMeters};
use nih_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

/// Parameters are re-read every this many samples (coefficients are rebuilt only when they change).
const BLOCK: usize = 32;

fn db_param(name: &str, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min, max })
        .with_unit(" dB")
        .with_smoother(SmoothingStyle::Linear(25.0))
        .with_step_size(0.1)
}
fn hz_param(name: &str, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Skewed { min, max, factor: FloatRange::skew_factor(-1.5) })
        .with_unit(" Hz")
        .with_smoother(SmoothingStyle::Logarithmic(25.0))
        .with_value_to_string(formatters::v2s_f32_rounded(0))
}
fn ms_param(name: &str, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Skewed { min, max, factor: FloatRange::skew_factor(-1.5) })
        .with_unit(" ms")
        .with_smoother(SmoothingStyle::Linear(25.0))
        .with_value_to_string(formatters::v2s_f32_rounded(1))
}
/// A knob with fixed positions (an SSL style switch). The host sees an integer index.
fn stop_param(name: &str, default: i32, labels: &'static [&'static str]) -> IntParam {
    IntParam::new(name, default, IntRange::Linear { min: 0, max: labels.len() as i32 - 1 })
        .with_value_to_string(Arc::new(move |v| labels[(v.max(0) as usize).min(labels.len() - 1)].to_string()))
        .with_string_to_value(Arc::new(move |t| {
            let t = t.trim();
            labels.iter().position(|l| l.eq_ignore_ascii_case(t)).map(|i| i as i32).or_else(|| t.parse::<i32>().ok())
        }))
}
fn stop(p: &IntParam, max: usize) -> usize {
    (p.value().max(0) as usize).min(max)
}
fn pct_param(name: &str, default: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max })
        .with_smoother(SmoothingStyle::Linear(25.0))
        .with_unit(" %")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage())
}
fn q_param(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Skewed { min: 0.4, max: 4.0, factor: FloatRange::skew_factor(-1.0) })
        .with_smoother(SmoothingStyle::Linear(25.0))
        .with_value_to_string(formatters::v2s_f32_rounded(2))
}

/// The three voicings of the vintage stage.
#[derive(Enum, Debug, PartialEq, Eq, Clone, Copy)]
pub enum VintageVoice {
    #[id = "console"]
    #[name = "Console"]
    Console,
    #[id = "tube"]
    #[name = "Tube"]
    Tube,
    #[id = "tape"]
    #[name = "Tape"]
    Tape,
}
impl From<VintageVoice> for VintageMode {
    fn from(v: VintageVoice) -> Self {
        match v {
            VintageVoice::Console => VintageMode::Console,
            VintageVoice::Tube => VintageMode::Tube,
            VintageVoice::Tape => VintageMode::Tape,
        }
    }
}

#[derive(Params)]
pub struct GrassParams {
    #[persist = "editor-state"]
    pub editor_state: Arc<nih_plug_egui::EguiState>,

    // input
    #[id = "trim"]
    pub trim: FloatParam,
    #[id = "hpf_on"]
    pub hpf_on: BoolParam,
    #[id = "hpf_hz"]
    pub hpf_hz: FloatParam,
    // EQ
    #[id = "eq_on"]
    pub eq_on: BoolParam,
    #[id = "lf_db"]
    pub lf_db: FloatParam,
    #[id = "lf_hz"]
    pub lf_hz: FloatParam,
    #[id = "lmf_db"]
    pub lmf_db: FloatParam,
    #[id = "lmf_hz"]
    pub lmf_hz: FloatParam,
    #[id = "lmf_q"]
    pub lmf_q: FloatParam,
    #[id = "hmf_db"]
    pub hmf_db: FloatParam,
    #[id = "hmf_hz"]
    pub hmf_hz: FloatParam,
    #[id = "hmf_q"]
    pub hmf_q: FloatParam,
    #[id = "hf_db"]
    pub hf_db: FloatParam,
    #[id = "hf_hz"]
    pub hf_hz: FloatParam,
    // glue compressor
    #[id = "glue_on"]
    pub glue_on: BoolParam,
    #[id = "g_thr"]
    pub g_thr: FloatParam,
    #[id = "g_ratio"]
    pub g_ratio: IntParam,
    #[id = "g_att"]
    pub g_att: IntParam,
    #[id = "g_rel"]
    pub g_rel: IntParam,
    #[id = "g_auto"]
    pub g_auto: BoolParam,
    #[id = "g_makeup"]
    pub g_makeup: FloatParam,
    #[id = "g_mix"]
    pub g_mix: FloatParam,
    #[id = "g_schp"]
    pub g_schp: FloatParam,
    // tape
    #[id = "tape_on"]
    pub tape_on: BoolParam,
    #[id = "t_drive"]
    pub t_drive: FloatParam,
    #[id = "t_tone"]
    pub t_tone: FloatParam,
    #[id = "t_bump"]
    pub t_bump: FloatParam,
    #[id = "t_mix"]
    pub t_mix: FloatParam,
    // vintage
    #[id = "vint_on"]
    pub vint_on: BoolParam,
    #[id = "vint_mode"]
    pub vint_mode: EnumParam<VintageVoice>,
    #[id = "vint_drive"]
    pub vint_drive: FloatParam,
    #[id = "vint_mix"]
    pub vint_mix: FloatParam,
    // stereo
    #[id = "width"]
    pub width: FloatParam,
    #[id = "bm_on"]
    pub bm_on: BoolParam,
    #[id = "bm_hz"]
    pub bm_hz: FloatParam,
    // limiter
    #[id = "lim_on"]
    pub lim_on: BoolParam,
    #[id = "l_push"]
    pub l_push: FloatParam,
    #[id = "l_ceil"]
    pub l_ceil: FloatParam,
    #[id = "l_rel"]
    pub l_rel: FloatParam,
}

impl Default for GrassParams {
    fn default() -> Self {
        Self {
            editor_state: editor::default_state(),
            trim: db_param("Input Trim", 0.0, -12.0, 12.0),
            hpf_on: BoolParam::new("Bass Cut", false),
            hpf_hz: hz_param("Bass Cut Freq", 30.0, 10.0, 150.0),

            eq_on: BoolParam::new("EQ", true),
            lf_db: db_param("LF Gain", 0.0, -12.0, 12.0),
            lf_hz: hz_param("LF Freq", 80.0, 30.0, 300.0),
            lmf_db: db_param("LMF Gain", 0.0, -12.0, 12.0),
            lmf_hz: hz_param("LMF Freq", 500.0, 150.0, 2000.0),
            lmf_q: q_param("LMF Q", 1.0),
            hmf_db: db_param("HMF Gain", 0.0, -12.0, 12.0),
            hmf_hz: hz_param("HMF Freq", 3000.0, 1000.0, 8000.0),
            hmf_q: q_param("HMF Q", 1.0),
            hf_db: db_param("HF Gain", 0.0, -12.0, 12.0),
            hf_hz: hz_param("HF Freq", 10000.0, 3000.0, 16000.0),

            glue_on: BoolParam::new("Glue", true),
            g_thr: db_param("Glue Threshold", 10.0, -20.0, 20.0),
            g_ratio: stop_param("Glue Ratio", 0, &["2:1", "4:1", "10:1"]),
            g_att: stop_param("Glue Attack", 4, &["0.1 ms", "0.3 ms", "1 ms", "3 ms", "10 ms", "30 ms"]),
            g_rel: stop_param("Glue Release", 1, &["0.1 s", "0.3 s", "0.6 s", "1.2 s"]),
            g_auto: BoolParam::new("Glue Auto Release", false),
            g_makeup: db_param("Glue Makeup", 0.0, 0.0, 20.0),
            g_mix: pct_param("Glue Mix", 1.0, 1.0),
            g_schp: hz_param("Glue Sidechain HPF", 20.0, 20.0, 300.0).with_value_to_string(Arc::new(|v| if v <= 20.5 { "Off".to_string() } else { format!("{v:.0}") }))
                .with_string_to_value(Arc::new(|t| {
                    let t = t.trim().trim_end_matches("Hz").trim();
                    if t.eq_ignore_ascii_case("off") { Some(20.0) } else { t.parse::<f32>().ok() }
                })),

            tape_on: BoolParam::new("Tape", true),
            t_drive: db_param("Tape Drive", 0.0, 0.0, 18.0),
            t_tone: hz_param("Tape Tone", 16000.0, 3000.0, 20000.0),
            t_bump: db_param("Tape Bump", 0.0, 0.0, 4.0),
            t_mix: pct_param("Tape Mix", 1.0, 1.0),
            vint_on: BoolParam::new("Vintage", false),
            vint_mode: EnumParam::new("Vintage Mode", VintageVoice::Console),
            vint_drive: db_param("Vintage Drive", 0.0, 0.0, 18.0),
            vint_mix: pct_param("Vintage Mix", 1.0, 1.0),

            width: pct_param("Width", 1.0, 2.0),
            bm_on: BoolParam::new("Mono Bass", true),
            bm_hz: hz_param("Mono Bass Freq", 120.0, 40.0, 300.0),

            lim_on: BoolParam::new("Limiter", true),
            l_push: db_param("Limiter Push", 0.0, 0.0, 18.0),
            l_ceil: db_param("Ceiling", -1.0, -12.0, 0.0),
            l_rel: ms_param("Limiter Release", 120.0, 10.0, 1000.0),
        }
    }
}

pub struct GrassMaster {
    params: Arc<GrassParams>,
    chain: Chain,
    meters: Arc<SharedMeters>,
    /// Local screenshots only: feed a test signal (env GRASS_TEST_TONE=1). Never compiled into the CLAP.
    #[cfg(feature = "standalone")]
    demo_pos: Option<u64>,
}

impl Default for GrassMaster {
    fn default() -> Self {
        let meters = SharedMeters::new();
        Self {
            params: Arc::new(GrassParams::default()),
            chain: Chain::new(48000.0, meters.clone()),
            meters,
            #[cfg(feature = "standalone")]
            demo_pos: std::env::var("GRASS_TEST_TONE").ok().map(|_| 0),
        }
    }
}

impl GrassMaster {
    /// Read the (smoothed) parameters for the next `steps` samples.
    fn settings(&self, steps: u32) -> ChainSettings {
        let p = &self.params;
        let f = |x: &FloatParam| x.smoothed.next_step(steps) as f64;
        ChainSettings {
            input: InputSettings { trim_db: f(&p.trim), hpf_on: p.hpf_on.value(), hpf_hz: f(&p.hpf_hz) },
            eq: EqSettings {
                enabled: p.eq_on.value(),
                lf_db: f(&p.lf_db),
                lf_hz: f(&p.lf_hz),
                lmf_db: f(&p.lmf_db),
                lmf_hz: f(&p.lmf_hz),
                lmf_q: f(&p.lmf_q),
                hmf_db: f(&p.hmf_db),
                hmf_hz: f(&p.hmf_hz),
                hmf_q: f(&p.hmf_q),
                hf_db: f(&p.hf_db),
                hf_hz: f(&p.hf_hz),
            },
            glue: GlueSettings {
                enabled: p.glue_on.value(),
                threshold_db: f(&p.g_thr),
                ratio: grama_dsp::glue::RATIOS[stop(&p.g_ratio, 2)],
                attack_ms: grama_dsp::glue::ATTACKS_MS[stop(&p.g_att, 5)],
                release_ms: grama_dsp::glue::RELEASES_MS[stop(&p.g_rel, 3)],
                auto_release: p.g_auto.value(),
                makeup_db: f(&p.g_makeup),
                mix: f(&p.g_mix),
                sc_hpf_hz: f(&p.g_schp),
            },
            tape: TapeSettings {
                enabled: p.tape_on.value(),
                drive_db: f(&p.t_drive),
                tone_hz: f(&p.t_tone),
                bump_db: f(&p.t_bump),
                mix: f(&p.t_mix),
            },
            vintage: VintageSettings {
                enabled: p.vint_on.value(),
                mode: p.vint_mode.value().into(),
                drive_db: f(&p.vint_drive),
                mix: f(&p.vint_mix),
            },
            stereo: StereoSettings { width: f(&p.width), bass_mono_on: p.bm_on.value(), bass_mono_hz: f(&p.bm_hz) },
            limiter: LimiterSettings {
                enabled: p.lim_on.value(),
                push_db: f(&p.l_push),
                ceiling_db: f(&p.l_ceil),
                release_ms: f(&p.l_rel),
            },
        }
    }
}

impl Plugin for GrassMaster {
    const NAME: &'static str = "Grass Master";
    const VENDOR: &'static str = "Softgrama";
    const URL: &'static str = "https://softgrama.com";
    const EMAIL: &'static str = "rafael@softgrama.com";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];
    const MIDI_INPUT: MidiConfig = MidiConfig::None;
    const MIDI_OUTPUT: MidiConfig = MidiConfig::None;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        editor::create(self.params.clone(), self.meters.clone())
    }

    fn initialize(
        &mut self,
        _layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl InitContext<Self>,
    ) -> bool {
        self.chain = Chain::new(buffer_config.sample_rate as f64, self.meters.clone());
        context.set_latency_samples(self.chain.latency_samples() as u32);
        true
    }

    fn reset(&mut self) {
        self.chain.reset();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let n = buffer.samples();
        let ch = buffer.as_slice();
        if ch.len() < 2 {
            return ProcessStatus::Normal;
        }
        let (a, b) = ch.split_at_mut(1);
        let (l, r) = (&mut a[0], &mut b[0]);
        #[cfg(feature = "standalone")]
        if let Some(pos) = self.demo_pos.as_mut() {
            for k in 0..n {
                let t = (*pos + k as u64) as f32 / 48000.0;
                let env = 0.55 + 0.45 * (2.0 * std::f32::consts::PI * 0.8 * t).sin();
                let tau = 2.0 * std::f32::consts::PI;
                let x = (0.5 * (tau * 110.0 * t).sin() + 0.3 * (tau * 440.0 * t).sin() + 0.15 * (tau * 2100.0 * t).sin()) * env * 0.9;
                l[k] = x;
                r[k] = 0.5 * x + 0.5 * (0.5 * (tau * 110.0 * t).sin() + 0.3 * (tau * 523.0 * t).sin() + 0.15 * (tau * 1700.0 * t).sin()) * env * 0.9;
            }
            *pos += n as u64;
        }
        let mut i = 0;
        while i < n {
            let end = (i + BLOCK).min(n);
            let s = self.settings((end - i) as u32);
            self.chain.set(&s);
            for k in i..end {
                let (ol, or) = self.chain.process(l[k] as f64, r[k] as f64);
                l[k] = ol as f32;
                r[k] = or as f32;
            }
            i = end;
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for GrassMaster {
    const CLAP_ID: &'static str = "com.softgrama.grass-master";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Classic mastering chain: EQ, glue compressor, tape, stereo, limiter and meters");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Mastering,
        ClapFeature::Equalizer,
        ClapFeature::Compressor,
        ClapFeature::Limiter,
    ];
}

nih_export_clap!(GrassMaster);
