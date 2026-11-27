//! Live current-note HUD, cents tuning meter, signal indicator, and view controls.

use egui::{
    Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind,
};
use notefy_dsp::{midi_to_label, AccidentalStyle};

use crate::{theme, UiActions, VisualizerSnapshot};

/// Map signed cents in `[-50, +50]` to `[0.0, 1.0]` (clamped; NaN maps to center `0.5`).
pub(crate) fn cents_to_frac(cents: f32) -> f32 {
    if cents.is_nan() {
        return 0.5;
    }
    ((cents + 50.0) / 100.0).clamp(0.0, 1.0)
}

fn tuning_color(cents: f32) -> Color32 {
    let abs = if cents.is_finite() {
        cents.abs()
    } else {
        f32::INFINITY
    };
    if abs <= 5.0 {
        theme::TUNE_GREEN
    } else if abs <= 15.0 {
        theme::TUNE_AMBER
    } else {
        theme::TUNE_RED
    }
}

#[cfg(test)]
#[derive(Debug, Clone, Copy)]
pub(crate) struct HudButtonRects {
    pub freeze: Rect,
    pub clear: Rect,
    pub accidental: Rect,
    #[allow(dead_code)] // populated for tests; read by P4B Live-pill tests
    pub live: Rect,
    pub midi: Rect,
    pub open: Rect,
}

#[cfg(test)]
impl Default for HudButtonRects {
    fn default() -> Self {
        Self {
            freeze: Rect::NOTHING,
            clear: Rect::NOTHING,
            accidental: Rect::NOTHING,
            live: Rect::NOTHING,
            midi: Rect::NOTHING,
            open: Rect::NOTHING,
        }
    }
}

#[cfg(test)]
pub(crate) struct HudOutput {
    pub actions: UiActions,
    pub rects: HudButtonRects,
}

/// Render the top HUD strip. Freeze is mutated in-place; Clear and `#`/`b` set one-frame `UiActions`.
#[cfg(not(test))]
pub(crate) fn show(
    ui: &mut egui::Ui,
    snapshot: &VisualizerSnapshot<'_>,
    frozen: &mut bool,
    frozen_now_sec: &mut f64,
    follow_live: &mut bool,
) -> UiActions {
    show_inner(ui, snapshot, frozen, frozen_now_sec, follow_live).0
}

#[cfg(test)]
pub(crate) fn show_with_rects(
    ui: &mut egui::Ui,
    snapshot: &VisualizerSnapshot<'_>,
    frozen: &mut bool,
    frozen_now_sec: &mut f64,
    follow_live: &mut bool,
) -> HudOutput {
    let (actions, rects) = show_inner(ui, snapshot, frozen, frozen_now_sec, follow_live);
    HudOutput {
        actions,
        rects: rects.into(),
    }
}

fn show_inner(
    ui: &mut egui::Ui,
    snapshot: &VisualizerSnapshot<'_>,
    frozen: &mut bool,
    frozen_now_sec: &mut f64,
    follow_live: &mut bool,
) -> (UiActions, [Rect; 6]) {
    let avail = ui.available_size();
    let mut actions = UiActions::default();
    let zero_rects = [Rect::NOTHING; 6];

    if avail.x <= 0.0 || avail.y <= 0.0 {
        return (actions, zero_rects);
    }

    let hud_h = theme::HUD_HEIGHT.min(avail.y);
    let (hud_rect, _) = ui.allocate_exact_size(egui::vec2(avail.x, hud_h), Sense::hover());
    let painter = ui.painter_at(hud_rect);
    painter.rect_filled(hud_rect, CornerRadius::ZERO, theme::PANEL_BG);

    let pad = 12.0;
    let inner = hud_rect.shrink2(egui::vec2(pad, 8.0));
    if inner.width() <= 0.0 || inner.height() <= 0.0 {
        return (actions, zero_rects);
    }

    // Proportions adapt cleanly down to the 480 px minimum width; the button row is fixed-width
    // (Open + MIDI + Freeze + Clear + #/b + Live = 264 px), so it gets priority over the tuning bar.
    let controls_w = 268.0_f32.min(inner.width());
    let left_w = (inner.width() * 0.28)
        .clamp(118.0, 175.0)
        .min((inner.width() - controls_w).max(0.0));
    let right_w = controls_w.min((inner.width() - left_w).max(0.0));
    let center_w = (inner.width() - left_w - right_w - 16.0).max(0.0);

    let left_rect = Rect::from_min_size(inner.min, egui::vec2(left_w, inner.height()));
    let center_rect = Rect::from_min_size(
        Pos2::new(left_rect.right() + 8.0, inner.top()),
        egui::vec2(center_w, inner.height()),
    );
    let right_rect = Rect::from_min_size(
        Pos2::new(inner.right() - right_w, inner.top()),
        egui::vec2(right_w, inner.height()),
    );

    paint_note_readout(&painter, left_rect, snapshot);
    paint_tuning_bar(&painter, center_rect, snapshot);
    let rects = draw_right_controls(
        ui,
        right_rect,
        snapshot,
        frozen,
        frozen_now_sec,
        follow_live,
        &mut actions,
    );

    (actions, rects)
}

