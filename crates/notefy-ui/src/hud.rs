//! Live current-note HUD, cents tuning meter, signal indicator, and view controls.

use egui::{
    Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind,
};
use notefy_dsp::{midi_to_label, AccidentalStyle, MAX_VOICES};

use crate::{theme, UiActions, VisualizerSnapshot};

/// Fixed strip reserved at the top of the HUD center column for chord pills, so the tuning bar
/// never jumps vertically as the active voice count changes.
const PILLS_STRIP_HEIGHT: f32 = 22.0;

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
    pub clear: Rect,
    pub accidental: Rect,
    /// Confidence meter track / fill; `NOTHING` when the meter is disabled.
    pub conf_bar: Rect,
    pub conf_fill: Rect,
    /// Chord badge strip; `NOTHING` when 0 or 1 note is active.
    pub pills: Rect,
    /// Cents tuning track; `NOTHING` when the center column is too small.
    pub tuning_bar: Rect,
}

#[cfg(test)]
impl Default for HudButtonRects {
    fn default() -> Self {
        Self {
            clear: Rect::NOTHING,
            accidental: Rect::NOTHING,
            conf_bar: Rect::NOTHING,
            conf_fill: Rect::NOTHING,
            pills: Rect::NOTHING,
            tuning_bar: Rect::NOTHING,
        }
    }
}

#[cfg(test)]
pub(crate) struct HudOutput {
    pub actions: UiActions,
    pub rects: HudButtonRects,
}

/// Render the top HUD strip. Clear and `#`/`b` set one-frame `UiActions`.
#[cfg(not(test))]
pub(crate) fn show(
    ui: &mut egui::Ui,
    snapshot: &VisualizerSnapshot<'_>,
    show_confidence_meter: bool,
) -> UiActions {
    show_inner(ui, snapshot, show_confidence_meter).0
}

#[cfg(test)]
pub(crate) fn show_with_rects(
    ui: &mut egui::Ui,
    snapshot: &VisualizerSnapshot<'_>,
    show_confidence_meter: bool,
) -> HudOutput {
    let (actions, rects) = show_inner(ui, snapshot, show_confidence_meter);
    HudOutput {
        actions,
        rects: rects.into(),
    }
}

fn show_inner(
    ui: &mut egui::Ui,
    snapshot: &VisualizerSnapshot<'_>,
    show_confidence_meter: bool,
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
    // (Clear + #/b = 76 px), so it gets priority over the tuning bar.
    let controls_w = 96.0_f32.min(inner.width());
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
    // Always reserve the badge strip so the tuning bar and confidence meter keep a constant
    // vertical position as chord pills appear and disappear.
    let split = (center_rect.top() + PILLS_STRIP_HEIGHT).min(center_rect.bottom());
    let bar_rect_area = Rect::from_min_max(Pos2::new(center_rect.left(), split), center_rect.max);
    let pills_rect = if snapshot.active_notes.len() > 1 {
        Rect::from_min_max(center_rect.min, Pos2::new(center_rect.right(), split))
    } else {
        Rect::NOTHING
    };
    let conf = paint_tuning_bar(&painter, bar_rect_area, snapshot, show_confidence_meter);
    let mut rects = draw_right_controls(ui, right_rect, snapshot, &mut actions);
    rects[4] = paint_note_pills(&painter, pills_rect, snapshot);
    // The button scope re-advances the parent cursor to its own min_rect; keep the full HUD band
    // so the timeline below can never paint over the confidence meter.
    ui.advance_cursor_after_rect(hud_rect);
    if let Some((bar_rect, conf)) = conf {
        rects[5] = bar_rect;
        if let Some((conf_bar, conf_fill)) = conf {
            rects[2] = conf_bar;
            rects[3] = conf_fill;
        }
    }

    (actions, rects)
}

/// Compact rounded badges for every sounding note; returns the painted strip.
fn paint_note_pills(
    painter: &egui::Painter,
    rect: Rect,
    snapshot: &VisualizerSnapshot<'_>,
) -> Rect {
    const PAD_X: f32 = 6.0;
    const PAD_Y: f32 = 2.0;
    const GAP: f32 = 4.0;
    if rect.width() <= 0.0 || rect.height() < 2.0 * PAD_Y {
        return Rect::NOTHING;
    }
    let font = FontId::monospace(11.0);
    let mut cursor_x = rect.left();
    let mut pills = Rect::NOTHING;
    for note in snapshot.active_notes.iter().take(MAX_VOICES) {
        let galley = painter.layout_no_wrap(
            midi_to_label(note.midi, snapshot.accidental_style),
            font.clone(),
            theme::TEXT,
        );
        let pill = Rect::from_min_size(
            Pos2::new(cursor_x, rect.top() + PAD_Y),
            egui::vec2(
                galley.size().x + 2.0 * PAD_X,
                (galley.size().y + 2.0 * PAD_Y).min(rect.height() - PAD_Y),
            ),
        );
        if pill.right() > rect.right() {
            break; // never overflow the HUD band
        }
        painter.rect_filled(pill, CornerRadius::same(4), theme::BG);
        painter.rect_stroke(
            pill,
            CornerRadius::same(4),
            Stroke::new(1.0_f32, theme::ACTIVE_NOTE),
            StrokeKind::Inside,
        );
        painter.galley(
            Pos2::new(pill.left() + PAD_X, pill.center().y - galley.size().y * 0.5),
            galley,
            theme::TEXT,
        );
        pills = pills.union(pill);
        cursor_x = pill.right() + GAP;
    }
    pills
}

