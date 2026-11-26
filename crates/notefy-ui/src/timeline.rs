//! Scrolling real-time piano-roll note timeline canvas and pure coordinate/state math.

use egui::{Align2, CornerRadius, FontId, Id, Pos2, Rect, Sense, Stroke, StrokeKind};
use notefy_dsp::{midi_to_label, NoteEvent};

use crate::{theme, NotefyViewState, VisualizerSnapshot};

pub(crate) fn sanitize_window_sec(window_sec: f32) -> f32 {
    if window_sec.is_finite() && window_sec > 0.0 {
        window_sec
    } else {
        theme::DEFAULT_WINDOW_SEC
    }
}

fn sanitize_range(lo: f32, hi: f32) -> (f32, f32) {
    if !lo.is_finite() || !hi.is_finite() || hi <= lo {
        return theme::DEFAULT_VIEW_RANGE;
    }
    let span = (hi - lo).clamp(
        theme::MIN_VISIBLE_SEMITONES,
        theme::MIDI_MAX - theme::MIDI_MIN,
    );
    let lo = lo.clamp(theme::MIDI_MIN, theme::MIDI_MAX - span);
    (lo, lo + span)
}

pub(crate) fn row_height(lo: f32, hi: f32, rect: Rect) -> f32 {
    let (lo, hi) = sanitize_range(lo, hi);
    if rect.height() <= 0.0 {
        return 0.0;
    }
    rect.height() / ((hi - lo) + 1.0)
}

/// Map audio timestamp `t` (seconds) to canvas X; `t == now` maps exactly to `rect.right()`.
pub(crate) fn time_to_x(t: f64, now: f64, window_sec: f32, rect: Rect) -> f32 {
    if !t.is_finite() || !now.is_finite() || rect.width() <= 0.0 {
        return rect.left();
    }
    let w = sanitize_window_sec(window_sec) as f64;
    let x = rect.right() as f64 - ((now - t) / w) * rect.width() as f64;
    x as f32
}

/// Map MIDI pitch to canvas Y; `hi` is the top row, `lo` is the bottom row, centered on integer MIDI.
pub(crate) fn midi_to_y(midi: f32, lo: f32, hi: f32, rect: Rect) -> f32 {
    let (lo, hi) = sanitize_range(lo, hi);
    if !midi.is_finite() || rect.height() <= 0.0 {
        return rect.center().y;
    }
    let rows = (hi - lo) + 1.0;
    let t = (midi - (lo - 0.5)) / rows;
    rect.bottom() - t * rect.height()
}

/// Return the contiguous chronological subslice overlapping `[now - window_sec, now]` in O(log N).
pub(crate) fn visible_events(ev: &[NoteEvent], now: f64, window_sec: f32) -> &[NoteEvent] {
    if ev.is_empty() || !now.is_finite() {
        return &[];
    }
    let t_min = now - sanitize_window_sec(window_sec) as f64;
    let end_idx = ev.partition_point(|e| e.start_sec.is_finite() && e.start_sec <= now);
    let start_idx = ev[..end_idx].partition_point(|e| {
        if e.is_active {
            false
        } else if e.end_sec.is_finite() {
            e.end_sec.max(e.start_sec) < t_min
        } else {
            true
        }
    });
    &ev[start_idx..end_idx]
}