fn paint_note_readout(painter: &egui::Painter, rect: Rect, snapshot: &VisualizerSnapshot<'_>) {
    let (note_text, note_color, cents_text, cents_color) = match snapshot.active_note {
        Some(note) => {
            let label = midi_to_label(note.midi, snapshot.accidental_style);
            let safe_cents = if note.cents.is_finite() {
                note.cents.clamp(-50.0, 50.0)
            } else {
                0.0
            };
            let rounded = safe_cents.round();
            let rounded = if rounded == 0.0 { 0.0 } else { rounded };
            let cents_str = format!("{rounded:+.0} c");
            (label, theme::TEXT, cents_str, tuning_color(safe_cents))
        }
        None => (
            "--".to_owned(),
            theme::TEXT_MUTED,
            String::new(),
            theme::TEXT_MUTED,
        ),
    };

    let hz_text = match (snapshot.active_note, snapshot.current_pitch) {
        (Some(_), Some(p)) if p.frequency_hz.is_finite() && p.frequency_hz > 0.0 => {
            format!("{:.1} Hz", p.frequency_hz)
        }
        _ => "-- Hz".to_owned(),
    };

    let note_font_size = (rect.height() * 0.56).clamp(28.0, 62.0);
    let note_pos = Pos2::new(rect.left(), rect.top() + 2.0);
    painter.text(
        note_pos,
        Align2::LEFT_TOP,
        note_text,
        FontId::proportional(note_font_size),
        note_color,
    );

    let sub_y = (rect.bottom() - 2.0).max(rect.top() + note_font_size);
    let hz_galley = painter.layout_no_wrap(hz_text, FontId::monospace(13.0), theme::TEXT_MUTED);
    let hz_w = hz_galley.size().x;
    painter.galley(
        Pos2::new(rect.left(), sub_y - hz_galley.size().y),
        hz_galley,
        theme::TEXT_MUTED,
    );

    if !cents_text.is_empty() {
        painter.text(
            Pos2::new(rect.left() + hz_w + 10.0, sub_y),
            Align2::LEFT_BOTTOM,
            cents_text,
            FontId::monospace(13.0),
            cents_color,
        );
    }
}

fn paint_tuning_bar(painter: &egui::Painter, rect: Rect, snapshot: &VisualizerSnapshot<'_>) {
    if rect.width() < 40.0 || rect.height() < 24.0 {
        return;
    }

    let bar_h = 18.0_f32.min(rect.height() * 0.32);
    let bar_y = rect.center().y - bar_h * 0.5;
    let bar_rect = Rect::from_min_size(
        Pos2::new(rect.left(), bar_y),
        egui::vec2(rect.width(), bar_h),
    );

    // Track background
    painter.rect_filled(bar_rect, CornerRadius::same(4), theme::BG);
    painter.rect_stroke(
        bar_rect,
        CornerRadius::same(4),
        Stroke::new(1.0_f32, theme::GRID),
        StrokeKind::Inside,
    );

    // Subtle in-tune ±5c zone highlight around center
    let z_left = bar_rect.left() + cents_to_frac(-5.0) * bar_rect.width();
    let z_right = bar_rect.left() + cents_to_frac(5.0) * bar_rect.width();
    let zone_rect = Rect::from_min_max(
        Pos2::new(z_left, bar_rect.top() + 1.0),
        Pos2::new(z_right, bar_rect.bottom() - 1.0),
    );
    painter.rect_filled(
        zone_rect,
        CornerRadius::ZERO,
        theme::TUNE_GREEN.gamma_multiply(0.14),
    );

    // Reference ticks at -50, -15, -5, 0, +5, +15, +50
    for &c in &[-15.0_f32, -5.0, 0.0, 5.0, 15.0] {
        let x = bar_rect.left() + cents_to_frac(c) * bar_rect.width();
        let (color, width) = if c == 0.0 {
            (theme::OCTAVE_LINE, 1.5_f32)
        } else {
            (theme::GRID, 1.0_f32)
        };
        painter.line_segment(
            [
                Pos2::new(x, bar_rect.top()),
                Pos2::new(x, bar_rect.bottom()),
            ],
            Stroke::new(width, color),
        );
    }

    // Active tuning needle (hidden when idle)
    if let Some(note) = snapshot.active_note {
        let frac = cents_to_frac(note.cents);
        let needle_x = bar_rect.left() + frac * bar_rect.width();
        let center_x = bar_rect.center().x;
        let color = tuning_color(note.cents);

        let fill_rect = Rect::from_min_max(
            Pos2::new(center_x.min(needle_x), bar_rect.top() + 2.0),
            Pos2::new(center_x.max(needle_x), bar_rect.bottom() - 2.0),
        );
        painter.rect_filled(fill_rect, CornerRadius::same(2), color.gamma_multiply(0.35));

        let needle_rect = Rect::from_center_size(
            Pos2::new(needle_x, bar_rect.center().y),
            egui::vec2(4.0, bar_h + 6.0),
        );
        painter.rect_filled(needle_rect, CornerRadius::same(2), color);
    }

    // Scale labels below the track
    let label_y = bar_rect.bottom() + 6.0;
    if label_y + 10.0 <= rect.bottom() {
        let font = FontId::monospace(10.5);
        painter.text(
            Pos2::new(bar_rect.left(), label_y),
            Align2::LEFT_TOP,
            "-50c",
            font.clone(),
            theme::TEXT_MUTED,
        );
        painter.text(
            Pos2::new(bar_rect.center().x, label_y),
            Align2::CENTER_TOP,
            "0",
            font.clone(),
            theme::TEXT_MUTED,
        );
        painter.text(
            Pos2::new(bar_rect.right(), label_y),
            Align2::RIGHT_TOP,
            "+50c",
            font,
            theme::TEXT_MUTED,
        );
    }
}

