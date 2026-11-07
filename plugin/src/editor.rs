//! Grass Master editor, phase 2: vintage look. Hand drawn knobs, LCD readouts, LED ladders and VU
//! needles. The editor only reads the lock free meter bridge, so it costs nothing on the audio thread.
use crate::GrassParams;
use grama_dsp::SharedMeters;
use nih_plug::prelude::*;
use nih_plug_egui::{
    create_egui_editor,
    egui::{self, vec2, Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind},
    EguiState,
};
use std::f32::consts::PI;
use std::sync::Arc;

pub const WIDTH: u32 = 960;
pub const HEIGHT: u32 = 680;

pub fn default_state() -> Arc<EguiState> {
    EguiState::from_size(WIDTH, HEIGHT)
}

const BG: Color32 = Color32::from_rgb(24, 22, 20);
const PANEL: Color32 = Color32::from_rgb(38, 34, 30);
const PANEL_EDGE: Color32 = Color32::from_rgb(74, 66, 56);
const CREAM: Color32 = Color32::from_rgb(232, 220, 190);
const DIM: Color32 = Color32::from_rgb(150, 140, 120);
const AMBER: Color32 = Color32::from_rgb(230, 170, 60);
const RED: Color32 = Color32::from_rgb(214, 62, 48);
const GREEN: Color32 = Color32::from_rgb(120, 200, 100);
const TRACK: Color32 = Color32::from_rgb(72, 66, 58);
const LCD_BG: Color32 = Color32::from_rgb(14, 20, 14);
const LCD_FG: Color32 = Color32::from_rgb(168, 232, 120);

const CELL_W: f32 = 66.0;
const CELL_H: f32 = 96.0;
const PAD: f32 = 8.0;
const TITLE_H: f32 = 22.0;
const GAP: f32 = 8.0;

const A0: f32 = 0.75 * PI;
const A1: f32 = 2.25 * PI;

fn dimmed(c: Color32, dim: bool) -> Color32 {
    if dim {
        c.gamma_multiply(0.35)
    } else {
        c
    }
}

fn db_text(v: f32) -> String {
    if v <= -119.0 {
        "-inf".to_string()
    } else {
        format!("{v:.1}")
    }
}

fn arc_points(c: Pos2, r: f32, a0: f32, a1: f32) -> Vec<Pos2> {
    let n = (((a1 - a0).abs() / 0.08) as usize).max(2);
    (0..=n)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / n as f32;
            c + vec2(a.cos(), a.sin()) * r
        })
        .collect()
}

/// A panel with a title bar. It only paints.
fn panel(ui: &egui::Ui, rect: Rect, title: &str) {
    let p = ui.painter();
    p.rect_filled(rect, 6.0, PANEL);
    p.rect_stroke(rect, 6.0, Stroke::new(1.0, PANEL_EDGE), StrokeKind::Inside);
    p.text(rect.min + vec2(10.0, 11.0), Align2::LEFT_CENTER, title, FontId::proportional(12.0), AMBER);
    p.line_segment(
        [rect.min + vec2(8.0, TITLE_H), Pos2::new(rect.max.x - 8.0, rect.min.y + TITLE_H)],
        Stroke::new(1.0, PANEL_EDGE),
    );
}

fn cell(panel: Rect, col: usize, row: usize) -> Rect {
    let x = panel.min.x + PAD + col as f32 * CELL_W;
    let y = panel.min.y + TITLE_H + 4.0 + row as f32 * CELL_H;
    Rect::from_min_size(Pos2::new(x, y), vec2(CELL_W, CELL_H))
}

