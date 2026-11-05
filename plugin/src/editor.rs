//! Grass Master editor (phase 1: working skeleton). Controls on the left in module order, meters on
//! the right. The editor only reads the lock free meter bridge, so it costs nothing on the audio thread.
use crate::GrassParams;
use grama_dsp::SharedMeters;
use nih_plug::prelude::*;
use nih_plug_egui::{
    create_egui_editor,
    egui::{self, Color32, RichText},
    widgets, EguiState,
};
use std::sync::Arc;

pub const WIDTH: u32 = 960;
pub const HEIGHT: u32 = 540;

pub fn default_state() -> Arc<EguiState> {
    EguiState::from_size(WIDTH, HEIGHT)
}

const CREAM: Color32 = Color32::from_rgb(232, 220, 190);
const DIM: Color32 = Color32::from_rgb(150, 140, 120);
const RED: Color32 = Color32::from_rgb(220, 70, 50);
const AMBER: Color32 = Color32::from_rgb(230, 170, 60);
const GREEN: Color32 = Color32::from_rgb(110, 190, 90);

fn toggle(ui: &mut egui::Ui, setter: &ParamSetter, p: &BoolParam) {
    let mut v = p.value();
    if ui.checkbox(&mut v, RichText::new(p.name()).strong().color(CREAM)).changed() {
        setter.begin_set_parameter(p);
        setter.set_parameter(p, v);
        setter.end_set_parameter(p);
    }
}

fn knob<P: Param>(ui: &mut egui::Ui, setter: &ParamSetter, p: &P, label: &str) {
    ui.label(RichText::new(label).small().color(DIM));
    ui.add(widgets::ParamSlider::for_param(p, setter).with_width(150.0));
}

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(text).strong().size(15.0).color(AMBER));
}

fn db_text(v: f32) -> String {
    if v <= -119.0 {
        "-inf".to_string()
    } else {
        format!("{v:.1}")
    }
}

/// Horizontal bar for a level in dB (-60 .. 0), red above -1.
fn level_bar(ui: &mut egui::Ui, label: &str, db: f32, hold_db: Option<f32>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{label:<4}")).monospace().color(DIM));
        let frac = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
        let color = if db > -1.0 {
            RED
        } else if db > -6.0 {
            AMBER
        } else {
            GREEN
        };
        let text = match hold_db {
            Some(h) => format!("{}  (hold {})", db_text(db), db_text(h)),
            None => db_text(db),
        };
        ui.add(egui::ProgressBar::new(frac).desired_width(150.0).fill(color).text(text));
    });
}

fn gr_bar(ui: &mut egui::Ui, label: &str, gr_db: f32) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{label:<6}")).monospace().color(DIM));
        let frac = (gr_db / 12.0).clamp(0.0, 1.0);
        ui.add(egui::ProgressBar::new(frac).desired_width(130.0).fill(AMBER).text(format!("-{:.1} dB", gr_db.max(0.0))));
    });
}

fn big_number(ui: &mut egui::Ui, label: &str, text: String, color: Color32) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{label:<10}")).monospace().color(DIM));
        ui.label(RichText::new(text).monospace().size(20.0).color(color));
    });
}