fn draw_right_controls(
    ui: &mut egui::Ui,
    rect: Rect,
    snapshot: &VisualizerSnapshot<'_>,
    frozen: &mut bool,
    frozen_now_sec: &mut f64,
    follow_live: &mut bool,
    actions: &mut UiActions,
) -> [Rect; 6] {
    let mut rects = [Rect::NOTHING; 6];
    if rect.width() < 40.0 || rect.height() < 24.0 {
        return rects;
    }

    // Top half: confidence + rms_db level meters
    let meter_area_h = (rect.height() * 0.48).min(46.0);
    let meter_rect = Rect::from_min_size(rect.min, egui::vec2(rect.width(), meter_area_h));
    paint_signal_meters(&ui.painter_at(meter_rect), meter_rect, snapshot);

    // Bottom half: Open, MIDI, Freeze, Clear, #/b, Live buttons
    let btn_top = (meter_rect.bottom() + 8.0)
        .min(rect.bottom() - 26.0)
        .max(rect.top());
    let btn_rect = Rect::from_min_max(Pos2::new(rect.left(), btn_top), rect.max);

    ui.scope_builder(egui::UiBuilder::new().max_rect(btn_rect), |ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Live follow toggle pill (highlighted when follow_live active; snaps back to live when panned back)
            let live_btn = egui::Button::new(RichText::new("Live").color(if *follow_live {
                theme::BLOCK_LABEL_TEXT
            } else {
                theme::TEXT
            }))
            .fill(if *follow_live {
                theme::TUNE_GREEN
            } else {
                ui.visuals().widgets.inactive.bg_fill
            });
            let live_resp = ui
                .add_sized([44.0, 26.0], live_btn)
                .on_hover_text("Follow live edge");
            if live_resp.clicked() {
                *follow_live = !*follow_live;
            }
            rects[3] = live_resp.rect;

            let acc_label = match snapshot.accidental_style {
                AccidentalStyle::Sharps => "#",
                AccidentalStyle::Flats => "b",
            };
            let acc_resp = ui
                .add_sized(
                    [28.0, 26.0],
                    egui::Button::new(RichText::new(acc_label).strong()),
                )
                .on_hover_text("Toggle sharps / flats");
            if acc_resp.clicked() {
                actions.toggle_accidental_style = true;
            }
            rects[2] = acc_resp.rect;

            let clear_resp = ui
                .add_sized([48.0, 26.0], egui::Button::new("Clear"))
                .on_hover_text("Clear completed notes");
            if clear_resp.clicked() {
                actions.clear_history = true;
            }
            rects[1] = clear_resp.rect;

            let freeze_btn = egui::Button::new(RichText::new("Freeze").color(if *frozen {
                theme::BLOCK_LABEL_TEXT
            } else {
                theme::TEXT
            }))
            .fill(if *frozen {
                theme::ACCENT
            } else {
                ui.visuals().widgets.inactive.bg_fill
            });
            let freeze_resp = ui
                .add_sized([54.0, 26.0], freeze_btn)
                .on_hover_text("Freeze timeline scroll");
            if freeze_resp.clicked() {
                *frozen = !*frozen;
                if *frozen {
                    *frozen_now_sec = if snapshot.now_sec.is_finite() {
                        snapshot.now_sec
                    } else {
                        0.0
                    };
                }
            }
            rects[0] = freeze_resp.rect;

            let midi_resp = ui
                .add_enabled(
                    !snapshot.events.is_empty(),
                    egui::Button::new("MIDI").min_size(egui::vec2(44.0, 26.0)),
                )
                .on_hover_text("Export captured notes as a MIDI file");
            if midi_resp.clicked() {
                actions.export_midi = true;
            }
            rects[4] = midi_resp.rect;

            let open_resp = ui
                .add_sized([46.0, 26.0], egui::Button::new("Open"))
                .on_hover_text("Open an audio file");
            if open_resp.clicked() {
                actions.open_audio = true;
            }
            rects[5] = open_resp.rect;
        });
    });

    rects
}