fn knob<P: Param>(ui: &egui::Ui, setter: &ParamSetter, p: &P, label: &str, cell: Rect, bipolar: bool, dim: bool) {
    let id = ui.id().with(("knob", p.name()));
    let resp = ui.interact(cell, id, Sense::click_and_drag());
    let fine = ui.input(|i| i.modifiers.shift);
    let cur = p.unmodulated_normalized_value();
    if resp.drag_started() {
        setter.begin_set_parameter(p);
    }
    let steps = p.step_count().filter(|n| *n > 0);
    if resp.dragged() {
        let dy = -resp.drag_delta().y;
        if let Some(n) = steps {
            // Switch style knob: 24 px of drag per position, remainder kept between frames.
            let key = id.with("acc");
            let mut acc = ui.memory_mut(|m| *m.data.get_temp_mut_or_default::<f32>(key)) + dy / 24.0;
            let whole = acc.trunc();
            acc -= whole;
            ui.memory_mut(|m| m.data.insert_temp(key, acc));
            if whole != 0.0 {
                setter.set_parameter_normalized(p, (cur + whole / n as f32).clamp(0.0, 1.0));
            }
        } else {
            let n = (cur + dy * if fine { 0.0008 } else { 0.0055 }).clamp(0.0, 1.0);
            setter.set_parameter_normalized(p, n);
        }
    }
    if resp.drag_stopped() {
        setter.end_set_parameter(p);
    }
    if resp.double_clicked() {
        setter.begin_set_parameter(p);
        setter.set_parameter_normalized(p, p.default_normalized_value());
        setter.end_set_parameter(p);
    }
    if resp.hovered() {
        let sc = ui.input(|i| i.raw_scroll_delta.y);
        if sc != 0.0 {
            let step = match steps {
                Some(n) => 1.0 / n as f32,
                None => if fine { 0.004 } else { 0.02 },
            };
            setter.begin_set_parameter(p);
            setter.set_parameter_normalized(p, (cur + sc.signum() * step).clamp(0.0, 1.0));
            setter.end_set_parameter(p);
        }
    }

    let n = p.unmodulated_normalized_value();
    let hot = resp.hovered() || resp.dragged();
    let painter = ui.painter();
    let c = Pos2::new(cell.center().x, cell.min.y + 34.0);
    let amber = dimmed(if hot { Color32::from_rgb(250, 195, 90) } else { AMBER }, dim);

    for i in 0..=10 {
        let a = A0 + (A1 - A0) * i as f32 / 10.0;
        let d = vec2(a.cos(), a.sin());
        painter.line_segment([c + d * 29.0, c + d * 32.0], Stroke::new(1.0, dimmed(DIM, dim)));
    }
    painter.add(Shape::line(arc_points(c, 25.0, A0, A1), Stroke::new(3.0, TRACK)));
    let va = A0 + (A1 - A0) * n;
    let (s, e) = if bipolar {
        let m = A0 + (A1 - A0) * 0.5;
        if va >= m {
            (m, va)
        } else {
            (va, m)
        }
    } else {
        (A0, va)
    };
    if (e - s).abs() > 0.01 {
        painter.add(Shape::line(arc_points(c, 25.0, s, e), Stroke::new(3.0, amber)));
    }
    painter.circle_filled(c + vec2(0.0, 1.5), 21.0, Color32::from_black_alpha(90));
    painter.circle_filled(c, 20.0, Color32::from_rgb(50, 46, 41));
    painter.circle_stroke(c, 20.0, Stroke::new(1.5, dimmed(Color32::from_rgb(112, 102, 86), dim)));
    painter.circle_filled(c, 15.0, Color32::from_rgb(78, 71, 62));
    painter.circle_filled(c + vec2(-4.0, -4.0), 6.0, Color32::from_white_alpha(14));
    let d = vec2(va.cos(), va.sin());
    painter.line_segment([c + d * 6.0, c + d * 18.5], Stroke::new(2.6, dimmed(CREAM, dim)));

    painter.text(Pos2::new(c.x, c.y + 43.0), Align2::CENTER_CENTER, label, FontId::proportional(10.5), dimmed(DIM, dim));
    let txt = p.normalized_value_to_string(n, true);
    painter.text(
        Pos2::new(c.x, c.y + 55.0),
        Align2::CENTER_CENTER,
        txt,
        FontId::monospace(10.5),
        dimmed(if hot { Color32::WHITE } else { CREAM }, dim),
    );
}