/// Smoothly frame the vertical MIDI range around visible events (min 24 semitones, ±2 pad, clamped A0..C8).
pub(crate) fn auto_frame(
    current: (f32, f32),
    events: &[NoteEvent],
    now: f64,
    window_sec: f32,
    dt: f32,
) -> (f32, f32) {
    let (cur_lo, cur_hi) = sanitize_range(current.0, current.1);
    let vis = visible_events(events, now, window_sec);
    if vis.is_empty() || !now.is_finite() {
        return (cur_lo, cur_hi);
    }

    let t_min = now - sanitize_window_sec(window_sec) as f64;
    let mut min_m = f32::INFINITY;
    let mut max_m = f32::NEG_INFINITY;
    for e in vis {
        if !e.start_sec.is_finite() || (!e.is_active && !e.end_sec.is_finite()) {
            continue;
        }
        let eff_end = if e.is_active {
            now
        } else {
            e.end_sec.max(e.start_sec)
        };
        if e.start_sec > now || eff_end < t_min {
            continue;
        }
        let m = (e.midi as f32).clamp(theme::MIDI_MIN, theme::MIDI_MAX);
        min_m = min_m.min(m);
        max_m = max_m.max(m);
    }

    if !min_m.is_finite() {
        return (cur_lo, cur_hi);
    }

    let mut t_lo = min_m - theme::AUTO_FRAME_PAD;
    let mut t_hi = max_m + theme::AUTO_FRAME_PAD;
    if t_hi - t_lo < theme::MIN_VISIBLE_SEMITONES {
        let mid = 0.5 * (t_lo + t_hi);
        t_lo = mid - 0.5 * theme::MIN_VISIBLE_SEMITONES;
        t_hi = mid + 0.5 * theme::MIN_VISIBLE_SEMITONES;
    }
    if t_lo < theme::MIDI_MIN {
        let shift = theme::MIDI_MIN - t_lo;
        t_lo = theme::MIDI_MIN;
        t_hi = (t_hi + shift).min(theme::MIDI_MAX);
    }
    if t_hi > theme::MIDI_MAX {
        let shift = t_hi - theme::MIDI_MAX;
        t_hi = theme::MIDI_MAX;
        t_lo = (t_lo - shift).max(theme::MIDI_MIN);
    }

    let dt = if dt.is_finite() && dt > 0.0 { dt } else { 0.0 };
    let alpha = 1.0 - (-dt / theme::AUTO_FRAME_TAU).exp();
    let lo = (cur_lo + (t_lo - cur_lo) * alpha).clamp(theme::MIDI_MIN, theme::MIDI_MAX);
    let hi = (cur_hi + (t_hi - cur_hi) * alpha).clamp(theme::MIDI_MIN, theme::MIDI_MAX);
    sanitize_range(lo, hi)
}

/// Shift vertical range by mouse-wheel scroll pixels, clamping within A0..C8 while keeping span.
pub(crate) fn apply_vertical_scroll(view: (f32, f32), scroll_y: f32) -> (f32, f32) {
    let (lo, hi) = sanitize_range(view.0, view.1);
    if !scroll_y.is_finite() {
        return (lo, hi);
    }
    let delta = scroll_y / theme::SCROLL_PX_PER_SEMITONE;
    let span = hi - lo;
    let new_lo = (lo + delta).clamp(theme::MIDI_MIN, theme::MIDI_MAX - span);
    (new_lo, new_lo + span)
}

/// Shared geometry for both painting and hit-testing a single `NoteEvent` block.
fn event_rect(
    ev: &NoteEvent,
    now: f64,
    window_sec: f32,
    lo: f32,
    hi: f32,
    rect: Rect,
) -> Option<Rect> {
    if !now.is_finite() || !ev.start_sec.is_finite() || rect.width() <= 0.0 || rect.height() <= 0.0
    {
        return None;
    }
    if !ev.is_active && !ev.end_sec.is_finite() {
        return None;
    }
    let w = sanitize_window_sec(window_sec);
    let t_min = now - w as f64;
    let eff_end = if ev.is_active {
        now
    } else {
        ev.end_sec.max(ev.start_sec)
    };
    if ev.start_sec > now || eff_end < t_min {
        return None;
    }

    let mut x0 = time_to_x(ev.start_sec, now, w, rect).clamp(rect.left(), rect.right());
    let mut x1 = time_to_x(eff_end, now, w, rect).clamp(rect.left(), rect.right());
    if x1 - x0 < theme::MIN_BLOCK_WIDTH {
        if ev.is_active {
            x1 = rect.right();
            x0 = (x1 - theme::MIN_BLOCK_WIDTH).max(rect.left());
        } else {
            x1 = (x0 + theme::MIN_BLOCK_WIDTH).min(rect.right());
            if x1 - x0 < theme::MIN_BLOCK_WIDTH {
                x0 = (x1 - theme::MIN_BLOCK_WIDTH).max(rect.left());
            }
        }
    }

    let y_center = midi_to_y(ev.midi as f32, lo, hi, rect);
    let half_h = (0.5 * row_height(lo, hi, rect) * theme::BLOCK_HEIGHT_FRAC).max(1.0);
    let block = Rect::from_min_max(
        Pos2::new(x0, y_center - half_h),
        Pos2::new(x1, y_center + half_h),
    );
    block.intersects(rect).then_some(block)
}