fn paint_signal_meters(painter: &egui::Painter, rect: Rect, snapshot: &VisualizerSnapshot<'_>) {
    let (conf, rms_frac) = match snapshot.current_pitch {
        Some(p) => {
            let c = if p.confidence.is_finite() {
                p.confidence.clamp(0.0, 1.0)
            } else {
                0.0
            };
            let db = if p.rms_db.is_finite() {
                p.rms_db.clamp(-80.0, 0.0)
            } else {
                -80.0
            };
            (c, (db + 80.0) / 80.0)
        }
        None => (0.0, 0.0),
    };

    let label_font = FontId::monospace(10.0);
    let label_y = rect.top();
    painter.text(
        Pos2::new(rect.left(), label_y),
        Align2::LEFT_TOP,
        "CONF",
        label_font.clone(),
        theme::TEXT_MUTED,
    );
    painter.text(
        Pos2::new(rect.right(), label_y),
        Align2::RIGHT_TOP,
        format!("{:.0}%", conf * 100.0),
        label_font,
        theme::TEXT_MUTED,
    );

    // Confidence bar (0..1)
    let conf_rect = Rect::from_min_size(
        Pos2::new(rect.left(), label_y + 14.0),
        egui::vec2(rect.width(), 8.0),
    );
    painter.rect_filled(conf_rect, CornerRadius::same(2), theme::BG);
    if conf > 0.0 {
        let fill = Rect::from_min_size(
            conf_rect.min,
            egui::vec2(conf_rect.width() * conf, conf_rect.height()),
        );
        painter.rect_filled(fill, CornerRadius::same(2), theme::ACCENT);
    }

    // Thin RMS level meter (-80..0 dBFS)
    let rms_rect = Rect::from_min_size(
        Pos2::new(rect.left(), conf_rect.bottom() + 6.0),
        egui::vec2(rect.width(), 4.0),
    );
    if rms_rect.bottom() <= rect.bottom() + 2.0 {
        painter.rect_filled(rms_rect, CornerRadius::same(2), theme::BG);
        if rms_frac > 0.0 {
            let fill = Rect::from_min_size(
                rms_rect.min,
                egui::vec2(rms_rect.width() * rms_frac, rms_rect.height()),
            );
            painter.rect_filled(fill, CornerRadius::same(2), theme::TUNE_GREEN);
        }
    }
}

#[cfg(test)]
impl From<[Rect; 6]> for HudButtonRects {
    fn from(r: [Rect; 6]) -> Self {
        Self {
            freeze: r[0],
            clear: r[1],
            accidental: r[2],
            live: r[3],
            midi: r[4],
            open: r[5],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cents_to_frac_values() {
        assert!((cents_to_frac(-50.0) - 0.0).abs() < 1e-6);
        assert!((cents_to_frac(0.0) - 0.5).abs() < 1e-6);
        assert!((cents_to_frac(50.0) - 1.0).abs() < 1e-6);
        assert!((cents_to_frac(-80.0) - 0.0).abs() < 1e-6);
        assert!((cents_to_frac(80.0) - 1.0).abs() < 1e-6);
        assert!((cents_to_frac(3.0) - 0.53).abs() < 1e-6);
        assert!((cents_to_frac(f32::NAN) - 0.5).abs() < 1e-6);
        assert!((cents_to_frac(f32::NEG_INFINITY) - 0.0).abs() < 1e-6);
        assert!((cents_to_frac(f32::INFINITY) - 1.0).abs() < 1e-6);
    }
}