fn led(ui: &egui::Ui, center: Pos2, on: bool) {
    let p = ui.painter();
    if on {
        p.circle_filled(center, 7.0, AMBER.gamma_multiply(0.18));
        p.circle_filled(center, 4.0, AMBER);
        p.circle_filled(center + vec2(-1.0, -1.0), 1.4, Color32::from_white_alpha(120));
    } else {
        p.circle_filled(center, 4.0, Color32::from_rgb(58, 40, 24));
    }
    p.circle_stroke(center, 4.0, Stroke::new(1.0, Color32::from_rgb(20, 16, 12)));
}

/// Small clickable LED toggle in a panel's title bar.
fn title_toggle(ui: &egui::Ui, setter: &ParamSetter, panel: Rect, width: f32, label: &str, p: &BoolParam) {
    let rect = Rect::from_min_max(
        Pos2::new(panel.max.x - width - 4.0, panel.min.y + 2.0),
        Pos2::new(panel.max.x - 4.0, panel.min.y + TITLE_H - 1.0),
    );
    let resp = ui.interact(rect, ui.id().with(("tt", p.name())), Sense::click());
    if resp.clicked() {
        setter.begin_set_parameter(p);
        setter.set_parameter(p, !p.value());
        setter.end_set_parameter(p);
    }
    led(ui, rect.min + vec2(10.0, 9.5), p.value());
    ui.painter().text(
        rect.min + vec2(20.0, 9.5),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(10.0),
        if resp.hovered() { CREAM } else { DIM },
    );
}

/// A bigger toggle button with an LED, drawn inside a knob cell.
fn button(ui: &egui::Ui, setter: &ParamSetter, cell: Rect, label: &str, p: &BoolParam) {
    let rect = Rect::from_center_size(cell.center() + vec2(0.0, -4.0), vec2(CELL_W - 6.0, 30.0));
    let resp = ui.interact(rect, ui.id().with(("btn", p.name())), Sense::click());
    if resp.clicked() {
        setter.begin_set_parameter(p);
        setter.set_parameter(p, !p.value());
        setter.end_set_parameter(p);
    }
    let pt = ui.painter();
    pt.rect_filled(rect, 4.0, if resp.hovered() { Color32::from_rgb(56, 50, 43) } else { Color32::from_rgb(46, 41, 36) });
    pt.rect_stroke(rect, 4.0, Stroke::new(1.0, PANEL_EDGE), StrokeKind::Inside);
    led(ui, rect.center() + vec2(0.0, -6.0), p.value());
    pt.text(rect.center() + vec2(0.0, 8.0), Align2::CENTER_CENTER, label, FontId::proportional(9.5), DIM);
}

/// VU style gain reduction dial. Needle starts on the left (0 dB) and swings right.
fn vu(ui: &egui::Ui, rect: Rect, title: &str, value: f32, max: f32, key: &str) {
    let sid = ui.id().with(("vu", key));
    let shown = ui.ctx().data_mut(|d| {
        let v = d.get_temp_mut_or_insert_with::<f32>(sid, || 0.0);
        let target = value.clamp(0.0, max);
        let k = if target > *v { 0.45 } else { 0.10 };
        *v += (target - *v) * k;
        *v
    });
    let p = ui.painter().with_clip_rect(rect);
    p.rect_filled(rect, 4.0, Color32::from_rgb(232, 214, 160));
    let h = rect.height();
    let pivot = Pos2::new(rect.center().x, rect.max.y + 0.25 * h);
    let len = 1.15 * h;
    let sweep = 65f32.to_radians();
    let dirv = |v: f32| {
        let a = -sweep + 2.0 * sweep * (v / max);
        vec2(a.sin(), -a.cos())
    };
    let ink = Color32::from_rgb(52, 40, 28);
    let steps = max as i32;
    let pts: Vec<Pos2> = (0..=60).map(|i| pivot + dirv(max * i as f32 / 60.0) * (len * 0.9)).collect();
    p.add(Shape::line(pts, Stroke::new(1.2, ink)));
    for i in 0..=steps {
        let v = i as f32;
        let hot = v >= max * 0.75;
        let col = if hot { Color32::from_rgb(190, 50, 40) } else { ink };
        let major = i % 2 == 0;
        let d = dirv(v);
        let r0 = if major { len * 0.84 } else { len * 0.87 };
        p.line_segment([pivot + d * r0, pivot + d * (len * 0.93)], Stroke::new(if major { 1.6 } else { 1.0 }, col));
        if major {
            p.text(pivot + d * (len * 0.77), Align2::CENTER_CENTER, format!("{i}"), FontId::proportional(10.0), col);
        }
    }
    p.text(rect.min + vec2(8.0, 10.0), Align2::LEFT_CENTER, title, FontId::proportional(10.0), ink);
    p.text(rect.max - vec2(8.0, h - 10.0), Align2::RIGHT_CENTER, format!("-{:.1} dB", value.max(0.0)), FontId::monospace(10.0), ink);
    let tip = pivot + dirv(shown) * (len * 0.98);
    let base = pivot + dirv(shown) * (len * 0.30);
    p.line_segment([base + vec2(1.5, 1.5), tip + vec2(1.5, 1.5)], Stroke::new(2.0, Color32::from_black_alpha(60)));
    p.line_segment([base, tip], Stroke::new(1.8, Color32::from_rgb(40, 18, 12)));
    p.rect_stroke(rect, 4.0, Stroke::new(2.0, Color32::from_rgb(60, 48, 34)), StrokeKind::Inside);
}