/// Return index of the topmost event block under `pos`, or `None` over empty space.
pub(crate) fn hit_test(
    events: &[NoteEvent],
    pos: Pos2,
    now: f64,
    window_sec: f32,
    lo: f32,
    hi: f32,
    rect: Rect,
) -> Option<usize> {
    if !rect.contains(pos) || !pos.x.is_finite() || !pos.y.is_finite() {
        return None;
    }
    for (i, ev) in events.iter().enumerate().rev() {
        if let Some(block) = event_rect(ev, now, window_sec, lo, hi, rect) {
            if block.contains(pos) {
                return Some(i);
            }
        }
    }
    None
}

fn is_black_key(midi: i32) -> bool {
    matches!(midi.rem_euclid(12), 1 | 3 | 6 | 8 | 10)
}

/// Render the scrolling piano-roll timeline (gutter + grid + blocks + playhead + hover tooltip).
pub(crate) fn show(
    ui: &mut egui::Ui,
    snapshot: &VisualizerSnapshot<'_>,
    state: &mut NotefyViewState,
    render_now: f64,
    dt: f32,
) {
    let avail = ui.available_size();
    if avail.x <= 0.0 || avail.y <= 0.0 {
        return;
    }

    let (full_rect, response) = ui.allocate_exact_size(avail, Sense::click());
    if full_rect.width() <= theme::GUTTER_WIDTH + 1.0 || full_rect.height() <= 1.0 {
        return;
    }

    let gutter_rect = Rect::from_min_size(
        full_rect.min,
        egui::vec2(theme::GUTTER_WIDTH, full_rect.height()),
    );
    let canvas_rect = Rect::from_min_max(
        Pos2::new(gutter_rect.right(), full_rect.top()),
        full_rect.max,
    );

    let window_sec = sanitize_window_sec(snapshot.window_sec);

    // Interaction: mouse wheel overrides auto-framing; double-click restores it.
    if response.double_clicked() {
        state.manual_view = false;
    }
    if response.hovered() {
        let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll_y.is_finite() && scroll_y.abs() > 0.0 {
            state.view = apply_vertical_scroll(state.view, scroll_y);
            state.manual_view = true;
        }
    }

    if !state.manual_view {
        state.view = auto_frame(state.view, snapshot.events, render_now, window_sec, dt);
    }

    let (lo, hi) = sanitize_range(state.view.0, state.view.1);
    let row_h = row_height(lo, hi, canvas_rect);

    let gutter_painter = ui.painter_at(gutter_rect);
    let painter = ui.painter_at(canvas_rect);

    gutter_painter.rect_filled(gutter_rect, CornerRadius::ZERO, theme::PANEL_BG);
    painter.rect_filled(canvas_rect, CornerRadius::ZERO, theme::BG);

    // Semitone rows, black-key shading, horizontal grid, and pitch-axis gutter labels
    let min_midi = (lo.floor() as i32).clamp(theme::MIDI_MIN as i32, theme::MIDI_MAX as i32);
    let max_midi = (hi.ceil() as i32).clamp(theme::MIDI_MIN as i32, theme::MIDI_MAX as i32);
    let show_all_labels = row_h >= 11.0;

    for midi in min_midi..=max_midi {
        let y_top = midi_to_y(midi as f32 + 0.5, lo, hi, canvas_rect);
        let y_bot = midi_to_y(midi as f32 - 0.5, lo, hi, canvas_rect);
        let y_mid = midi_to_y(midi as f32, lo, hi, canvas_rect);

        if is_black_key(midi) {
            let row_rect = Rect::from_min_max(
                Pos2::new(canvas_rect.left(), y_top),
                Pos2::new(canvas_rect.right(), y_bot),
            );
            painter.rect_filled(row_rect, CornerRadius::ZERO, theme::BLACK_KEY_ROW);
        }

        let is_c = midi.rem_euclid(12) == 0;
        let line_stroke = if is_c {
            Stroke::new(1.5_f32, theme::OCTAVE_LINE)
        } else {
            Stroke::new(1.0_f32, theme::GRID)
        };
        painter.line_segment(
            [
                Pos2::new(canvas_rect.left(), y_bot),
                Pos2::new(canvas_rect.right(), y_bot),
            ],
            line_stroke,
        );

        if is_c || show_all_labels {
            let label = midi_to_label(midi as u8, snapshot.accidental_style);
            let font_size = if is_c { 11.5 } else { 10.0 };
            let color = if is_c { theme::TEXT } else { theme::TEXT_MUTED };
            gutter_painter.text(
                Pos2::new(gutter_rect.right() - 6.0, y_mid),
                Align2::RIGHT_CENTER,
                label,
                FontId::monospace(font_size),
                color,
            );
        }
    }

    // Gutter separator line
    gutter_painter.line_segment(
        [
            Pos2::new(gutter_rect.right() - 0.5, gutter_rect.top()),
            Pos2::new(gutter_rect.right() - 0.5, gutter_rect.bottom()),
        ],
        Stroke::new(1.0_f32, theme::OCTAVE_LINE),
    );

    // Subtle vertical time grid lines every 1 or 2 seconds
    if render_now.is_finite() {
        let step = if window_sec > 15.0 { 2.0 } else { 1.0 };
        let t_min = render_now - window_sec as f64;
        let first_tick = (t_min / step).ceil() * step;
        let mut t = first_tick;
        let tick_stroke = Stroke::new(1.0_f32, theme::GRID.gamma_multiply(0.55));
        let mut guard = 0;
        while t < render_now && guard < 64 {
            let x = time_to_x(t, render_now, window_sec, canvas_rect);
            painter.line_segment(
                [
                    Pos2::new(x, canvas_rect.top()),
                    Pos2::new(x, canvas_rect.bottom()),
                ],
                tick_stroke,
            );
            t += step;
            guard += 1;
        }
    }

    // Visible note blocks
    let vis = visible_events(snapshot.events, render_now, window_sec);
    let block_rounding = CornerRadius::same(theme::BLOCK_ROUNDING);

    for ev in vis {
        let Some(block) = event_rect(ev, render_now, window_sec, lo, hi, canvas_rect) else {
            continue;
        };
        let fill = if ev.is_active {
            theme::ACTIVE_NOTE
        } else {
            theme::pitch_class_color(ev.midi)
        };
        painter.rect_filled(block, block_rounding, fill);

        if ev.is_active {
            painter.rect_stroke(
                block,
                block_rounding,
                Stroke::new(1.5_f32, theme::TEXT),
                StrokeKind::Inside,
            );
        }

        if block.width() >= theme::MIN_LABEL_WIDTH && block.height() >= 9.0 {
            let label = midi_to_label(ev.midi, snapshot.accidental_style);
            let font_size = (block.height() * 0.68).clamp(9.0, 13.0);
            let clipped = painter.with_clip_rect(block.intersect(canvas_rect));
            clipped.text(
                Pos2::new(block.left() + 4.0, block.center().y),
                Align2::LEFT_CENTER,
                label,
                FontId::monospace(font_size),
                theme::BLOCK_LABEL_TEXT,
            );
        }
    }

    // Playhead at right edge
    painter.line_segment(
        [
            Pos2::new(canvas_rect.right() - 1.0, canvas_rect.top()),
            Pos2::new(canvas_rect.right() - 1.0, canvas_rect.bottom()),
        ],
        Stroke::new(2.0_f32, theme::ACCENT),
    );

    // Hover tooltip inspection
    if response.hovered() {
        if let Some(pos) = ui.input(|i| i.pointer.hover_pos()) {
            if let Some(idx) = hit_test(vis, pos, render_now, window_sec, lo, hi, canvas_rect) {
                let ev = &vis[idx];
                let eff_end = if ev.is_active {
                    render_now
                } else {
                    ev.end_sec.max(ev.start_sec)
                };
                let rel_start = ev.start_sec - render_now;
                let rel_end = eff_end - render_now;
                let dur_ms = ((eff_end - ev.start_sec).max(0.0) * 1000.0).round() as u64;
                let cents = if ev.avg_cents.is_finite() {
                    ev.avg_cents
                } else {
                    0.0
                };
                let conf_pct = if ev.confidence.is_finite() {
                    ev.confidence.clamp(0.0, 1.0) * 100.0
                } else {
                    0.0
                };
                let label = midi_to_label(ev.midi, snapshot.accidental_style);

                egui::show_tooltip_at_pointer(
                    ui.ctx(),
                    ui.layer_id(),
                    Id::new("notefy_note_tooltip"),
                    |ui| {
                        ui.strong(label);
                        ui.label(format!("{rel_start:.2} s -> {rel_end:.2} s ({dur_ms} ms)"));
                        ui.label(format!("Cents: {cents:+.1} c | Conf: {conf_pct:.0}%"));
                    },
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_event(id: u64, midi: u8, start_sec: f64, end_sec: f64, is_active: bool) -> NoteEvent {
        NoteEvent {
            id,
            midi,
            start_sec,
            end_sec,
            avg_cents: 0.0,
            confidence: 0.9,
            is_active,
        }
    }

    fn test_rect() -> Rect {
        Rect::from_min_size(Pos2::new(48.0, 120.0), egui::vec2(800.0, 400.0))
    }

    #[test]
    fn time_to_x_right_edge_is_now() {
        let r = test_rect();
        assert_eq!(time_to_x(10.0, 10.0, 10.0, r), r.right());
        assert!((time_to_x(0.0, 10.0, 10.0, r) - r.left()).abs() < 1e-4);
        assert!((time_to_x(5.0, 10.0, 10.0, r) - r.center().x).abs() < 1e-4);
        // Invalid window falls back to default 10s without NaN
        assert_eq!(time_to_x(10.0, 10.0, -5.0, r), r.right());
        assert!(time_to_x(f64::NAN, 10.0, 10.0, r).is_finite());
    }

    #[test]
    fn midi_to_y_orientation_and_rows() {
        let r = test_rect();
        let lo = 48.0;
        let hi = 72.0;
        let y_hi = midi_to_y(hi, lo, hi, r);
        let y_lo = midi_to_y(lo, lo, hi, r);
        let y_mid = midi_to_y(60.0, lo, hi, r);
        let rh = row_height(lo, hi, r);

        assert!(
            y_hi < y_mid && y_mid < y_lo,
            "higher pitch must have smaller Y"
        );
        assert!((y_hi - (r.top() + 0.5 * rh)).abs() < 1e-3);
        assert!((y_lo - (r.bottom() - 0.5 * rh)).abs() < 1e-3);
        assert!(((midi_to_y(60.0, lo, hi, r) - midi_to_y(61.0, lo, hi, r)) - rh).abs() < 1e-3);
    }

    #[test]
    fn visible_events_excludes_old_and_future() {
        let events = [
            mk_event(1, 40, 0.0, 1.5, false),   // old (ended before t_min=2.0)
            mk_event(2, 43, 1.5, 3.0, false),   // overlaps left edge
            mk_event(3, 45, 5.0, 6.0, false),   // inside window
            mk_event(4, 48, 12.5, 13.0, false), // future (starts after now=12.0)
        ];
        let vis = visible_events(&events, 12.0, 10.0);
        let ids: Vec<u64> = vis.iter().map(|e| e.id).collect();
        assert_eq!(ids, vec![2, 3]);

        // Active note starting before t_min still extends into the window
        let active_long = [mk_event(10, 50, 0.0, 0.0, true)];
        assert_eq!(visible_events(&active_long, 20.0, 10.0).len(), 1);
    }

    #[test]
    fn auto_frame_bass_to_treble_converges() {
        // Start framed around E2 (MIDI 40), then play E5 (MIDI 76) alongside E2
        let mut range = (28.0_f32, 52.0_f32);
        let events = [
            mk_event(1, 40, 2.0, 4.0, false),
            mk_event(2, 76, 8.0, 10.0, true),
        ];
        // Target should cover [40-2, 76+2] = [38, 78]
        for _ in 0..60 {
            range = auto_frame(range, &events, 10.0, 10.0, 1.0 / 60.0);
            assert!(range.1 - range.0 >= theme::MIN_VISIBLE_SEMITONES - 1e-4);
        }
        assert!((range.0 - 38.0).abs() < 0.5, "lo={}", range.0);
        assert!((range.1 - 78.0).abs() < 0.5, "hi={}", range.1);
        assert!(range.0 <= 40.0 && range.1 >= 76.0);
    }

    #[test]
    fn auto_frame_min_span_24_and_clamped_a0_c8() {
        // Extreme low note A0 (21)
        let low_ev = [mk_event(1, 21, 9.0, 10.0, true)];
        let mut range = theme::DEFAULT_VIEW_RANGE;
        for _ in 0..120 {
            range = auto_frame(range, &low_ev, 10.0, 10.0, 1.0 / 60.0);
        }
        assert!(range.0 >= theme::MIDI_MIN - 1e-4);
        assert!(range.1 <= theme::MIDI_MAX + 1e-4);
        assert!(range.1 - range.0 >= theme::MIN_VISIBLE_SEMITONES - 1e-4);
        assert!((range.0 - 21.0).abs() < 0.1 && (range.1 - 45.0).abs() < 0.1);

        // Extreme high note C8 (108)
        let high_ev = [mk_event(2, 108, 9.0, 10.0, true)];
        for _ in 0..120 {
            range = auto_frame(range, &high_ev, 10.0, 10.0, 1.0 / 60.0);
        }
        assert!(range.0 >= theme::MIDI_MIN - 1e-4);
        assert!(range.1 <= theme::MIDI_MAX + 1e-4);
        assert!(range.1 - range.0 >= theme::MIN_VISIBLE_SEMITONES - 1e-4);
        assert!((range.0 - 84.0).abs() < 0.1 && (range.1 - 108.0).abs() < 0.1);
    }

    #[test]
    fn hit_test_picks_correct_event() {
        let r = test_rect();
        let lo = 48.0;
        let hi = 72.0;
        let now = 10.0;
        let w = 10.0;
        // Three overlapping-in-time, different-pitch events
        let events = [
            mk_event(1, 55, 4.0, 8.0, false),
            mk_event(2, 60, 4.0, 8.0, false),
            mk_event(3, 65, 4.0, 8.0, false),
        ];

        let pos_second = Pos2::new(time_to_x(6.0, now, w, r), midi_to_y(60.0, lo, hi, r));
        assert_eq!(hit_test(&events, pos_second, now, w, lo, hi, r), Some(1));

        // Empty time space
        let pos_empty = Pos2::new(time_to_x(1.0, now, w, r), midi_to_y(60.0, lo, hi, r));
        assert_eq!(hit_test(&events, pos_empty, now, w, lo, hi, r), None);
    }

    #[test]
    fn manual_scroll_clamps_to_a0_c8() {
        let up = apply_vertical_scroll((90.0, 114.0), 10_000.0);
        assert_eq!(up, (84.0, 108.0));
        let down = apply_vertical_scroll((30.0, 54.0), -10_000.0);
        assert_eq!(down, (21.0, 45.0));
    }

    #[test]
    fn tiny_event_has_min_2px_width() {
        let r = test_rect();
        let tiny = mk_event(1, 60, 5.0, 5.005, false); // 5 ms -> ~0.4 px raw
        let block = event_rect(&tiny, 10.0, 10.0, 48.0, 72.0, r).expect("visible");
        assert!(block.width() >= theme::MIN_BLOCK_WIDTH - 1e-4);
    }
}