fn paint_note_readout(painter: &egui::Painter, rect: Rect, snapshot: &VisualizerSnapshot<'_>) {
    // Fall back to the lowest sounding note when no primary note is supplied.
    let primary = snapshot
        .active_note
        .or_else(|| snapshot.active_notes.first().copied());
    let (note_text, note_color, cents_text, cents_color) = match primary {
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

    let hz_text = match (primary, snapshot.current_pitch) {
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

/// Paint the cents tuning bar. Returns the bar `Rect` plus the confidence meter
/// `(track, fill)` when the meter is enabled and there is room for it.
fn paint_tuning_bar(
    painter: &egui::Painter,
    rect: Rect,
    snapshot: &VisualizerSnapshot<'_>,
    show_confidence_meter: bool,
) -> Option<(Rect, Option<(Rect, Rect)>)> {
    if rect.width() < 40.0 || rect.height() < 24.0 {
        return None;
    }
    let primary = snapshot
        .active_note
        .or_else(|| snapshot.active_notes.first().copied());

    // Track, scale labels, then the optional confidence meter are one centered stack, so the
    // meter stays inside the HUD band instead of being pushed past the bottom edge.
    let bar_h = 18.0_f32.min(rect.height() * 0.32);
    const LABEL_GAP: f32 = 6.0;
    const LABEL_H: f32 = 14.0;
    const CONF_TEXT_H: f32 = 13.0;
    const CONF_BAR_H: f32 = 6.0;
    let stack_h = if show_confidence_meter {
        bar_h + LABEL_GAP + LABEL_H + CONF_TEXT_H + CONF_BAR_H
    } else {
        bar_h
    };
    let stack_top = (rect.center().y - stack_h * 0.5)
        .max(rect.top())
        .min((rect.bottom() - stack_h).max(rect.top()));
    let bar_rect = Rect::from_min_size(
        Pos2::new(rect.left(), stack_top),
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
    if let Some(note) = primary {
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
    let label_y = bar_rect.bottom() + LABEL_GAP;
    if label_y + LABEL_H <= rect.bottom() {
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

    if !show_confidence_meter {
        return Some((bar_rect, None));
    }

    // Compact confidence meter directly beneath the scale labels.
    let conf = match snapshot.current_pitch {
        Some(p) if p.confidence.is_finite() => p.confidence.clamp(0.0, 1.0),
        _ => 0.0,
    };
    let meter_top = label_y + LABEL_H;
    if meter_top + CONF_TEXT_H + CONF_BAR_H > rect.bottom() {
        // Shrunken HUD: no room for the meter; hide it rather than clip it.
        return Some((bar_rect, None));
    }
    let font = FontId::monospace(10.0);
    painter.text(
        Pos2::new(rect.left(), meter_top),
        Align2::LEFT_TOP,
        "CONF",
        font.clone(),
        theme::TEXT_MUTED,
    );
    painter.text(
        Pos2::new(rect.right(), meter_top),
        Align2::RIGHT_TOP,
        format!("{:.0}%", conf * 100.0),
        font,
        theme::TEXT_MUTED,
    );
    let conf_bar = Rect::from_min_size(
        Pos2::new(rect.left(), meter_top + CONF_TEXT_H),
        egui::vec2(rect.width(), CONF_BAR_H),
    );
    painter.rect_filled(conf_bar, CornerRadius::same(2), theme::BG);
    let conf_fill = Rect::from_min_size(
        conf_bar.min,
        egui::vec2(conf_bar.width() * conf, conf_bar.height()),
    );
    if conf > 0.0 {
        painter.rect_filled(conf_fill, CornerRadius::same(2), theme::ACCENT);
    }
    // Border on top of the fill, so the empty track is still visible at 0% confidence.
    painter.rect_stroke(
        conf_bar,
        CornerRadius::same(2),
        Stroke::new(1.0_f32, theme::GRID),
        StrokeKind::Inside,
    );
    Some((bar_rect, Some((conf_bar, conf_fill))))
}

fn draw_right_controls(
    ui: &mut egui::Ui,
    rect: Rect,
    snapshot: &VisualizerSnapshot<'_>,
    actions: &mut UiActions,
) -> [Rect; 6] {
    let mut rects = [Rect::NOTHING; 6];
    if rect.width() < 40.0 || rect.height() < 24.0 {
        return rects;
    }

    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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
            rects[1] = acc_resp.rect;

            let clear_resp = ui.add_sized([48.0, 26.0], egui::Button::new("Clear"));
            if clear_resp.clicked() {
                actions.clear_history = true;
            }
            rects[0] = clear_resp.rect;
        });
    });

    rects
}

#[cfg(test)]
impl From<[Rect; 6]> for HudButtonRects {
    fn from(r: [Rect; 6]) -> Self {
        Self {
            clear: r[0],
            accidental: r[1],
            conf_bar: r[2],
            conf_fill: r[3],
            pills: r[4],
            tuning_bar: r[5],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notefy_dsp::{NoteInfo, PitchEstimate};

    fn snapshot(active_notes: &[NoteInfo]) -> VisualizerSnapshot<'_> {
        VisualizerSnapshot {
            current_pitch: Some(PitchEstimate {
                frequency_hz: 440.0,
                confidence: 0.8,
                rms_db: -18.0,
                is_voiced: true,
                timestamp_samples: 0,
            }),
            active_note: active_notes.first().copied(),
            active_notes,
            events: &[],
            now_sec: 1.0,
            sample_rate: 48_000.0,
            accidental_style: AccidentalStyle::Sharps,
            window_sec: 10.0,
        }
    }

    /// Render one HUD frame in a headless context and return its rects.
    fn render_frame(
        snapshot: &VisualizerSnapshot<'_>,
        size: egui::Vec2,
        show_confidence_meter: bool,
    ) -> HudButtonRects {
        let ctx = egui::Context::default();
        let mut rects = None;
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    rects = Some(show_with_rects(ui, snapshot, show_confidence_meter).rects);
                });
        });
        rects.expect("frame ran")
    }

    fn note(midi: u8, name: &'static str, octave: i8, cents: f32) -> NoteInfo {
        NoteInfo {
            midi,
            name,
            octave,
            cents,
        }
    }

    #[test]
    fn tuning_bar_and_conf_meter_do_not_shift_across_voice_counts() {
        let one = [note(60, "C", 4, 2.0)];
        let three = [
            note(48, "C", 3, -3.0),
            note(64, "E", 4, 1.0),
            note(67, "G", 4, 4.0),
        ];
        for (w, h) in [(900.0, 520.0), (480.0, 300.0)] {
            for show_conf in [false, true] {
                let size = egui::vec2(w, h);
                let silent = render_frame(&snapshot(&[]), size, show_conf);
                let single = render_frame(&snapshot(&one), size, show_conf);
                let chord = render_frame(&snapshot(&three), size, show_conf);

                for other in [&single, &chord] {
                    assert!(silent.tuning_bar.width() > 0.0);
                    assert!(
                        (silent.tuning_bar.top() - other.tuning_bar.top()).abs() < 0.01,
                        "{w}x{h} tuning bar top moved: {:?} vs {:?}",
                        silent.tuning_bar,
                        other.tuning_bar
                    );
                    assert!(
                        (silent.tuning_bar.bottom() - other.tuning_bar.bottom()).abs() < 0.01,
                        "{w}x{h} tuning bar bottom moved: {:?} vs {:?}",
                        silent.tuning_bar,
                        other.tuning_bar
                    );
                    if show_conf {
                        assert!(silent.conf_bar.width() > 0.0);
                        assert!(
                            (silent.conf_bar.top() - other.conf_bar.top()).abs() < 0.01,
                            "{w}x{h} conf meter top moved"
                        );
                        assert!(
                            (silent.conf_bar.bottom() - other.conf_bar.bottom()).abs() < 0.01,
                            "{w}x{h} conf meter bottom moved"
                        );
                    } else {
                        assert_eq!(other.conf_bar, Rect::NOTHING);
                    }
                }
                if !show_conf {
                    assert_eq!(silent.conf_bar, Rect::NOTHING);
                }

                assert_eq!(silent.pills, Rect::NOTHING);
                assert_eq!(single.pills, Rect::NOTHING);
                assert!(chord.pills.width() > 0.0, "{w}x{h}: chord pills missing");
                assert!(
                    chord.pills.bottom() <= chord.tuning_bar.top(),
                    "{w}x{h}: pills {:?} overlap tuning bar {:?}",
                    chord.pills,
                    chord.tuning_bar
                );
            }
        }
    }

    #[test]
    fn shrunken_hud_height_does_not_panic() {
        let three = [
            note(48, "C", 3, 0.0),
            note(64, "E", 4, 0.0),
            note(67, "G", 4, 0.0),
        ];
        for h in [0.0, 16.0, 30.0] {
            let rects = render_frame(&snapshot(&three), egui::vec2(900.0, h), true);
            assert_eq!(rects.tuning_bar, Rect::NOTHING, "height {h}");
        }
    }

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