/// EQ response curve, 20 Hz to 20 kHz, +-18 dB, computed from the same filters the audio uses.
fn eq_curve(ui: &egui::Ui, rect: Rect, s: &grama_dsp::eq::EqSettings) {
    let p = ui.painter();
    p.rect_filled(rect, 3.0, LCD_BG);
    p.rect_stroke(rect, 3.0, Stroke::new(1.0, Color32::from_rgb(60, 62, 48)), StrokeKind::Inside);
    let x_of = |f: f64| rect.min.x + rect.width() * ((f / 20.0).ln() / (1000.0f64).ln()) as f32;
    let y_of = |db: f64| rect.center().y - rect.height() * 0.5 * (db / 18.0).clamp(-1.0, 1.0) as f32 * 0.92;
    let grid = Stroke::new(1.0, LCD_FG.gamma_multiply(0.12));
    for f in [100.0, 1000.0, 10000.0] {
        p.line_segment([Pos2::new(x_of(f), rect.min.y), Pos2::new(x_of(f), rect.max.y)], grid);
    }
    p.line_segment([Pos2::new(rect.min.x, y_of(0.0)), Pos2::new(rect.max.x, y_of(0.0))], Stroke::new(1.0, LCD_FG.gamma_multiply(0.3)));
    let n = rect.width() as usize;
    let pts: Vec<Pos2> = (0..=n)
        .map(|i| {
            let f = 20.0 * (1000.0f64).powf(i as f64 / n as f64);
            Pos2::new(rect.min.x + i as f32, y_of(grama_dsp::eq::response_db(s, 48000.0, f)))
        })
        .collect();
    p.with_clip_rect(rect).add(Shape::line(pts, Stroke::new(1.6, if s.enabled { LCD_FG } else { LCD_FG.gamma_multiply(0.35) })));
    for (f, t) in [(100.0, "100"), (1000.0, "1k"), (10000.0, "10k")] {
        p.text(Pos2::new(x_of(f) + 2.0, rect.max.y - 7.0), Align2::LEFT_CENTER, t, FontId::proportional(8.0), DIM.gamma_multiply(0.7));
    }
}

fn lcd(ui: &egui::Ui, rect: Rect, label: &str, text: &str, color: Color32) {
    let p = ui.painter();
    p.rect_filled(rect, 3.0, LCD_BG);
    p.rect_stroke(rect, 3.0, Stroke::new(1.0, Color32::from_rgb(60, 62, 48)), StrokeKind::Inside);
    p.text(rect.min + vec2(6.0, 9.0), Align2::LEFT_CENTER, label, FontId::proportional(9.0), LCD_FG.gamma_multiply(0.55));
    p.text(rect.max - vec2(6.0, 17.0), Align2::RIGHT_CENTER, text, FontId::monospace(20.0), color);
}