pub fn create(params: Arc<GrassParams>, meters: Arc<SharedMeters>) -> Option<Box<dyn Editor>> {
    create_egui_editor(
        params.editor_state.clone(),
        (),
        |ctx, _| {
            let mut style = (*ctx.style()).clone();
            style.visuals = egui::Visuals::dark();
            style.visuals.panel_fill = Color32::from_rgb(28, 26, 24);
            style.visuals.override_text_color = Some(CREAM);
            ctx.set_style(style);
        },
        move |ctx, setter, _| {
            ctx.request_repaint();
            let p = &params;
            let r = meters.snapshot();

            egui::SidePanel::right("meters").exact_width(300.0).show(ctx, |ui| {
                ui.label(RichText::new("GRASS MASTER").strong().size(18.0).color(CREAM));
                ui.separator();
                heading(ui, "LEVEL");
                level_bar(ui, "L", r.peak_l_db, None);
                level_bar(ui, "R", r.peak_r_db, None);
                level_bar(ui, "PEAK", r.peak_hold_db, None);
                level_bar(ui, "TP", r.true_peak_db, Some(r.true_peak_hold_db));
                ui.add_space(6.0);
                heading(ui, "LOUDNESS (LUFS)");
                let tp_color = if r.true_peak_hold_db > p.l_ceil.value() + 0.05 { RED } else { GREEN };
                big_number(ui, "INTEGRATED", db_text(r.lufs_i), CREAM);
                big_number(ui, "SHORT", db_text(r.lufs_s), CREAM);
                big_number(ui, "MOMENTARY", db_text(r.lufs_m), CREAM);
                big_number(ui, "TRUE PEAK", format!("{} dBTP", db_text(r.true_peak_hold_db)), tp_color);
                big_number(ui, "RMS", format!("{} dB", db_text(r.rms_db)), DIM);
                ui.add_space(6.0);
                heading(ui, "STEREO");
                let c = r.correlation;
                let cc = if c < 0.0 { RED } else if c < 0.3 { AMBER } else { GREEN };
                ui.horizontal(|ui| {
                    ui.label(RichText::new("CORRELATION").monospace().color(DIM));
                    ui.add(egui::ProgressBar::new(((c + 1.0) / 2.0).clamp(0.0, 1.0)).desired_width(110.0).fill(cc).text(format!("{c:+.2}")));
                });
                ui.add_space(6.0);
                heading(ui, "GAIN REDUCTION");
                gr_bar(ui, "GLUE", r.glue_gr_db);
                gr_bar(ui, "LIMIT", r.limiter_gr_db);
                ui.add_space(8.0);
                if ui.button("Reset holds").clicked() {
                    meters.request_reset();
                }
            });

            egui::CentralPanel::default().show(ctx, |ui| {
              egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.columns(3, |cols| {
                    // column 1: input and EQ
                    cols[0].vertical(|ui| {
                        heading(ui, "INPUT");
                        knob(ui, setter, &p.trim, "Trim");
                        toggle(ui, setter, &p.hpf_on);
                        knob(ui, setter, &p.hpf_hz, "Bass cut freq");
                        ui.separator();
                        heading(ui, "EQ");
                        toggle(ui, setter, &p.eq_on);
                        knob(ui, setter, &p.lf_db, "Low shelf");
                        knob(ui, setter, &p.lf_hz, "Low freq");
                        knob(ui, setter, &p.lmf_db, "Low mid");
                        knob(ui, setter, &p.lmf_hz, "Low mid freq");
                    });
                    // column 2: EQ rest and glue
                    cols[1].vertical(|ui| {
                        knob(ui, setter, &p.lmf_q, "Low mid Q");
                        knob(ui, setter, &p.hmf_db, "High mid");
                        knob(ui, setter, &p.hmf_hz, "High mid freq");
                        knob(ui, setter, &p.hmf_q, "High mid Q");
                        knob(ui, setter, &p.hf_db, "High shelf");
                        knob(ui, setter, &p.hf_hz, "High freq");
                        ui.separator();
                        heading(ui, "GLUE");
                        toggle(ui, setter, &p.glue_on);
                        knob(ui, setter, &p.g_thr, "Threshold");
                        knob(ui, setter, &p.g_ratio, "Ratio");
                    });
                    // column 3: glue rest, tape, stereo, limiter
                    cols[2].vertical(|ui| {
                        knob(ui, setter, &p.g_att, "Attack");
                        knob(ui, setter, &p.g_rel, "Release");
                        toggle(ui, setter, &p.g_auto);
                        knob(ui, setter, &p.g_makeup, "Makeup");
                        knob(ui, setter, &p.g_mix, "Parallel mix");
                        knob(ui, setter, &p.g_schp, "Sidechain HPF");
                        ui.separator();
                        heading(ui, "TAPE");
                        toggle(ui, setter, &p.tape_on);
                        knob(ui, setter, &p.t_drive, "Drive");
                        knob(ui, setter, &p.t_tone, "Tone");
                        knob(ui, setter, &p.t_bump, "Head bump");
                        knob(ui, setter, &p.t_mix, "Mix");
                        ui.separator();
                        heading(ui, "STEREO");
                        knob(ui, setter, &p.width, "Width");
                        toggle(ui, setter, &p.bm_on);
                        knob(ui, setter, &p.bm_hz, "Mono bass freq");
                        ui.separator();
                        heading(ui, "LIMITER");
                        toggle(ui, setter, &p.lim_on);
                        knob(ui, setter, &p.l_push, "Push");
                        knob(ui, setter, &p.l_ceil, "Ceiling");
                        knob(ui, setter, &p.l_rel, "Release");
                    });
                });
              });
            });
        },
    )
}