/// Segmented LED ladder, -60 .. 0 dB in 40 steps.
fn ladder(ui: &egui::Ui, rect: Rect, db: f32, hold: Option<f32>) {
    const N: usize = 40;
    let p = ui.painter();
    let w = rect.width() / N as f32;
    for i in 0..N {
        let lo = -60.0 + i as f32 * 1.5;
        let seg = Rect::from_min_size(Pos2::new(rect.min.x + i as f32 * w, rect.min.y), vec2(w - 1.0, rect.height()));
        let col = if lo >= -3.0 {
            RED
        } else if lo >= -12.0 {
            AMBER
        } else {
            GREEN
        };
        let lit = db >= lo;
        p.rect_filled(seg, 1.0, if lit { col } else { col.gamma_multiply(0.14) });
    }
    if let Some(h) = hold {
        if h > -60.0 {
            let i = (((h + 60.0) / 1.5) as usize).min(N - 1);
            let seg = Rect::from_min_size(Pos2::new(rect.min.x + i as f32 * w, rect.min.y), vec2(w - 1.0, rect.height()));
            p.rect_stroke(seg.expand(1.0), 1.0, Stroke::new(1.2, Color32::WHITE), StrokeKind::Outside);
        }
    }
}

fn correlation_bar(ui: &egui::Ui, rect: Rect, c: f32) {
    let p = ui.painter();
    p.rect_filled(rect, 3.0, LCD_BG);
    p.rect_stroke(rect, 3.0, Stroke::new(1.0, Color32::from_rgb(60, 62, 48)), StrokeKind::Inside);
    let mid = rect.center().x;
    let x = rect.min.x + rect.width() * ((c + 1.0) / 2.0).clamp(0.0, 1.0);
    let col = if c < 0.0 {
        RED
    } else if c < 0.3 {
        AMBER
    } else {
        GREEN
    };
    let fill = Rect::from_min_max(Pos2::new(x.min(mid), rect.min.y + 3.0), Pos2::new(x.max(mid), rect.max.y - 3.0));
    p.rect_filled(fill, 1.0, col.gamma_multiply(0.7));
    p.line_segment([Pos2::new(mid, rect.min.y), Pos2::new(mid, rect.max.y)], Stroke::new(1.0, DIM));
    p.rect_filled(Rect::from_center_size(Pos2::new(x, rect.center().y), vec2(3.0, rect.height() - 2.0)), 1.0, Color32::WHITE);
}

pub fn create(params: Arc<GrassParams>, meters: Arc<SharedMeters>) -> Option<Box<dyn Editor>> {
    create_egui_editor(
        params.editor_state.clone(),
        (),
        |ctx, _| {
            let mut style = (*ctx.style()).clone();
            style.visuals = egui::Visuals::dark();
            style.visuals.panel_fill = BG;
            style.visuals.override_text_color = Some(CREAM);
            ctx.set_style(style);
        },
        move |ctx, setter, _| {
            ctx.request_repaint();
            let p = &params;
            let r = meters.snapshot();
            egui::CentralPanel::default().frame(egui::Frame::NONE.fill(BG)).show(ctx, |ui| {
                let o = ui.max_rect().min;
                let left = o + vec2(10.0, 40.0);

                // header
                let t = ui.painter().text(o + vec2(12.0, 20.0), Align2::LEFT_CENTER, "GRASS MASTER", FontId::proportional(22.0), CREAM);
                ui.painter().text(
                    Pos2::new(t.max.x + 12.0, o.y + 24.0),
                    Align2::LEFT_CENTER,
                    "CLASSIC MASTERING CHAIN",
                    FontId::proportional(10.5),
                    DIM,
                );

                let in_w = CELL_W + 2.0 * PAD;
                let eq_w = 4.0 * CELL_W + 2.0 * PAD;
                let h3 = TITLE_H + 4.0 + 3.0 * CELL_H + PAD;
                let h1 = TITLE_H + 4.0 + CELL_H + PAD;
                let r_input = Rect::from_min_size(left, vec2(in_w, h3));
                let r_eq = Rect::from_min_size(left + vec2(in_w + GAP, 0.0), vec2(eq_w, h3));
                let r_glue = Rect::from_min_size(left + vec2(in_w + eq_w + 2.0 * GAP, 0.0), vec2(eq_w, h3));
                let y2 = left.y + h3 + GAP;
                let r_tape = Rect::from_min_size(Pos2::new(left.x, y2), vec2(eq_w, h1));
                let v_w = 3.0 * CELL_W + 2.0 * PAD;
                let r_vint = Rect::from_min_size(Pos2::new(left.x + eq_w + GAP, y2), vec2(v_w, h1));
                let st_w = 2.0 * CELL_W + 2.0 * PAD;
                let r_stereo = Rect::from_min_size(Pos2::new(left.x + eq_w + v_w + 2.0 * GAP, y2), vec2(st_w, h1));
                let y3 = y2 + h1 + GAP;
                let r_lim = Rect::from_min_size(Pos2::new(left.x, y3), vec2(4.0 * CELL_W + 2.0 * PAD, h1));
                let right_x = left.x + in_w + 2.0 * eq_w + 3.0 * GAP;
                let r_meters = Rect::from_min_max(Pos2::new(right_x, left.y), Pos2::new(o.x + WIDTH as f32 - 10.0, y3 + h1));

                // INPUT
                panel(ui, r_input, "INPUT");
                knob(ui, setter, &p.trim, "TRIM", cell(r_input, 0, 0), true, false);
                knob(ui, setter, &p.hpf_hz, "CUT FREQ", cell(r_input, 0, 1), false, !p.hpf_on.value());
                button(ui, setter, cell(r_input, 0, 2), "BASS CUT", &p.hpf_on);

                // EQ
                panel(ui, r_eq, "EQ  NEVE 1084 STYLE");
                title_toggle(ui, setter, r_eq, 44.0, "ON", &p.eq_on);
                let d = !p.eq_on.value();
                knob(ui, setter, &p.lf_db, "LF GAIN", cell(r_eq, 0, 0), true, d);
                knob(ui, setter, &p.mid_db, "MID GAIN", cell(r_eq, 1, 0), true, d);
                knob(ui, setter, &p.hf_db, "HF GAIN", cell(r_eq, 2, 0), true, d);
                knob(ui, setter, &p.eq_hpf, "HIGH PASS", cell(r_eq, 3, 0), false, d);
                knob(ui, setter, &p.lf_hz, "LF FREQ", cell(r_eq, 0, 1), false, d);
                knob(ui, setter, &p.mid_hz, "MID FREQ", cell(r_eq, 1, 1), false, d);
                knob(ui, setter, &p.hf_hz, "HF FREQ", cell(r_eq, 2, 1), false, d);
                knob(ui, setter, &p.eq_lpf, "LOW PASS", cell(r_eq, 3, 1), false, d);
                button(ui, setter, cell(r_eq, 3, 2), "MID HI Q", &p.mid_hiq);
                let es = grama_dsp::eq::EqSettings {
                    enabled: p.eq_on.value(),
                    lf_db: p.lf_db.value() as f64,
                    lf_hz: grama_dsp::eq::LF_HZ[p.lf_hz.value().clamp(0, 3) as usize],
                    mid_db: p.mid_db.value() as f64,
                    mid_hz: grama_dsp::eq::MID_HZ[p.mid_hz.value().clamp(0, 5) as usize],
                    mid_hiq: p.mid_hiq.value(),
                    hf_db: p.hf_db.value() as f64,
                    hf_hz: grama_dsp::eq::HF_HZ[p.hf_hz.value().clamp(0, 2) as usize],
                    hpf_hz: match p.eq_hpf.value().clamp(0, 4) { 0 => 0.0, i => grama_dsp::eq::HPF_HZ[i as usize - 1] },
                    lpf_hz: match p.eq_lpf.value().clamp(0, 5) { 0 => 0.0, i => grama_dsp::eq::LPF_HZ[i as usize - 1] },
                };
                let cr = Rect::from_min_max(cell(r_eq, 0, 2).min + vec2(0.0, 10.0), cell(r_eq, 2, 2).max - vec2(0.0, 14.0));
                eq_curve(ui, cr, &es);

                // GLUE
                panel(ui, r_glue, "GLUE COMPRESSOR");
                title_toggle(ui, setter, r_glue, 44.0, "ON", &p.glue_on);
                let d = !p.glue_on.value();
                knob(ui, setter, &p.g_thr, "THRESH", cell(r_glue, 0, 0), false, d);
                knob(ui, setter, &p.g_ratio, "RATIO", cell(r_glue, 1, 0), false, d);
                knob(ui, setter, &p.g_att, "ATTACK", cell(r_glue, 2, 0), false, d);
                knob(ui, setter, &p.g_rel, "RELEASE", cell(r_glue, 3, 0), false, d || p.g_auto.value());
                knob(ui, setter, &p.g_makeup, "MAKEUP", cell(r_glue, 0, 1), false, d);
                knob(ui, setter, &p.g_mix, "MIX", cell(r_glue, 1, 1), false, d);
                knob(ui, setter, &p.g_schp, "SC HPF", cell(r_glue, 2, 1), false, d);
                button(ui, setter, cell(r_glue, 3, 1), "AUTO REL", &p.g_auto);
                let vr = Rect::from_min_max(cell(r_glue, 0, 2).min + vec2(0.0, 8.0), cell(r_glue, 3, 2).max - vec2(0.0, 8.0));
                vu(ui, vr, "GLUE GR", r.glue_gr_db, 12.0, "glue");

                // TAPE
                panel(ui, r_tape, "TAPE");
                title_toggle(ui, setter, r_tape, 44.0, "ON", &p.tape_on);
                let d = !p.tape_on.value();
                knob(ui, setter, &p.t_drive, "DRIVE", cell(r_tape, 0, 0), false, d);
                knob(ui, setter, &p.t_speed, "SPEED", cell(r_tape, 1, 0), false, d);
                knob(ui, setter, &p.t_mix, "MIX", cell(r_tape, 2, 0), false, d);

                // ERA CONSOLE (fixed, no controls)
                panel(ui, r_vint, "ERA CONSOLE");
                for (i, line) in ["1970s console path", "transformer + class A", "always on, no controls", "drive it with TRIM"].iter().enumerate() {
                    ui.painter().text(
                        Pos2::new(r_vint.center().x, r_vint.min.y + TITLE_H + 30.0 + i as f32 * 16.0),
                        Align2::CENTER_CENTER,
                        *line,
                        FontId::proportional(10.0),
                        if i == 3 { CREAM } else { DIM },
                    );
                }

                // STEREO
                panel(ui, r_stereo, "STEREO");
                title_toggle(ui, setter, r_stereo, 80.0, "MONO BASS", &p.bm_on);
                knob(ui, setter, &p.width, "WIDTH", cell(r_stereo, 0, 0), true, false);
                knob(ui, setter, &p.bm_hz, "MONO BELOW", cell(r_stereo, 1, 0), false, !p.bm_on.value());

                // LIMITER
                panel(ui, r_lim, "LIMITER");
                title_toggle(ui, setter, r_lim, 44.0, "ON", &p.lim_on);
                let d = !p.lim_on.value();
                knob(ui, setter, &p.l_thr, "THRESHOLD", cell(r_lim, 0, 0), false, d);
                knob(ui, setter, &p.l_ceil, "CEILING", cell(r_lim, 1, 0), false, d);
                knob(ui, setter, &p.l_rel, "RELEASE", cell(r_lim, 2, 0), false, d || p.l_arc.value());
                button(ui, setter, cell(r_lim, 3, 0), "ARC", &p.l_arc);

                ui.painter().text(
                    Pos2::new(r_lim.max.x + 18.0, r_lim.center().y),
                    Align2::LEFT_CENTER,
                    "TRIM > ERA CONSOLE > EQ > GLUE > TAPE > STEREO > LIMITER",
                    FontId::proportional(10.0),
                    DIM.gamma_multiply(0.7),
                );

                // METERS
                panel(ui, r_meters, "METERS");
                let x = r_meters.min.x + 10.0;
                let w = r_meters.width() - 20.0;
                let mut y = r_meters.min.y + TITLE_H + 8.0;
                let rows: [(&str, f32, Option<f32>, String); 3] = [
                    ("L", r.peak_l_db, None, db_text(r.peak_l_db)),
                    ("R", r.peak_r_db, None, db_text(r.peak_r_db)),
                    ("TP", r.true_peak_db, Some(r.true_peak_hold_db), db_text(r.true_peak_hold_db)),
                ];
                for (name, db, hold, txt) in rows {
                    ui.painter().text(Pos2::new(x, y + 8.0), Align2::LEFT_CENTER, name, FontId::monospace(10.5), DIM);
                    ladder(ui, Rect::from_min_size(Pos2::new(x + 22.0, y), vec2(w - 22.0 - 46.0, 16.0)), db, hold);
                    ui.painter().text(Pos2::new(x + w, y + 8.0), Align2::RIGHT_CENTER, txt, FontId::monospace(10.5), CREAM);
                    y += 21.0;
                }
                y += 6.0;
                let bw = (w - 12.0) / 3.0;
                for (i, (lab, v)) in [("INTEGRATED", r.lufs_i), ("SHORT", r.lufs_s), ("MOMENTARY", r.lufs_m)].into_iter().enumerate() {
                    lcd(ui, Rect::from_min_size(Pos2::new(x + i as f32 * (bw + 6.0), y), vec2(bw, 46.0)), lab, &db_text(v), LCD_FG);
                }
                y += 52.0;
                let hw = (w - 6.0) / 2.0;
                let tp_color = if r.true_peak_hold_db > p.l_ceil.value() + 0.05 { RED } else { LCD_FG };
                lcd(ui, Rect::from_min_size(Pos2::new(x, y), vec2(hw, 46.0)), "TRUE PEAK dBTP", &db_text(r.true_peak_hold_db), tp_color);
                lcd(ui, Rect::from_min_size(Pos2::new(x + hw + 6.0, y), vec2(hw, 46.0)), "RMS dB", &db_text(r.rms_db), LCD_FG.gamma_multiply(0.8));
                y += 56.0;
                ui.painter().text(Pos2::new(x, y + 7.0), Align2::LEFT_CENTER, "CORRELATION", FontId::proportional(9.5), DIM);
                ui.painter().text(Pos2::new(x + w, y + 7.0), Align2::RIGHT_CENTER, format!("{:+.2}", r.correlation), FontId::monospace(10.5), CREAM);
                y += 16.0;
                correlation_bar(ui, Rect::from_min_size(Pos2::new(x, y), vec2(w, 14.0)), r.correlation);
                y += 24.0;
                let vu_h = (r_meters.max.y - 40.0 - y).max(90.0);
                vu(ui, Rect::from_min_size(Pos2::new(x, y), vec2(w, vu_h)), "LIMITER GR", r.limiter_gr_db, 12.0, "lim");

                let rb = Rect::from_min_size(Pos2::new(x, r_meters.max.y - 32.0), vec2(w, 22.0));
                let resp = ui.interact(rb, ui.id().with("reset"), Sense::click());
                if resp.clicked() {
                    meters.request_reset();
                }
                ui.painter().rect_filled(rb, 4.0, if resp.hovered() { Color32::from_rgb(56, 50, 43) } else { Color32::from_rgb(46, 41, 36) });
                ui.painter().rect_stroke(rb, 4.0, Stroke::new(1.0, PANEL_EDGE), StrokeKind::Inside);
                ui.painter().text(rb.center(), Align2::CENTER_CENTER, "RESET HOLDS", FontId::proportional(10.0), DIM);

                // footer
                ui.painter().text(
                    Pos2::new(left.x + 2.0, o.y + HEIGHT as f32 - 18.0),
                    Align2::LEFT_CENTER,
                    "Drag: adjust   Shift: fine   Wheel: step   Double click: reset",
                    FontId::proportional(10.0),
                    DIM.gamma_multiply(0.8),
                );
            });
        },
    )
}
