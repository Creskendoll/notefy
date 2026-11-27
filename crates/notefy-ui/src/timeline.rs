//! Scrolling real-time piano-roll note timeline canvas and pure coordinate/state math.
//!
//! P4B timeline navigation: growing board + FL Studio Piano Roll shortcuts.
//! Coordinate mapping uses `view_end_sec = view_start_sec + view_span_sec` (not `render_now`),
//! so the viewport can be panned back across `[0.0, total_duration_sec]`.

use egui::{
    Align2, CornerRadius, FontId, Id, PointerButton, Pos2, Rect, Sense, Stroke, StrokeKind,
};
use notefy_dsp::{midi_to_label, NoteEvent, NoteInfo};
use std::time::{Duration, Instant};

use crate::{theme, NotefyViewState, VisualizerSnapshot};

/// How long the clicked note block keeps its highlight border.
const CLICK_HIGHLIGHT: Duration = Duration::from_millis(200);

// ---- span / time sanitizing -------------------------------------------------

/// Clamp horizontal span to `[MIN_WINDOW_SEC, MAX_WINDOW_SEC]`; invalid -> default.
pub(crate) fn clamp_span(span: f32) -> f32 {
    if span.is_finite() {
        span.clamp(theme::MIN_WINDOW_SEC, theme::MAX_WINDOW_SEC)
    } else {
        theme::DEFAULT_WINDOW_SEC
    }
}

fn sanitize_range(lo: f32, hi: f32) -> (f32, f32) {
    if !lo.is_finite() || !hi.is_finite() || hi <= lo {
        return theme::DEFAULT_VIEW_RANGE;
    }
    let span = (hi - lo).clamp(theme::MIN_VISIBLE_SEMITONES, theme::MAX_VISIBLE_SEMITONES);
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

// ---- growing board ----------------------------------------------------------

fn finite_or(v: f64, fallback: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

/// Largest event end across a chronological slice; every active event ends at `render_now`.
pub(crate) fn max_event_end(events: &[NoteEvent], render_now: f64) -> f64 {
    let render_now = finite_or(render_now, 0.0);
    let mut max_end = 0.0_f64;
    for ev in events {
        let end = if ev.is_active {
            render_now
        } else {
            let e = finite_or(ev.end_sec, 0.0);
            let s = finite_or(ev.start_sec, 0.0);
            e.max(s)
        };
        if end > max_end {
            max_end = end;
        }
    }
    max_end.max(0.0)
}

/// `total_duration_sec = max(render_now, max_event_end_sec, view_span_sec)`, always finite & >= span.
pub(crate) fn total_duration_sec(
    render_now: f64,
    max_event_end_sec: f64,
    view_span_sec: f32,
) -> f64 {
    let span = clamp_span(view_span_sec) as f64;
    let render_now = finite_or(render_now, 0.0);
    let max_event_end_sec = finite_or(max_event_end_sec, 0.0);
    render_now.max(max_event_end_sec).max(span).max(0.0)
}

/// `max_start_sec = (total_duration_sec - view_span_sec).max(0)`.
pub(crate) fn max_start_sec(view_span_sec: f32, total_duration_sec: f64) -> f64 {
    let span = clamp_span(view_span_sec) as f64;
    let total = finite_or(total_duration_sec, span);
    (total - span).max(0.0)
}

/// Clamp `view_start_sec` to `[0.0, max_start_sec]`, NaN-safe.
pub(crate) fn clamp_view_start(
    view_start_sec: f64,
    view_span_sec: f32,
    total_duration_sec: f64,
) -> f64 {
    let max_start = max_start_sec(view_span_sec, total_duration_sec);
    finite_or(view_start_sec, 0.0).clamp(0.0, max_start)
}

// ---- coordinate mapping -----------------------------------------------------

/// Map audio timestamp `t` (seconds) to canvas X; `t == view_end` maps to `rect.right()`,
/// `t == view_end - view_span_sec` maps to `rect.left()`.
pub(crate) fn time_to_x(t: f64, view_end_sec: f64, view_span_sec: f32, rect: Rect) -> f32 {
    if !t.is_finite() || !view_end_sec.is_finite() || rect.width() <= 0.0 {
        return rect.left();
    }
    let w = clamp_span(view_span_sec) as f64;
    let x = rect.right() as f64 - ((view_end_sec - t) / w) * rect.width() as f64;
    x as f32
}

/// Inverse of `time_to_x`: `rect.left() -> view_start_sec`, `rect.right() -> view_start + span`.
/// Clamped to `>= 0.0` and NaN-safe.
pub(crate) fn x_to_time(x: f32, view_start_sec: f64, view_span_sec: f32, rect: Rect) -> f64 {
    let start = finite_or(view_start_sec, 0.0).max(0.0);
    if !x.is_finite() || !rect.width().is_finite() || rect.width() <= 0.0 {
        return start;
    }
    let span = clamp_span(view_span_sec) as f64;
    let frac = ((x - rect.left()) / rect.width()).clamp(0.0, 1.0) as f64;
    (start + frac * span).max(0.0)
}

/// Largest horizontal span the board allows: the full recording, at least `MAX_WINDOW_SEC`.
pub(crate) fn max_span_sec(total_duration_sec: f64) -> f32 {
    let total = finite_or(total_duration_sec, theme::MAX_WINDOW_SEC as f64);
    total.max(theme::MAX_WINDOW_SEC as f64) as f32
}

/// Left-anchored follow: keep `view_start_sec` still until the playhead leaves the visible range.
pub(crate) fn apply_follow_playhead(
    state: &mut NotefyViewState,
    playhead_sec: f64,
    view_span_sec: f32,
) {
    if !state.follow_live {
        return;
    }
    let playhead = finite_or(playhead_sec, 0.0);
    let span = clamp_span(view_span_sec) as f64;
    let start = finite_or(state.view_start_sec, 0.0);
    if playhead > start + span {
        state.view_start_sec = (playhead - span).max(0.0);
    } else if playhead < start {
        state.view_start_sec = playhead.max(0.0);
    }
}

/// Auto-Focus camera: follow the playhead and widen the span so long active notes stay framed.
pub(crate) fn apply_auto_focus(
    state: &mut NotefyViewState,
    events: &[NoteEvent],
    playhead_sec: f64,
    dt: f32,
) {
    if !state.auto_focus {
        return;
    }
    state.follow_live = true;
    state.manual_view = false;

    let earliest_active_start = events
        .iter()
        .filter(|e| e.is_active && e.start_sec.is_finite())
        .map(|e| e.start_sec)
        .fold(f64::INFINITY, f64::min);
    if !earliest_active_start.is_finite() {
        return;
    }
    let playhead = finite_or(playhead_sec, 0.0);
    let dt = if dt.is_finite() && dt > 0.0 { dt } else { 0.0 };
    let alpha = 1.0 - (-dt / theme::AUTO_FRAME_TAU).exp();

    let active_span = (playhead - earliest_active_start).max(0.0) as f32;
    if active_span > state.view_span_sec * 0.80 {
        let target_span = clamp_span((active_span / 0.80).max(theme::DEFAULT_WINDOW_SEC));
        state.view_span_sec += (target_span - state.view_span_sec) * alpha;
    }
    // Pan left so a long active note's start stays in view, not just its head.
    if earliest_active_start < state.view_start_sec {
        let target_start = earliest_active_start.max(0.0);
        state.view_start_sec += (target_start - state.view_start_sec) * alpha as f64;
    }
}

/// Clean ruler tick interval so labels stay at least 55 px apart.
fn ruler_tick_step(px_per_sec: f32) -> f64 {
    const STEPS: [f64; 8] = [0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0];
    if !px_per_sec.is_finite() || px_per_sec <= 0.0 {
        return 1.0;
    }
    let min_step = 55.0 / px_per_sec as f64;
    STEPS
        .iter()
        .copied()
        .find(|&s| s >= min_step)
        .unwrap_or(60.0)
}

/// `m:ss`, or `m:ss.d` when ticks are closer than one second.
fn ruler_label(t: f64, step: f64) -> String {
    let t = t.max(0.0);
    let minutes = (t / 60.0).floor() as u64;
    let seconds = t - minutes as f64 * 60.0;
    if step < 1.0 {
        format!("{minutes}:{seconds:04.1}")
    } else {
        format!("{minutes}:{seconds:02.0}")
    }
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

/// Return the contiguous chronological subslice overlapping `[view_end - view_span, view_end]`.
/// `end_sec` is not monotonic with overlapping polyphonic notes, so the lower bound is a linear
/// scan rather than a binary search; the sort key `start_sec` is still chronological.
pub(crate) fn visible_events(
    ev: &[NoteEvent],
    view_end_sec: f64,
    view_span_sec: f32,
) -> &[NoteEvent] {
    if ev.is_empty() || !view_end_sec.is_finite() {
        return &[];
    }
    let t_min = view_end_sec - clamp_span(view_span_sec) as f64;
    let end_idx = ev.partition_point(|e| e.start_sec.is_finite() && e.start_sec <= view_end_sec);
    let start_idx = ev[..end_idx]
        .iter()
        .position(|e| e.is_active || (e.end_sec.is_finite() && e.end_sec.max(e.start_sec) >= t_min))
        .unwrap_or(end_idx);
    &ev[start_idx..end_idx]
}

// ---- pure navigation helpers ------------------------------------------------

/// Horizontal zoom keeping the timestamp at `cursor_frac_x` (0..=1 across canvas) anchored at
/// the same screen X. `factor` < 1 zooms in, > 1 zooms out. Returns `(new_view_start, new_span)`;
/// span clamped `[MIN_WINDOW_SEC, MAX_WINDOW_SEC]`. Caller re-clamps `view_start` to `[0, max_start]`.
pub(crate) fn zoom_horizontal_at(
    view_start_sec: f64,
    view_span_sec: f32,
    cursor_frac_x: f32,
    factor: f32,
) -> (f64, f32) {
    let span = clamp_span(view_span_sec);
    let start = finite_or(view_start_sec, 0.0);
    if !factor.is_finite() || factor <= 0.0 {
        return (start, span);
    }
    let frac = if cursor_frac_x.is_finite() {
        cursor_frac_x.clamp(0.0, 1.0)
    } else {
        0.5
    } as f64;
    let new_span = clamp_span(span * factor);
    let t_cursor = start + frac * span as f64;
    let new_start = t_cursor - frac * new_span as f64;
    (new_start, new_span)
}

/// Vertical zoom keeping the MIDI pitch at `cursor_frac_y` (0..=1 down canvas) anchored at
/// the same screen Y. Span clamped `[MIN_VISIBLE_SEMITONES, MAX_VISIBLE_SEMITONES]`, A0..C8.
pub(crate) fn zoom_vertical_at(view: (f32, f32), cursor_frac_y: f32, factor: f32) -> (f32, f32) {
    let (lo, hi) = sanitize_range(view.0, view.1);
    if !factor.is_finite() || factor <= 0.0 {
        return (lo, hi);
    }
    let span = hi - lo;
    let frac = if cursor_frac_y.is_finite() {
        cursor_frac_y.clamp(0.0, 1.0)
    } else {
        0.5
    };
    let midi_at_cursor = hi - frac * span; // top row = hi
    let new_span =
        (span * factor).clamp(theme::MIN_VISIBLE_SEMITONES, theme::MAX_VISIBLE_SEMITONES);
    let new_hi = midi_at_cursor + frac * new_span;
    let new_lo = new_hi - new_span;
    sanitize_range(new_lo, new_hi)
}

/// Horizontal pan by `delta_sec`, clamped to `[0.0, max_start_sec]`, NaN-safe.
pub(crate) fn pan_horizontal(view_start_sec: f64, delta_sec: f64, max_start_sec: f64) -> f64 {
    let start = finite_or(view_start_sec, 0.0);
    let delta = finite_or(delta_sec, 0.0);
    let max_start = finite_or(max_start_sec, 0.0).max(0.0);
    (start + delta).clamp(0.0, max_start)
}

/// Zoom-to-fit result for `Ctrl + Right-Click`.
pub(crate) struct FitView {
    pub view_start_sec: f64,
    pub view_span_sec: f32,
    pub view: (f32, f32),
}

/// Frame all finite captured notes: `[min_start, max_end]` horizontal with 5% padding (span
/// clamped `[MIN_WINDOW_SEC, MAX_WINDOW_SEC]`); `[min_midi - 2, max_midi + 2]` vertical
/// (`MIN_VISIBLE_SEMITONES` min span, A0..C8). `None` when no finite notes.
pub(crate) fn zoom_to_fit(events: &[NoteEvent]) -> Option<FitView> {
    let mut min_start = f64::INFINITY;
    let mut max_end = f64::NEG_INFINITY;
    let mut min_m = f32::INFINITY;
    let mut max_m = f32::NEG_INFINITY;

    for e in events {
        if !e.start_sec.is_finite() {
            continue;
        }
        let start = e.start_sec;
        let end = if e.end_sec.is_finite() {
            e.end_sec.max(start)
        } else {
            start
        };
        min_start = min_start.min(start);
        max_end = max_end.max(end);
        let m = (e.midi as f32).clamp(theme::MIDI_MIN, theme::MIDI_MAX);
        min_m = min_m.min(m);
        max_m = max_m.max(m);
    }

    if !min_start.is_finite() || !max_end.is_finite() || !min_m.is_finite() {
        return None;
    }

    // Horizontal: [min_start, max_end] with 5% padding.
    let span_time = (max_end - min_start).max(0.0);
    let pad = span_time * 0.05;
    let view_start_sec = (min_start - pad).max(0.0);
    let view_span_sec = clamp_span((span_time + 2.0 * pad) as f32);

    // Vertical: [min_midi - 2, max_midi + 2].
    let pad_m = theme::AUTO_FRAME_PAD;
    let mut lo = min_m - pad_m;
    let mut hi = max_m + pad_m;
    if hi - lo < theme::MIN_VISIBLE_SEMITONES {
        let mid = 0.5 * (lo + hi);
        lo = mid - 0.5 * theme::MIN_VISIBLE_SEMITONES;
        hi = mid + 0.5 * theme::MIN_VISIBLE_SEMITONES;
    }
    let view = sanitize_range(lo, hi);

    Some(FitView {
        view_start_sec,
        view_span_sec,
        view,
    })
}

// ---- input application (pure; called from `show`, unit-testable) ------------

fn reclamp_start(state: &mut NotefyViewState, render_now: f64, max_event_end_sec: f64) {
    let total = total_duration_sec(render_now, max_event_end_sec, state.view_span_sec);
    state.view_start_sec = clamp_view_start(state.view_start_sec, state.view_span_sec, total);
}

/// Apply a horizontal zoom `factor` (< 1 zooms in / fewer seconds, > 1 compresses / more seconds)
/// around `cursor_frac_x`, dropping live-follow and clamping the start to board bounds.
pub(crate) fn apply_horizontal_zoom(
    state: &mut NotefyViewState,
    factor: f32,
    cursor_frac_x: f32,
    render_now: f64,
    max_event_end_sec: f64,
) {
    let (new_start, new_span) = zoom_horizontal_at(
        state.view_start_sec,
        state.view_span_sec,
        cursor_frac_x,
        factor,
    );
    state.view_span_sec = new_span;
    state.view_start_sec = new_start;
    // manual horizontal control drops live-follow so cursor anchoring isn't overridden
    state.follow_live = false;
    state.auto_focus = false;
    reclamp_start(state, render_now, max_event_end_sec);
}

/// Mouse-wheel handling. FL Studio defaults:
/// Ctrl=horizontal zoom@cursor, Alt=vertical zoom@cursor, Shift=horizontal pan, none=vertical scroll.
/// `scroll_y` in points; one notch ~= `theme::SCROLL_PX_PER_SEMITONE`.
pub(crate) fn apply_scroll(
    state: &mut NotefyViewState,
    scroll_y: f32,
    modifiers: egui::Modifiers,
    cursor_frac_x: f32,
    cursor_frac_y: f32,
    render_now: f64,
    max_event_end_sec: f64,
) {
    if !scroll_y.is_finite() || scroll_y == 0.0 {
        return;
    }
    state.auto_focus = false;
    let steps = scroll_y / theme::SCROLL_PX_PER_SEMITONE;
    let zoom_in = scroll_y > 0.0;

    if modifiers.ctrl {
        // base.powf(steps) keeps one notch == one factor application, robust to egui scroll smoothing
        let base = if zoom_in {
            theme::H_ZOOM_IN_FACTOR
        } else {
            theme::H_ZOOM_OUT_FACTOR
        };
        apply_horizontal_zoom(
            state,
            base.powf(steps.abs()),
            cursor_frac_x,
            render_now,
            max_event_end_sec,
        );
    } else if modifiers.alt {
        let base = if zoom_in {
            theme::H_ZOOM_IN_FACTOR
        } else {
            theme::H_ZOOM_OUT_FACTOR
        };
        let factor = base.powf(steps.abs());
        state.view = zoom_vertical_at(state.view, cursor_frac_y, factor);
        state.manual_view = true;
    } else if modifiers.shift {
        let total = total_duration_sec(render_now, max_event_end_sec, state.view_span_sec);
        let max_start = max_start_sec(state.view_span_sec, total);
        let delta = -steps as f64 * theme::H_SCROLL_FRACTION * state.view_span_sec as f64;
        state.view_start_sec = pan_horizontal(state.view_start_sec, delta, max_start);
        state.follow_live = false;
    } else {
        state.view = apply_vertical_scroll(state.view, scroll_y);
        state.manual_view = true;
    }
}

/// Middle-mouse drag: simultaneous 2D pan. `drag_delta` in canvas pixels.
/// Horizontal `-dx / canvas_width * view_span_sec`; vertical `drag_delta.y / row_h`.
pub(crate) fn apply_middle_drag(
    state: &mut NotefyViewState,
    drag_delta: egui::Vec2,
    canvas_width: f32,
    row_h: f32,
    render_now: f64,
    max_event_end_sec: f64,
) {
    if !drag_delta.x.is_finite() || !drag_delta.y.is_finite() {
        return;
    }
    state.auto_focus = false;
    // Horizontal pan (drops live-follow), clamped.
    if canvas_width > 0.0 {
        let total = total_duration_sec(render_now, max_event_end_sec, state.view_span_sec);
        let max_start = max_start_sec(state.view_span_sec, total);
        let dt_sec = -drag_delta.x as f64 / canvas_width as f64 * state.view_span_sec as f64;
        state.view_start_sec = pan_horizontal(state.view_start_sec, dt_sec, max_start);
        state.follow_live = false;
    }
    // Vertical pan (drag_delta.y / row_h is already in semitones; don't re-scale).
    if row_h > 0.0 {
        let (lo, hi) = sanitize_range(state.view.0, state.view.1);
        let span = hi - lo;
        let new_lo = (lo + drag_delta.y / row_h).clamp(theme::MIDI_MIN, theme::MIDI_MAX - span);
        state.view = (new_lo, new_lo + span);
        state.manual_view = true;
    }
}

/// Ctrl + Right-Click zoom-to-fit. Empty/unfittable -> reset to 10 s live view.
pub(crate) fn apply_zoom_to_fit(
    state: &mut NotefyViewState,
    events: &[NoteEvent],
    render_now: f64,
) {
    state.auto_focus = false;
    match zoom_to_fit(events) {
        Some(fit) => {
            state.view_span_sec = fit.view_span_sec;
            state.view_start_sec = fit.view_start_sec;
            state.view = fit.view;
            state.manual_view = true;
            state.follow_live = false;
            let max_ev_end = max_event_end(events, render_now);
            reclamp_start(state, render_now, max_ev_end);
        }
        None => {
            state.view_span_sec = clamp_span(theme::DEFAULT_WINDOW_SEC);
            state.follow_live = true;
        }
    }
}

/// Keyboard navigation (caller checks focus / no active text input).
pub(crate) fn apply_key(
    state: &mut NotefyViewState,
    key: egui::Key,
    modifiers: egui::Modifiers,
    render_now: f64,
    max_event_end_sec: f64,
) {
    match key {
        egui::Key::Home => {
            // jump to start
            state.view_start_sec = 0.0;
            state.follow_live = false;
            state.auto_focus = false;
        }
        egui::Key::End => {
            // snap to live edge
            state.follow_live = true;
        }
        egui::Key::ArrowLeft | egui::Key::ArrowRight => {
            let total = total_duration_sec(render_now, max_event_end_sec, state.view_span_sec);
            let max_start = max_start_sec(state.view_span_sec, total);
            let step = 0.05 * state.view_span_sec as f64;
            let delta = if key == egui::Key::ArrowLeft {
                -step
            } else {
                step
            };
            state.view_start_sec = pan_horizontal(state.view_start_sec, delta, max_start);
            state.follow_live = false;
            state.auto_focus = false;
        }
        egui::Key::Equals | egui::Key::Plus if modifiers.ctrl => {
            horizontal_zoom_center(
                state,
                theme::H_ZOOM_IN_FACTOR,
                render_now,
                max_event_end_sec,
            );
        }
        egui::Key::Minus if modifiers.ctrl => {
            horizontal_zoom_center(
                state,
                theme::H_ZOOM_OUT_FACTOR,
                render_now,
                max_event_end_sec,
            );
        }
        _ => {}
    }
}

fn horizontal_zoom_center(
    state: &mut NotefyViewState,
    factor: f32,
    render_now: f64,
    max_event_end_sec: f64,
) {
    let (new_start, new_span) =
        zoom_horizontal_at(state.view_start_sec, state.view_span_sec, 0.5, factor);
    state.view_span_sec = new_span;
    state.view_start_sec = new_start;
    state.follow_live = false;
    state.auto_focus = false;
    reclamp_start(state, render_now, max_event_end_sec);
}

// ---- scrollbar --------------------------------------------------------------

/// Horizontal scrollbar thumb rect within `track`, representing `[view_start, view_end]` in `[0, total]`.
pub(crate) fn scrollbar_thumb_rect(
    track: Rect,
    view_start_sec: f64,
    view_span_sec: f32,
    total_duration_sec: f64,
) -> Rect {
    let span = clamp_span(view_span_sec);
    let total = if total_duration_sec.is_finite() {
        total_duration_sec.max(span as f64).max(0.0)
    } else {
        span as f64
    };
    let track_w = track.width().max(0.0);
    let min_thumb = 8.0_f32.min(track_w);
    let thumb_w = if total > 0.0 {
        (track_w * (span as f64 / total) as f32).clamp(min_thumb, track_w.max(min_thumb))
    } else {
        track_w
    };
    let max_start = (total - span as f64).max(0.0);
    let pos_frac = if max_start > 0.0 {
        (finite_or(view_start_sec, 0.0) / max_start).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let thumb_x = track.left() + pos_frac * (track_w - thumb_w).max(0.0);
    Rect::from_min_size(
        Pos2::new(thumb_x, track.top()),
        egui::vec2(thumb_w, track.height()),
    )
}

// ---- vertical auto-framing --------------------------------------------------

/// Smoothly frame the vertical MIDI range around visible events (min `AUTO_FRAME_MIN_SEMITONES`, ±2 pad, clamped A0..C8).
pub(crate) fn auto_frame(
    current: (f32, f32),
    events: &[NoteEvent],
    view_end_sec: f64,
    view_span_sec: f32,
    dt: f32,
) -> (f32, f32) {
    let (cur_lo, cur_hi) = sanitize_range(current.0, current.1);
    let view_span_sec = clamp_span(view_span_sec);
    let vis = visible_events(events, view_end_sec, view_span_sec);
    if vis.is_empty() || !view_end_sec.is_finite() {
        return (cur_lo, cur_hi);
    }

    let t_min = view_end_sec - view_span_sec as f64;
    let mut min_m = f32::INFINITY;
    let mut max_m = f32::NEG_INFINITY;
    for e in vis {
        if !e.start_sec.is_finite() || (!e.is_active && !e.end_sec.is_finite()) {
            continue;
        }
        let eff_end = if e.is_active {
            view_end_sec
        } else {
            e.end_sec.max(e.start_sec)
        };
        if e.start_sec > view_end_sec || eff_end < t_min {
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
    if t_hi - t_lo < theme::AUTO_FRAME_MIN_SEMITONES {
        let mid = 0.5 * (t_lo + t_hi);
        t_lo = mid - 0.5 * theme::AUTO_FRAME_MIN_SEMITONES;
        t_hi = mid + 0.5 * theme::AUTO_FRAME_MIN_SEMITONES;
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

// ---- shared geometry for painting & hit-testing a single `NoteEvent` block ---

/// Full-width background row of one semitone, used to highlight the note being recorded.
pub(crate) fn midi_row_rect(midi: u8, lo: f32, hi: f32, rect: Rect) -> Rect {
    Rect::from_min_max(
        Pos2::new(rect.left(), midi_to_y(midi as f32 + 0.5, lo, hi, rect)),
        Pos2::new(rect.right(), midi_to_y(midi as f32 - 0.5, lo, hi, rect)),
    )
}

/// MIDI rows to highlight: every sounding note, or the primary note when `active_notes` is empty.
fn active_row_midis<'a>(
    active_notes: &'a [NoteInfo],
    active_note: Option<NoteInfo>,
) -> impl Iterator<Item = u8> + 'a {
    active_notes.iter().map(|n| n.midi).chain(
        active_note
            .filter(|_| active_notes.is_empty())
            .map(|n| n.midi),
    )
}

/// Fill and edge colors for an active semitone row: seek-bar accent wash.
pub(crate) fn active_row_colors() -> (egui::Color32, egui::Color32) {
    (
        theme::ACCENT.gamma_multiply(0.10),
        theme::ACCENT.gamma_multiply(0.25),
    )
}

/// Subtle background wash plus edge lines over one semitone row.
fn paint_active_row(painter: &egui::Painter, midi: u8, lo: f32, hi: f32, rect: Rect) {
    let row = midi_row_rect(midi, lo, hi, rect);
    let (fill, stroke_color) = active_row_colors();
    painter.rect_filled(row, CornerRadius::ZERO, fill);
    let edge = Stroke::new(1.0_f32, stroke_color);
    painter.line_segment([row.left_top(), row.right_top()], edge);
    painter.line_segment([row.left_bottom(), row.right_bottom()], edge);
}

// ---- off-screen active note indicators --------------------------------------

/// Active notes outside the visible pitch/time window, used for edge badges.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct OffscreenSummary {
    /// Active notes above `hi`, sorted ascending by midi (highest is `.last()`).
    pub above: Vec<u8>,
    /// Active notes below `lo`, sorted ascending by midi (lowest is `.first()`).
    pub below: Vec<u8>,
    /// True if the playhead is strictly left of `view_start_sec`.
    pub left: bool,
    /// True if the playhead is strictly right of `view_end_sec`.
    pub right: bool,
}

#[cfg(test)]
#[derive(Debug, Clone, Copy)]
pub(crate) struct OffscreenIndicatorRects {
    pub above: Rect,
    pub below: Rect,
    pub left: Rect,
    pub right: Rect,
}

#[cfg(test)]
impl Default for OffscreenIndicatorRects {
    fn default() -> Self {
        Self {
            above: Rect::NOTHING,
            below: Rect::NOTHING,
            left: Rect::NOTHING,
            right: Rect::NOTHING,
        }
    }
}

/// Classify sounding notes as above/below the visible MIDI range, and the playhead as
/// left/right of the visible time range. A semitone of slack avoids flicker on the edge rows.
pub(crate) fn compute_offscreen(
    active_notes: &[NoteInfo],
    active_note: Option<NoteInfo>,
    lo: f32,
    hi: f32,
    playhead_sec: f64,
    view_start_sec: f64,
    view_end_sec: f64,
) -> OffscreenSummary {
    let mut midis: Vec<u8> = active_row_midis(active_notes, active_note).collect();
    midis.sort_unstable();
    midis.dedup();

    let mut summary = OffscreenSummary::default();
    for midi in midis {
        if (midi as f32) > hi + 0.5 {
            summary.above.push(midi);
        } else if (midi as f32) < lo - 0.5 {
            summary.below.push(midi);
        }
    }
    if playhead_sec.is_finite() {
        summary.left = playhead_sec < view_start_sec;
        summary.right = playhead_sec > view_end_sec;
    }
    summary
}

/// Note block geometry. The active note grows with its live `end_sec` (never to `rect.right()`).
fn event_rect(
    ev: &NoteEvent,
    view_end_sec: f64,
    view_span_sec: f32,
    lo: f32,
    hi: f32,
    rect: Rect,
) -> Option<Rect> {
    if !view_end_sec.is_finite()
        || !ev.start_sec.is_finite()
        || rect.width() <= 0.0
        || rect.height() <= 0.0
    {
        return None;
    }
    if !ev.is_active && !ev.end_sec.is_finite() {
        return None;
    }
    let w = clamp_span(view_span_sec);
    let t_min = view_end_sec - w as f64;
    // Active notes get their end updated every frame; a non-finite one stays a min-width stub.
    let eff_end = if ev.end_sec.is_finite() {
        ev.end_sec.max(ev.start_sec)
    } else {
        ev.start_sec
    };
    if ev.start_sec > view_end_sec || eff_end < t_min {
        return None;
    }

    let mut x0 = time_to_x(ev.start_sec, view_end_sec, w, rect).clamp(rect.left(), rect.right());
    let mut x1 = time_to_x(eff_end, view_end_sec, w, rect).clamp(rect.left(), rect.right());
    if x1 - x0 < theme::MIN_BLOCK_WIDTH {
        x1 = (x0 + theme::MIN_BLOCK_WIDTH).min(rect.right());
        if x1 - x0 < theme::MIN_BLOCK_WIDTH {
            x0 = (x1 - theme::MIN_BLOCK_WIDTH).max(rect.left());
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
    view_end_sec: f64,
    view_span_sec: f32,
    lo: f32,
    hi: f32,
    rect: Rect,
) -> Option<usize> {
    if !rect.contains(pos) || !pos.x.is_finite() || !pos.y.is_finite() {
        return None;
    }
    for (i, ev) in events.iter().enumerate().rev() {
        if let Some(block) = event_rect(ev, view_end_sec, view_span_sec, lo, hi, rect) {
            if block.contains(pos) {
                return Some(i);
            }
        }
    }
    None
}

/// Return the topmost event block under `pos` (newest wins), or `None` over empty space.
pub(crate) fn hit_test_note(
    events: &[NoteEvent],
    pos: Pos2,
    view_end_sec: f64,
    view_span_sec: f32,
    lo: f32,
    hi: f32,
    rect: Rect,
) -> Option<NoteEvent> {
    hit_test(events, pos, view_end_sec, view_span_sec, lo, hi, rect).map(|i| events[i])
}

fn is_black_key(midi: i32) -> bool {
    matches!(midi.rem_euclid(12), 1 | 3 | 6 | 8 | 10)
}

/// Translucent drop-zone shown while a file is dragged over the window.
fn paint_drop_overlay(painter: &egui::Painter, rect: Rect) {
    painter.rect_filled(rect, CornerRadius::same(6), theme::DROP_OVERLAY);
    painter.rect_stroke(
        rect.shrink(2.0),
        CornerRadius::same(6),
        Stroke::new(2.0_f32, theme::ACCENT),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        "Drop audio clip to analyze",
        FontId::proportional(16.0),
        theme::TEXT,
    );
}

/// Clickable directional badge naming an off-screen active note (or the live playhead).
/// `anchor` is the badge edge/corner to place at that point on the canvas.
fn paint_offscreen_pill(
    ui: &egui::Ui,
    painter: &egui::Painter,
    anchor: Pos2,
    align: Align2,
    text: &str,
    id: &str,
) -> egui::Response {
    let galley = painter.layout_no_wrap(
        text.to_owned(),
        FontId::monospace(11.0),
        theme::BLOCK_LABEL_TEXT,
    );
    let rect = align.anchor_size(anchor, galley.size() + egui::vec2(12.0, 6.0));
    painter.rect_filled(
        rect,
        CornerRadius::same(4),
        theme::ACCENT.gamma_multiply(0.88),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0_f32, theme::ACCENT),
        StrokeKind::Inside,
    );
    painter.galley(
        rect.min + egui::vec2(6.0, 3.0),
        galley,
        theme::BLOCK_LABEL_TEXT,
    );
    let resp = ui.interact(rect, Id::new(id), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

// ---- main widget ------------------------------------------------------------

/// Render the scrolling piano-roll timeline (ruler/seek bar + gutter + grid + blocks + playhead +
/// hover tooltip + scrollbar). Emits the auditioned note and the seek request via `actions`.
pub(crate) fn show(
    ui: &mut egui::Ui,
    snapshot: &VisualizerSnapshot<'_>,
    state: &mut NotefyViewState,
    render_now: f64,
    dt: f32,
    actions: &mut crate::UiActions,
) {
    let avail = ui.available_size();
    if avail.x <= 0.0 || avail.y <= 1.0 {
        return;
    }

    // Top strip: time ruler / playlist-style seek bar.
    let ruler_h = theme::RULER_HEIGHT.min((avail.y - 1.0).max(0.0));
    let (ruler_rect, ruler_resp) =
        ui.allocate_exact_size(egui::vec2(avail.x, ruler_h), Sense::click_and_drag());

    let avail = ui.available_size();
    if avail.x <= 0.0 || avail.y <= 1.0 {
        return;
    }

    // Reserve bottom strip for the horizontal scrollbar.
    let scrollbar_h = theme::SCROLLBAR_HEIGHT.min((avail.y - 1.0).max(0.0));
    let canvas_h = (avail.y - scrollbar_h).max(1.0);

    let (full_rect, response) =
        ui.allocate_exact_size(egui::vec2(avail.x, canvas_h), Sense::click_and_drag());
    if full_rect.width() <= theme::GUTTER_WIDTH + 1.0 || full_rect.height() <= 1.0 {
        // still allocate scrollbar space to keep layout stable
        ui.allocate_exact_size(egui::vec2(avail.x, scrollbar_h), Sense::hover());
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
    let ruler_canvas = Rect::from_min_max(
        Pos2::new(gutter_rect.right(), ruler_rect.top()),
        Pos2::new(ruler_rect.right(), ruler_rect.bottom()),
    );
    #[cfg(test)]
    {
        state.last_canvas_rect = canvas_rect;
        state.last_ruler_rect = ruler_canvas;
    }

    state.view_span_sec = clamp_span(state.view_span_sec);

    // --- growing board ---
    let render_now_safe = finite_or(render_now, 0.0);
    let max_ev_end = max_event_end(snapshot.events, render_now_safe);
    let canvas_w = canvas_rect.width().max(1.0);
    let canvas_h_px = canvas_rect.height().max(1.0);

    // cursor fractions over canvas for cursor-anchored zoom
    let hover_pos = ui.input(|i| i.pointer.hover_pos());
    let cursor_frac_x = hover_pos
        .map(|p| ((p.x - canvas_rect.left()) / canvas_w).clamp(0.0, 1.0))
        .unwrap_or(0.5);
    let cursor_frac_y = hover_pos
        .map(|p| ((p.y - canvas_rect.top()) / canvas_h_px).clamp(0.0, 1.0))
        .unwrap_or(0.5);

    // --- FL Studio input handling ---
    let canvas_or_window_focused = !ui.ctx().wants_keyboard_input();

    // Mouse wheel (only when pointer over canvas).
    // egui 0.31 routes Ctrl/Cmd+wheel to its separate zoom channel (`zoom_delta`), leaving
    // `smooth_scroll_delta` at zero, and folds Shift+wheel into the x component. Read that path
    // directly so Ctrl compresses/zooms the timeline instead of the global UI.
    if response.hovered() {
        let (scroll, modifiers, zoom_delta) =
            ui.input(|i| (i.smooth_scroll_delta, i.modifiers, i.zoom_delta()));
        let zoom_mod = modifiers.ctrl || modifiers.command || modifiers.mac_cmd;
        if zoom_mod {
            // Playlist-style: wheel down (zoom_delta < 1) compresses (span grows); wheel up zooms in.
            if zoom_delta.is_finite() && (zoom_delta - 1.0).abs() > 1e-4 {
                apply_horizontal_zoom(
                    state,
                    1.0 / zoom_delta,
                    cursor_frac_x,
                    render_now_safe,
                    max_ev_end,
                );
            }
        } else {
            // Shift+wheel arrives as horizontal scroll; plain/Alt stay on the vertical delta.
            let scroll_y = if modifiers.shift && scroll.x.abs() > scroll.y.abs() {
                scroll.x
            } else {
                scroll.y
            };
            if scroll_y.is_finite() && scroll_y != 0.0 {
                apply_scroll(
                    state,
                    scroll_y,
                    modifiers,
                    cursor_frac_x,
                    cursor_frac_y,
                    render_now_safe,
                    max_ev_end,
                );
            }
        }
    }

    // Middle-mouse drag -> 2D pan
    if response.dragged_by(PointerButton::Middle) {
        let drag_delta = response.drag_delta();
        let row_h_now = row_height(state.view.0, state.view.1, canvas_rect);
        apply_middle_drag(
            state,
            drag_delta,
            canvas_w,
            row_h_now,
            render_now_safe,
            max_ev_end,
        );
    }

    // Ctrl + Right-Click -> zoom to fit
    let modifiers_now = ui.input(|i| i.modifiers);
    if response.clicked_by(PointerButton::Secondary) && modifiers_now.ctrl {
        apply_zoom_to_fit(state, snapshot.events, render_now_safe);
    }

    // Keyboard
    if canvas_or_window_focused {
        let keys = ui.input(|i| {
            let m = i.modifiers;
            let mut pressed = Vec::new();
            for k in [
                egui::Key::Home,
                egui::Key::End,
                egui::Key::ArrowLeft,
                egui::Key::ArrowRight,
                egui::Key::Equals,
                egui::Key::Plus,
                egui::Key::Minus,
            ] {
                if i.key_pressed(k) {
                    pressed.push((k, m));
                }
            }
            pressed
        });
        for (k, m) in keys {
            apply_key(state, k, m, render_now_safe, max_ev_end);
        }
    }

    // Auto-Focus camera; manual input above already disables it, so it can't fight the user.
    apply_auto_focus(state, snapshot.events, render_now_safe, dt);

    // --- resolve viewport ---
    let prelim_total = total_duration_sec(render_now_safe, max_ev_end, state.view_span_sec);
    state.view_span_sec = state
        .view_span_sec
        .clamp(theme::MIN_WINDOW_SEC, max_span_sec(prelim_total));
    let span = state.view_span_sec;
    let total_duration_sec = total_duration_sec(render_now_safe, max_ev_end, span);

    apply_follow_playhead(state, render_now_safe, span);
    state.view_start_sec = clamp_view_start(state.view_start_sec, span, total_duration_sec);
    let view_start_sec = state.view_start_sec;
    let view_end_sec = view_start_sec + span as f64;

    // --- vertical framing ---
    if response.double_clicked() {
        state.manual_view = false;
    }
    let (lo, hi) = {
        if !state.manual_view {
            state.view = auto_frame(state.view, snapshot.events, view_end_sec, span, dt);
        }
        sanitize_range(state.view.0, state.view.1)
    };
    let row_h = row_height(lo, hi, canvas_rect);
    let vis = visible_events(snapshot.events, view_end_sec, span);

    // FL Studio: plain right-click (or right-drag) deletes the completed note under the pointer.
    // Ctrl + right-click stays zoom-to-fit and is handled above.
    let right_held =
        response.hovered() && ui.input(|i| i.pointer.secondary_down() && !i.modifiers.ctrl);
    if right_held {
        if let Some(ev) = hover_pos
            .and_then(|pos| hit_test_note(vis, pos, view_end_sec, span, lo, hi, canvas_rect))
        {
            actions.delete_note_id = Some(ev.id);
        }
    }

    let gutter_painter = ui.painter_at(gutter_rect);
    let painter = ui.painter_at(canvas_rect);

    // --- top ruler / seek bar ---
    let playhead_sec = render_now_safe;
    let playhead_visible = playhead_sec >= view_start_sec && playhead_sec <= view_end_sec;
    if ruler_h > 0.0 {
        let ruler_painter = ui.painter_at(ruler_rect);
        ruler_painter.rect_filled(ruler_rect, CornerRadius::ZERO, theme::PANEL_BG);
        ruler_painter.line_segment(
            [
                Pos2::new(ruler_rect.left(), ruler_rect.bottom() - 0.5),
                Pos2::new(ruler_rect.right(), ruler_rect.bottom() - 0.5),
            ],
            Stroke::new(1.0_f32, theme::GRID),
        );

        if ruler_canvas.width() > 1.0 {
            let px_per_sec = ruler_canvas.width() as f64 / span as f64;
            let step = ruler_tick_step(px_per_sec as f32);
            let first_tick = (view_start_sec / step).ceil() * step;
            // leave room for the label text before the right edge
            let last_tick = view_end_sec - step * 0.15;
            let mut t = first_tick;
            let mut guard = 0;
            while t <= last_tick && guard < 256 {
                let x = time_to_x(t, view_end_sec, span, ruler_canvas);
                ruler_painter.line_segment(
                    [
                        Pos2::new(x, ruler_canvas.bottom() - 5.0),
                        Pos2::new(x, ruler_canvas.bottom()),
                    ],
                    Stroke::new(1.0_f32, theme::GRID),
                );
                ruler_painter.text(
                    Pos2::new(x + 3.0, ruler_canvas.bottom() - 3.0),
                    Align2::LEFT_BOTTOM,
                    ruler_label(t, step),
                    FontId::monospace(10.0),
                    theme::TEXT_MUTED,
                );
                t += step;
                guard += 1;
            }

            if playhead_visible {
                let px = time_to_x(playhead_sec, view_end_sec, span, ruler_canvas);
                ruler_painter.add(egui::Shape::convex_polygon(
                    vec![
                        Pos2::new(px - 5.0, ruler_canvas.bottom() - 8.0),
                        Pos2::new(px + 5.0, ruler_canvas.bottom() - 8.0),
                        Pos2::new(px, ruler_canvas.bottom()),
                    ],
                    theme::ACCENT,
                    Stroke::NONE,
                ));
            }

            // Click/drag the ruler to seek. A drag started on the ruler keeps scrubbing from
            // pointer X even when the pointer leaves the 22 px strip vertically.
            let press_in_ruler = ui
                .input(|i| i.pointer.press_origin())
                .is_some_and(|p| ruler_canvas.contains(p));
            let primary_down = ui.input(|i| i.pointer.primary_down());
            if ruler_resp.drag_started_by(PointerButton::Primary) && press_in_ruler {
                state.dragging_ruler = true;
            }
            if !primary_down {
                state.dragging_ruler = false;
            }
            if state.dragging_ruler {
                if let Some(pos) =
                    ui.input(|i| i.pointer.interact_pos().or_else(|| i.pointer.latest_pos()))
                {
                    actions.seek_to_sec =
                        Some(x_to_time(pos.x, view_start_sec, span, ruler_canvas));
                    state.follow_live = true;
                }
            } else if ruler_resp.clicked_by(PointerButton::Primary) {
                if let Some(pos) = ruler_resp.interact_pointer_pos() {
                    if ruler_canvas.contains(pos) {
                        actions.seek_to_sec =
                            Some(x_to_time(pos.x, view_start_sec, span, ruler_canvas));
                        state.follow_live = true;
                    }
                }
            }
        }

        // Ruler gutter corner: reset-to-start button.
        let reset_rect =
            Rect::from_min_size(ruler_rect.min, egui::vec2(theme::GUTTER_WIDTH, ruler_h));
        ruler_painter.rect_filled(reset_rect, CornerRadius::ZERO, theme::PANEL_BG);
        let reset_resp = ui
            .scope_builder(
                egui::UiBuilder::new().max_rect(reset_rect.shrink(3.0)),
                |ui| {
                    // Tighter padding keeps the hover highlight inside the gutter corner.
                    ui.spacing_mut().button_padding = egui::vec2(4.0, 0.0);
                    ui.add_sized(
                        [theme::GUTTER_WIDTH - 6.0, (ruler_h - 6.0).max(12.0)],
                        egui::Button::new(egui::RichText::new("|<").monospace().size(11.0)),
                    )
                    .on_hover_text("Reset seek bar to start (0:00)")
                },
            )
            .inner;
        #[cfg(test)]
        {
            state.last_reset_seek_rect = reset_resp.rect;
        }
        if reset_resp.clicked() {
            actions.seek_to_sec = Some(0.0);
            state.view_start_sec = 0.0;
            state.follow_live = true;
            state.dragging_ruler = false;
        }
    }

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
    if view_end_sec.is_finite() {
        let step = if span > 15.0 { 2.0 } else { 1.0 };
        let first_tick = (view_start_sec / step).ceil() * step;
        let mut t = first_tick;
        let tick_stroke = Stroke::new(1.0_f32, theme::GRID.gamma_multiply(0.55));
        let mut guard = 0;
        while t < view_end_sec && guard < 256 {
            let x = time_to_x(t, view_end_sec, span, canvas_rect);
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

    // Every sounding note highlights its whole semitone row; each block also grows from
    // `start_sec` to its live `end_sec`.
    for midi in active_row_midis(snapshot.active_notes, snapshot.active_note) {
        paint_active_row(&painter, midi, lo, hi, canvas_rect);
    }

    // Visible note blocks (completed notes + the note being recorded)
    let block_rounding = CornerRadius::same(theme::BLOCK_ROUNDING);

    // P6A: hover cursor + primary-click audition, using the same block geometry as painting.
    let hovered_note = if response.hovered() {
        hover_pos.and_then(|pos| hit_test_note(vis, pos, view_end_sec, span, lo, hi, canvas_rect))
    } else {
        None
    };
    if hovered_note.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let clicked_note = response
        .clicked_by(PointerButton::Primary)
        .then(|| response.interact_pointer_pos())
        .flatten()
        .and_then(|pos| hit_test_note(vis, pos, view_end_sec, span, lo, hi, canvas_rect));
    if let Some(ev) = clicked_note {
        state.last_clicked = Some((ev.id, Instant::now()));
        actions.audition_note = Some(ev);
    }

    for ev in vis {
        let Some(block) = event_rect(ev, view_end_sec, span, lo, hi, canvas_rect) else {
            continue;
        };
        let color = if ev.is_active {
            theme::ACTIVE_NOTE
        } else {
            theme::pitch_class_color(ev.midi)
        };
        painter.rect_filled(block, block_rounding, color);

        // 200 ms click highlight on the auditioned block.
        if state
            .last_clicked
            .is_some_and(|(id, at)| id == ev.id && at.elapsed() < CLICK_HIGHLIGHT)
        {
            painter.rect_stroke(
                block,
                block_rounding,
                Stroke::new(1.5_f32, theme::ACCENT),
                StrokeKind::Inside,
            );
            ui.ctx().request_repaint();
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

    // Vertical playhead at the actual audio time (not the right edge).
    if playhead_visible {
        let px = time_to_x(playhead_sec, view_end_sec, span, canvas_rect);
        if (canvas_rect.left()..=canvas_rect.right()).contains(&px) {
            painter.line_segment(
                [
                    Pos2::new(px, canvas_rect.top()),
                    Pos2::new(px, canvas_rect.bottom()),
                ],
                Stroke::new(2.0_f32, theme::ACCENT),
            );
        }
    }

    // Directional edge badges for active notes outside the visible viewport.
    let offscreen = compute_offscreen(
        snapshot.active_notes,
        snapshot.active_note,
        lo,
        hi,
        playhead_sec,
        view_start_sec,
        view_end_sec,
    );
    #[cfg(test)]
    let mut indicator_rects = OffscreenIndicatorRects::default();
    if !offscreen.above.is_empty() {
        let lead = midi_to_label(*offscreen.above.last().unwrap(), snapshot.accidental_style);
        let text = if offscreen.above.len() > 1 {
            format!("▲ {lead} +{}", offscreen.above.len() - 1)
        } else {
            format!("▲ {lead}")
        };
        let resp = paint_offscreen_pill(
            ui,
            &painter,
            Pos2::new(canvas_rect.center().x, canvas_rect.top() + 6.0),
            Align2::CENTER_TOP,
            &text,
            "notefy_offscreen_above",
        );
        #[cfg(test)]
        {
            indicator_rects.above = resp.rect;
        }
        if resp.clicked() {
            let (cur_lo, cur_hi) = sanitize_range(state.view.0, state.view.1);
            let span_v = cur_hi - cur_lo;
            let top = *offscreen.above.last().unwrap() as f32 + theme::AUTO_FRAME_PAD;
            let new_hi = top.max(cur_hi).min(theme::MIDI_MAX);
            state.view = ((new_hi - span_v).max(theme::MIDI_MIN), new_hi);
            state.manual_view = true;
        }
    }
    if !offscreen.below.is_empty() {
        let lead = midi_to_label(*offscreen.below.first().unwrap(), snapshot.accidental_style);
        let text = if offscreen.below.len() > 1 {
            format!("▼ {lead} +{}", offscreen.below.len() - 1)
        } else {
            format!("▼ {lead}")
        };
        let resp = paint_offscreen_pill(
            ui,
            &painter,
            Pos2::new(canvas_rect.center().x, canvas_rect.bottom() - 6.0),
            Align2::CENTER_BOTTOM,
            &text,
            "notefy_offscreen_below",
        );
        #[cfg(test)]
        {
            indicator_rects.below = resp.rect;
        }
        if resp.clicked() {
            let (cur_lo, cur_hi) = sanitize_range(state.view.0, state.view.1);
            let span_v = cur_hi - cur_lo;
            let bottom = *offscreen.below.first().unwrap() as f32 - theme::AUTO_FRAME_PAD;
            let new_lo = bottom.min(cur_lo).max(theme::MIDI_MIN);
            state.view = (new_lo, (new_lo + span_v).min(theme::MIDI_MAX));
            state.manual_view = true;
        }
    }
    if offscreen.left {
        let resp = paint_offscreen_pill(
            ui,
            &painter,
            Pos2::new(canvas_rect.left() + 6.0, canvas_rect.center().y),
            Align2::LEFT_CENTER,
            "◀ Live",
            "notefy_offscreen_left",
        );
        #[cfg(test)]
        {
            indicator_rects.left = resp.rect;
        }
        if resp.clicked() {
            state.follow_live = true;
            apply_follow_playhead(state, playhead_sec, span);
        }
    }
    if offscreen.right {
        let resp = paint_offscreen_pill(
            ui,
            &painter,
            Pos2::new(canvas_rect.right() - 6.0, canvas_rect.center().y),
            Align2::RIGHT_CENTER,
            "Live ▶",
            "notefy_offscreen_right",
        );
        #[cfg(test)]
        {
            indicator_rects.right = resp.rect;
        }
        if resp.clicked() {
            state.follow_live = true;
            apply_follow_playhead(state, playhead_sec, span);
        }
    }
    #[cfg(test)]
    {
        state.last_offscreen_rects = indicator_rects;
    }

    // Drop-zone overlay while files are dragged over the window
    if ui.ctx().input(|i| !i.raw.hovered_files.is_empty()) {
        paint_drop_overlay(&painter, canvas_rect);
    }

    // Hover tooltip inspection
    if let Some(ev) = &hovered_note {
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
                ui.label(format!("Cents: {cents:+.1} c | Conf: {conf_pct:.0}%"));
            },
        );
    }

    // --- bottom horizontal scrollbar ---
    let scrollbar_outer_h = scrollbar_h;
    let (scrollbar_rect, scrollbar_resp) =
        ui.allocate_exact_size(egui::vec2(avail.x, scrollbar_outer_h), Sense::drag());
    // scrollbar track aligns with canvas (after gutter)
    let track = Rect::from_min_max(
        Pos2::new(
            scrollbar_rect.left() + theme::GUTTER_WIDTH,
            scrollbar_rect.top(),
        ),
        scrollbar_rect.max,
    );
    if scrollbar_h > 0.0 && track.width() > 0.0 {
        let scrollbar_painter = ui.painter_at(scrollbar_rect);
        scrollbar_painter.rect_filled(scrollbar_rect, CornerRadius::ZERO, theme::PANEL_BG);
        scrollbar_painter.rect_filled(
            Rect::from_min_size(
                Pos2::new(scrollbar_rect.left(), scrollbar_rect.top()),
                egui::vec2(track.left() - scrollbar_rect.left(), scrollbar_h),
            ),
            CornerRadius::ZERO,
            theme::PANEL_BG,
        );
        // track
        scrollbar_painter.rect_filled(track, CornerRadius::same(2), theme::BG);
        let thumb = scrollbar_thumb_rect(track, view_start_sec, span, total_duration_sec);
        let thumb_color = if scrollbar_resp.dragged() || scrollbar_resp.hovered() {
            theme::ACCENT.gamma_multiply(0.8)
        } else {
            theme::GRID
        };
        scrollbar_painter.rect_filled(thumb, CornerRadius::same(2), thumb_color);

        // drag thumb / track to scrub time
        if scrollbar_resp.dragged_by(PointerButton::Primary) {
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                let max_start = max_start_sec(span, total_duration_sec);
                let track_w = track.width().max(1.0);
                let thumb_w = thumb.width().min(track_w);
                let denom = (track_w - thumb_w).max(1.0);
                let frac = ((pos.x - track.left() - thumb_w * 0.5) / denom).clamp(0.0, 1.0);
                state.view_start_sec = pan_horizontal(0.0, frac as f64 * max_start, max_start);
                state.follow_live = false;
                state.auto_focus = false;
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

    fn note(midi: u8) -> NoteInfo {
        NoteInfo {
            midi,
            name: "C",
            octave: 4,
            cents: 0.0,
        }
    }

    fn test_rect() -> Rect {
        Rect::from_min_size(Pos2::new(48.0, 120.0), egui::vec2(800.0, 400.0))
    }

    fn test_state() -> NotefyViewState {
        NotefyViewState::new()
    }

    // ---- pre-existing pure-math tests ----

    #[test]
    fn time_to_x_right_edge_is_now() {
        let r = test_rect();
        assert_eq!(time_to_x(10.0, 10.0, 10.0, r), r.right());
        assert!((time_to_x(0.0, 10.0, 10.0, r) - r.left()).abs() < 1e-4);
        assert!((time_to_x(5.0, 10.0, 10.0, r) - r.center().x).abs() < 1e-4);
        // Invalid span falls back to default 10s without NaN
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
            mk_event(4, 48, 12.5, 13.0, false), // future (starts after view_end=12.0)
        ];
        let vis = visible_events(&events, 12.0, 10.0);
        let ids: Vec<u64> = vis.iter().map(|e| e.id).collect();
        assert_eq!(ids, vec![2, 3]);

        // Active note starting before t_min still extends into the window
        let active_long = [mk_event(10, 50, 0.0, 0.0, true)];
        assert_eq!(visible_events(&active_long, 20.0, 10.0).len(), 1);
    }

    #[test]
    fn max_event_end_handles_overlapping_active_and_closed_events() {
        // Active event started earlier but outlives a later, shorter completed event.
        let events = [
            mk_event(1, 36, 0.0, 1.0, true),
            mk_event(2, 64, 0.5, 0.8, false),
        ];
        assert_eq!(max_event_end(&events, 2.5), 2.5);
        // No active event: the latest completed end wins, not `events.last()`.
        let closed = [
            mk_event(1, 36, 0.0, 9.0, false),
            mk_event(2, 64, 1.0, 2.0, false),
        ];
        assert_eq!(max_event_end(&closed, 2.5), 9.0);
        assert_eq!(max_event_end(&[], 2.5), 0.0);
    }

    #[test]
    fn visible_events_keeps_long_polyphonic_note_spanning_window() {
        // Sustained bass ends after two short completed notes: `end_sec` is not monotonic.
        let events = [
            mk_event(1, 36, 0.0, 20.0, false),
            mk_event(2, 64, 1.0, 2.0, false),
            mk_event(3, 67, 3.0, 4.0, false),
        ];
        let vis = visible_events(&events, 15.0, 5.0); // window [10, 15]
        assert_eq!(
            vis.first().map(|e| e.id),
            Some(1),
            "sustained bass retained"
        );
        assert_eq!(vis.len(), 3);
    }

    #[test]
    fn auto_frame_bass_to_treble_converges() {
        let mut range = (28.0_f32, 52.0_f32);
        let events = [
            mk_event(1, 40, 2.0, 4.0, false),
            mk_event(2, 76, 8.0, 10.0, true),
        ];
        for _ in 0..60 {
            range = auto_frame(range, &events, 10.0, 10.0, 1.0 / 60.0);
            assert!(range.1 - range.0 >= theme::AUTO_FRAME_MIN_SEMITONES - 1e-4);
        }
        assert!((range.0 - 38.0).abs() < 0.5, "lo={}", range.0);
        assert!((range.1 - 78.0).abs() < 0.5, "hi={}", range.1);
        assert!(range.0 <= 40.0 && range.1 >= 76.0);
    }

    #[test]
    fn auto_frame_min_span_24_and_clamped_a0_c8() {
        let low_ev = [mk_event(1, 21, 9.0, 10.0, true)];
        let mut range = theme::DEFAULT_VIEW_RANGE;
        for _ in 0..120 {
            range = auto_frame(range, &low_ev, 10.0, 10.0, 1.0 / 60.0);
        }
        assert!(range.0 >= theme::MIDI_MIN - 1e-4);
        assert!(range.1 <= theme::MIDI_MAX + 1e-4);
        assert!(range.1 - range.0 >= theme::AUTO_FRAME_MIN_SEMITONES - 1e-4);
        assert!((range.0 - 21.0).abs() < 0.1 && (range.1 - 45.0).abs() < 0.1);

        let high_ev = [mk_event(2, 108, 9.0, 10.0, true)];
        for _ in 0..120 {
            range = auto_frame(range, &high_ev, 10.0, 10.0, 1.0 / 60.0);
        }
        assert!(range.0 >= theme::MIDI_MIN - 1e-4);
        assert!(range.1 <= theme::MIDI_MAX + 1e-4);
        assert!(range.1 - range.0 >= theme::AUTO_FRAME_MIN_SEMITONES - 1e-4);
        assert!((range.0 - 84.0).abs() < 0.1 && (range.1 - 108.0).abs() < 0.1);
    }

    #[test]
    fn hit_test_picks_correct_event() {
        let r = test_rect();
        let lo = 48.0;
        let hi = 72.0;
        let view_end = 10.0;
        let w = 10.0;
        let events = [
            mk_event(1, 55, 4.0, 8.0, false),
            mk_event(2, 60, 4.0, 8.0, false),
            mk_event(3, 65, 4.0, 8.0, false),
        ];

        let pos_second = Pos2::new(time_to_x(6.0, view_end, w, r), midi_to_y(60.0, lo, hi, r));
        assert_eq!(
            hit_test(&events, pos_second, view_end, w, lo, hi, r),
            Some(1)
        );

        let pos_empty = Pos2::new(time_to_x(1.0, view_end, w, r), midi_to_y(60.0, lo, hi, r));
        assert_eq!(hit_test(&events, pos_empty, view_end, w, lo, hi, r), None);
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

    #[test]
    fn active_note_highlights_its_row_and_grows_a_block_to_the_playhead() {
        let r = test_rect();
        let view_end = 10.0;
        let w = 10.0;
        let lo = 48.0;
        let hi = 72.0;

        // Active note recorded from 2 s and still playing at 6 s: block spans [2, 6], not the canvas.
        let active = mk_event(1, 69, 2.0, 6.0, true);
        let block = event_rect(&active, view_end, w, lo, hi, r).expect("active block");
        assert!(
            (block.left() - time_to_x(2.0, view_end, w, r)).abs() < 1e-3,
            "starts at start_sec: {}",
            block.left()
        );
        assert!(
            (block.right() - time_to_x(6.0, view_end, w, r)).abs() < 1e-3,
            "ends at end_sec: {}",
            block.right()
        );
        assert!(
            block.right() < r.right() - 1.0,
            "must not stretch to rect.right()"
        );

        // A note without a finite end stays a min-width stub instead of stretching.
        let mut open = active;
        open.end_sec = f64::INFINITY;
        let stub = event_rect(&open, view_end, w, lo, hi, r).expect("stub block");
        assert!((stub.width() - theme::MIN_BLOCK_WIDTH).abs() < 1e-3);
        assert!(stub.right() < r.right() - 1.0);

        // Completed notes still render as normal blocks.
        let done = mk_event(2, 69, 4.0, 6.0, false);
        let block = event_rect(&done, view_end, w, lo, hi, r).expect("completed block");
        assert!(block.width() < r.width() * 0.5);

        // The active note also gets a full-width row highlight one semitone tall.
        let row = midi_row_rect(69, lo, hi, r);
        assert_eq!(row.left(), r.left());
        assert_eq!(row.right(), r.right());
        assert!((row.height() - row_height(lo, hi, r)).abs() < 1e-3);
        assert!(row.contains(Pos2::new(r.center().x, midi_to_y(69.0, lo, hi, r))));
        assert!(!row.contains(Pos2::new(r.center().x, midi_to_y(67.0, lo, hi, r))));
    }

    #[test]
    fn active_rows_highlight_every_sounding_note() {
        let chord = [
            NoteInfo {
                midi: 60,
                name: "C",
                octave: 4,
                cents: 0.0,
            },
            NoteInfo {
                midi: 64,
                name: "E",
                octave: 4,
                cents: 0.0,
            },
            NoteInfo {
                midi: 67,
                name: "G",
                octave: 4,
                cents: 0.0,
            },
        ];
        let poly = crate::VisualizerSnapshot {
            current_pitch: None,
            active_note: Some(chord[0]),
            active_notes: &chord,
            events: &[],
            now_sec: 10.0,
            sample_rate: 48_000.0,
            accidental_style: notefy_dsp::AccidentalStyle::Sharps,
            window_sec: 10.0,
            follow_host: true,
            loading: None,
        };
        let midis: Vec<u8> = active_row_midis(poly.active_notes, poly.active_note).collect();
        assert_eq!(midis, vec![60, 64, 67], "all sounding rows light up");

        // Empty `active_notes` falls back to the primary note.
        let mono = crate::VisualizerSnapshot {
            active_note: Some(chord[2]),
            active_notes: &[],
            ..poly
        };
        let midis: Vec<u8> = active_row_midis(mono.active_notes, mono.active_note).collect();
        assert_eq!(midis, vec![67]);

        // Silent board highlights nothing.
        let silent = crate::VisualizerSnapshot {
            active_note: None,
            ..mono
        };
        assert_eq!(
            active_row_midis(silent.active_notes, silent.active_note).count(),
            0
        );
    }

    #[test]
    fn active_row_colors_use_seek_bar_accent() {
        let (fill, edge) = active_row_colors();
        assert_eq!(fill, theme::ACCENT.gamma_multiply(0.10));
        assert_eq!(edge, theme::ACCENT.gamma_multiply(0.25));
    }

    #[test]
    fn compute_offscreen_detects_above_below_left_right_and_none() {
        let chord = [note(40), note(60), note(84), note(90)];
        // View midi 48..=72, time [0,10].
        let s = compute_offscreen(&chord, None, 48.0, 72.0, 5.0, 0.0, 10.0);
        assert_eq!(s.above, vec![84, 90], "above sorted ascending");
        assert_eq!(s.below, vec![40]);
        assert!(!s.left && !s.right);

        let s = compute_offscreen(&chord, None, 48.0, 72.0, -1.0, 0.0, 10.0);
        assert!(s.left && !s.right);
        let s = compute_offscreen(&chord, None, 48.0, 72.0, 11.0, 0.0, 10.0);
        assert!(!s.left && s.right);

        // In-view note and playhead: nothing to show.
        let s = compute_offscreen(&[note(60)], None, 48.0, 72.0, 5.0, 0.0, 10.0);
        assert_eq!(s, OffscreenSummary::default());
        // Silent board: no pitch badges, but the playhead can still be off-screen.
        let s = compute_offscreen(&[], None, 48.0, 72.0, 12.0, 0.0, 10.0);
        assert!(s.above.is_empty() && s.below.is_empty());
        assert!(s.right);
    }

    #[test]
    fn apply_auto_focus_expands_span_for_long_active_note() {
        let mut state = test_state();
        assert!(state.auto_focus);
        state.view_span_sec = 5.0;
        state.follow_live = false;
        let events = [mk_event(1, 60, 0.0, 0.0, true)];

        for _ in 0..60 {
            apply_auto_focus(&mut state, &events, 8.0, 1.0 / 60.0);
            let span = state.view_span_sec;
            apply_follow_playhead(&mut state, 8.0, span);
        }
        assert!(
            state.view_span_sec > 9.5,
            "span must grow to frame the 8 s active note: {}",
            state.view_span_sec
        );
        assert!(state.follow_live);
        assert!(state.view_start_sec <= 0.5);
        assert!(8.0 <= state.view_start_sec + state.view_span_sec as f64);

        // Auto-Focus off leaves the camera alone.
        state.auto_focus = false;
        let span = state.view_span_sec;
        apply_auto_focus(&mut state, &events, 8.0, 1.0);
        assert_eq!(state.view_span_sec, span);
    }

    // ---- P4B.6 required navigation tests ----

    #[test]
    fn ctrl_wheel_zoom_anchors_cursor_timestamp() {
        let start = 10.0_f64;
        let span = 10.0_f32;
        let cursor_frac = 0.25_f32;
        let t_cursor_before = start + cursor_frac as f64 * span as f64;

        // zoom in
        let (new_start, new_span) =
            zoom_horizontal_at(start, span, cursor_frac, theme::H_ZOOM_IN_FACTOR);
        assert!(new_span < span, "zoom in shrinks span");
        let t_cursor_after = new_start + cursor_frac as f64 * new_span as f64;
        assert!(
            (t_cursor_before - t_cursor_after).abs() < 1e-6,
            "cursor timestamp must stay anchored: before={t_cursor_before} after={t_cursor_after}"
        );

        // zoom out
        let (new_start, new_span) =
            zoom_horizontal_at(start, span, cursor_frac, theme::H_ZOOM_OUT_FACTOR);
        assert!(new_span > span, "zoom out grows span");
        let t_cursor_after = new_start + cursor_frac as f64 * new_span as f64;
        assert!((t_cursor_before - t_cursor_after).abs() < 1e-6);

        // span clamped
        let (_, clamped) = zoom_horizontal_at(start, theme::MIN_WINDOW_SEC, cursor_frac, 0.01);
        assert_eq!(clamped, theme::MIN_WINDOW_SEC);
        let (_, clamped) = zoom_horizontal_at(start, theme::MAX_WINDOW_SEC, cursor_frac, 100.0);
        assert_eq!(clamped, theme::MAX_WINDOW_SEC);

        // apply_scroll wiring (Ctrl)
        let mut state = test_state();
        state.view_start_sec = start;
        state.view_span_sec = span;
        state.follow_live = true;
        apply_scroll(
            &mut state,
            theme::SCROLL_PX_PER_SEMITONE, // one notch up
            egui::Modifiers::CTRL,
            cursor_frac,
            0.5,
            100.0, // render_now (total >= render_now keeps clamp room)
            100.0, // max_event_end_sec
        );
        let t_cursor_after = state.view_start_sec + cursor_frac as f64 * state.view_span_sec as f64;
        assert!((t_cursor_before - t_cursor_after).abs() < 1e-4);
        assert!(state.view_span_sec < span);
        assert!(!state.follow_live);
    }

    #[test]
    fn shift_wheel_pans_horizontally_and_disables_follow_live() {
        let mut state = test_state();
        state.view_start_sec = 5.0;
        state.view_span_sec = 10.0;
        state.follow_live = true;
        let render_now = 50.0; // total=50, max_start=40
        let max_ev_end = 0.0;

        // Shift + scroll (positive scroll_y) -> pan backwards in time by 10% of span
        apply_scroll(
            &mut state,
            theme::SCROLL_PX_PER_SEMITONE,
            egui::Modifiers::SHIFT,
            0.5,
            0.5,
            render_now,
            max_ev_end,
        );
        // -steps * H_SCROLL_FRACTION * span = -1 * 0.10 * 10 = -1.0
        assert!(
            (state.view_start_sec - 4.0).abs() < 1e-6,
            "view_start={}",
            state.view_start_sec
        );
        assert!(!state.follow_live, "shift+wheel disables follow_live");

        // clamp at 0
        apply_scroll(
            &mut state,
            1e6,
            egui::Modifiers::SHIFT,
            0.5,
            0.5,
            render_now,
            max_ev_end,
        );
        assert_eq!(state.view_start_sec, 0.0);

        // pure pan_horizontal clamp
        assert_eq!(pan_horizontal(5.0, 100.0, 40.0), 40.0);
        assert_eq!(pan_horizontal(5.0, -100.0, 40.0), 0.0);
        assert!((pan_horizontal(5.0, 1.0, 40.0) - 6.0).abs() < 1e-9);
    }

    #[test]
    fn alt_wheel_zooms_vertically_within_bounds() {
        let view = (48.0_f32, 72.0_f32); // span 24

        // zoom in reduces span, keeps pitch at cursor anchored
        let (lo, hi) = zoom_vertical_at(view, 0.5, theme::H_ZOOM_IN_FACTOR);
        assert!(hi - lo < 24.0);
        assert!(lo >= theme::MIDI_MIN && hi <= theme::MIDI_MAX);
        let center_before = 0.5 * (view.0 + view.1);
        let center_after = 0.5 * (lo + hi);
        assert!((center_before - center_after).abs() < 1e-3);

        // zoom out grows span, bounded [8, 87]
        let mut v = view;
        for _ in 0..200 {
            v = zoom_vertical_at(v, 0.5, theme::H_ZOOM_OUT_FACTOR);
        }
        assert!(v.1 - v.0 <= theme::MAX_VISIBLE_SEMITONES + 1e-3);
        assert!(v.0 >= theme::MIDI_MIN - 1e-3 && v.1 <= theme::MIDI_MAX + 1e-3);
        let mut v = view;
        for _ in 0..200 {
            v = zoom_vertical_at(v, 0.5, theme::H_ZOOM_IN_FACTOR);
        }
        assert!(v.1 - v.0 >= theme::MIN_VISIBLE_SEMITONES - 1e-3);

        // apply_scroll wiring (Alt) sets manual_view
        let mut state = test_state();
        state.view = view;
        apply_scroll(&mut state, 40.0, egui::Modifiers::ALT, 0.5, 0.5, 0.0, 0.0);
        assert!(state.manual_view);
        assert!(state.view.1 - state.view.0 < 24.0);
    }

    #[test]
    fn middle_drag_pans_2d() {
        let mut state = test_state();
        state.view_start_sec = 10.0;
        state.view_span_sec = 10.0;
        state.view = (48.0, 72.0);
        let render_now = 100.0;
        let max_ev_end = 100.0;

        // drag right 100px on 800px canvas -> view_start -= 100/800 * span = 1.25
        apply_middle_drag(
            &mut state,
            egui::vec2(100.0, 0.0),
            800.0,
            10.0,
            render_now,
            max_ev_end,
        );
        assert!(
            (state.view_start_sec - 8.75).abs() < 1e-6,
            "h-pan {}",
            state.view_start_sec
        );
        assert!(!state.follow_live);

        // drag down -> vertical pan (apply_vertical_scroll adds dy/row_h to lo)
        let lo_before = state.view.0;
        apply_middle_drag(
            &mut state,
            egui::vec2(0.0, 10.0),
            800.0,
            10.0,
            render_now,
            max_ev_end,
        );
        assert!(
            (state.view.0 - (lo_before + 1.0)).abs() < 1e-3,
            "v-pan {}",
            state.view.0
        );
        assert!(state.manual_view);

        // combined 2D
        let vs_before = state.view_start_sec;
        let lo_before = state.view.0;
        apply_middle_drag(
            &mut state,
            egui::vec2(80.0, -10.0),
            800.0,
            10.0,
            render_now,
            max_ev_end,
        );
        assert!((state.view_start_sec - (vs_before - 1.0)).abs() < 1e-6); // -dx/w*span = -80/800*10
        assert!((state.view.0 - (lo_before - 1.0)).abs() < 1e-3);
    }

    #[test]
    fn ctrl_right_click_zooms_to_fit_notes() {
        // notes spanning [2,45]s, MIDI 48..=72 -> frame [2,45] w/ padding, vertical [46,74]
        let events = [
            mk_event(1, 48, 2.0, 10.0, false),
            mk_event(2, 60, 12.0, 30.0, false),
            mk_event(3, 72, 31.0, 45.0, false),
        ];
        let fit = zoom_to_fit(&events).expect("fittable");
        // horizontal [2,45] + 5% padding
        assert!(
            fit.view_start_sec < 2.0,
            "view_start={}",
            fit.view_start_sec
        );
        let view_end = fit.view_start_sec + fit.view_span_sec as f64;
        assert!(view_end > 45.0, "view_end={view_end}");
        assert!(fit.view_start_sec >= 0.0 && fit.view_span_sec >= (45.0 - 2.0) as f32);
        // vertical [min_midi-2, max_midi+2]
        assert!((fit.view.0 - 46.0).abs() < 1e-3, "lo={}", fit.view.0);
        assert!((fit.view.1 - 74.0).abs() < 1e-3, "hi={}", fit.view.1);

        // apply wiring
        let mut state = test_state();
        state.follow_live = true;
        apply_zoom_to_fit(&mut state, &events, 50.0);
        assert!(!state.follow_live);
        assert!(state.manual_view);
        assert!((state.view.0 - 46.0).abs() < 1e-3 && (state.view.1 - 74.0).abs() < 1e-3);

        // empty -> None; apply resets to 10s live
        assert!(zoom_to_fit(&[]).is_none());
        let mut state = test_state();
        state.follow_live = false;
        state.view_span_sec = 99.0;
        apply_zoom_to_fit(&mut state, &[], 50.0);
        assert!(state.follow_live);
        assert_eq!(state.view_span_sec, theme::DEFAULT_WINDOW_SEC);
    }

    #[test]
    fn home_and_end_keys_jump_start_and_live() {
        let mut state = test_state();
        state.view_start_sec = 20.0;
        state.view_span_sec = 10.0;
        state.follow_live = true;
        let render_now = 100.0;
        let max_ev_end = 100.0;

        // Home -> view_start=0, follow_live=false
        apply_key(
            &mut state,
            egui::Key::Home,
            egui::Modifiers::NONE,
            render_now,
            max_ev_end,
        );
        assert_eq!(state.view_start_sec, 0.0);
        assert!(!state.follow_live);

        // End -> follow_live=true (viewport snaps to [render_now-span, render_now] in `show`)
        apply_key(
            &mut state,
            egui::Key::End,
            egui::Modifiers::NONE,
            render_now,
            max_ev_end,
        );
        assert!(state.follow_live);

        // Ctrl+= / Ctrl+- horizontal zoom in/out
        let span_before = state.view_span_sec;
        apply_key(
            &mut state,
            egui::Key::Equals,
            egui::Modifiers::CTRL,
            render_now,
            max_ev_end,
        );
        assert!(state.view_span_sec < span_before);
        let span_after = state.view_span_sec;
        apply_key(
            &mut state,
            egui::Key::Minus,
            egui::Modifiers::CTRL,
            render_now,
            max_ev_end,
        );
        assert!(state.view_span_sec > span_after);
    }

    // ---- P4B growing board + scrollbar ----

    #[test]
    fn total_duration_grows_and_pans_back() {
        // total = max(render_now, max_event_end, view_span)
        assert_eq!(total_duration_sec(120.0, 100.0, 10.0), 120.0);
        assert_eq!(total_duration_sec(5.0, 0.0, 10.0), 10.0);
        assert_eq!(total_duration_sec(50.0, 45.0, 10.0), 50.0);
        assert!(total_duration_sec(f64::NAN, 0.0, 10.0).is_finite());

        // note at 5..6 visible when panned back in a 120s board
        let ev = [mk_event(1, 60, 5.0, 6.0, false)];
        let total = total_duration_sec(120.0, max_event_end(&ev, 120.0), 10.0);
        assert_eq!(total, 120.0);
        let vis = visible_events(&ev, 10.0, 10.0);
        assert_eq!(vis.len(), 1);

        // max_start clamp
        assert_eq!(max_start_sec(10.0, 120.0), 110.0);
        assert_eq!(max_start_sec(10.0, 5.0), 0.0);
        assert_eq!(clamp_view_start(1000.0, 10.0, 120.0), 110.0);
        assert_eq!(clamp_view_start(-5.0, 10.0, 120.0), 0.0);
    }

    #[test]
    fn scrollbar_thumb_positions_and_scrubs() {
        let track = Rect::from_min_size(Pos2::new(0.0, 0.0), egui::vec2(100.0, 12.0));
        // view [0,10] of total 100 -> thumb 10% width at left
        let thumb = scrollbar_thumb_rect(track, 0.0, 10.0, 100.0);
        assert!(
            (thumb.width() - 10.0).abs() < 1e-3,
            "thumb_w={}",
            thumb.width()
        );
        assert!((thumb.left() - 0.0).abs() < 1e-3);
        // midpoint -> thumb centered
        let thumb = scrollbar_thumb_rect(track, 45.0, 10.0, 100.0);
        assert!(
            (thumb.center().x - track.center().x).abs() < 1.0,
            "center={}",
            thumb.center().x
        );
        // scrolled fully right
        let thumb = scrollbar_thumb_rect(track, 90.0, 10.0, 100.0);
        assert!((thumb.right() - track.right()).abs() < 1e-3);
    }

    // ---- P7A: seek bar / left-anchored viewport / unbounded zoom ----

    #[test]
    fn x_to_time_handles_edges_and_nan() {
        let r = test_rect();
        assert!((x_to_time(r.left(), 4.0, 10.0, r) - 4.0).abs() < 1e-6);
        assert!((x_to_time(r.right(), 4.0, 10.0, r) - 14.0).abs() < 1e-6);
        assert!((x_to_time(r.center().x, 4.0, 10.0, r) - 9.0).abs() < 1e-3);
        // Out-of-rect x clamps into the visible span, and never goes below 0.
        assert!((x_to_time(r.left() - 500.0, 4.0, 10.0, r) - 4.0).abs() < 1e-6);
        assert!((x_to_time(r.right() + 500.0, 4.0, 10.0, r) - 14.0).abs() < 1e-6);
        assert_eq!(x_to_time(f32::NAN, 4.0, 10.0, r), 4.0);
        assert!(x_to_time(r.center().x, f64::NAN, 10.0, r).is_finite());
        assert_eq!(x_to_time(r.center().x, 4.0, 10.0, Rect::NOTHING), 4.0);
    }

    #[test]
    fn window_sec_does_not_override_user_zoom_and_long_recording_fits() {
        let ctx = egui::Context::default();
        let mut ui = crate::NotefyUi::new();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(900.0, 520.0));
        let events: Vec<NoteEvent> = (0..=600)
            .map(|i| mk_event(i + 1, 60, i as f64, i as f64 + 0.5, false))
            .collect();
        let snapshot = |window_sec| crate::VisualizerSnapshot {
            current_pitch: None,
            active_note: None,
            active_notes: &[],
            events: &events,
            now_sec: 600.0,
            sample_rate: 48_000.0,
            accidental_style: notefy_dsp::AccidentalStyle::Sharps,
            window_sec,
            follow_host: true,
            loading: None,
        };

        let _ = run_ui_frame(&ctx, &mut ui, &snapshot(10.0), screen, vec![], Some(0.0));
        // User zoom wins over `snapshot.window_sec`.
        ui.state.follow_live = false;
        ui.state.view_span_sec = 4.0;
        ui.state.view_start_sec = 100.0;
        let _ = run_ui_frame(&ctx, &mut ui, &snapshot(10.0), screen, vec![], Some(0.1));
        assert!((ui.state.view_span_sec - 4.0).abs() < 1e-3);
        let _ = run_ui_frame(&ctx, &mut ui, &snapshot(20.0), screen, vec![], Some(0.2));
        assert!((ui.state.view_span_sec - 4.0).abs() < 1e-3);

        // Zoom-to-fit a 600 s recording expands past 30 s and survives the next frames.
        apply_zoom_to_fit(&mut ui.state, &events, 600.0);
        assert!(
            ui.state.view_span_sec > 600.0,
            "span {}",
            ui.state.view_span_sec
        );
        let _ = run_ui_frame(&ctx, &mut ui, &snapshot(10.0), screen, vec![], Some(0.3));
        assert!(ui.state.view_span_sec > 600.0);
    }

    #[test]
    fn playback_starts_from_left_edge_and_auto_scrolls_past_right_edge() {
        let r = test_rect();
        let mut state = test_state();
        assert_eq!(state.view_start_sec, 0.0);
        assert_eq!(state.view_span_sec, theme::DEFAULT_WINDOW_SEC);

        apply_follow_playhead(&mut state, 0.0, 10.0);
        apply_follow_playhead(&mut state, 2.0, 10.0);
        assert_eq!(
            state.view_start_sec, 0.0,
            "playhead at 2 s keeps start at 0"
        );
        let x = time_to_x(2.0, 10.0, 10.0, r);
        assert!((x - (r.left() + 0.2 * r.width())).abs() < 1e-3);

        apply_follow_playhead(&mut state, 12.5, 10.0);
        assert!((state.view_start_sec - 2.5).abs() < 1e-6);
    }

    #[test]
    fn seek_bar_click_and_drag_emits_seek_to_sec() {
        let ctx = egui::Context::default();
        let mut ui = crate::NotefyUi::new();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(900.0, 520.0));
        let snapshot = crate::VisualizerSnapshot {
            current_pitch: None,
            active_note: None,
            active_notes: &[],
            events: &[],
            now_sec: 14.0,
            sample_rate: 48_000.0,
            accidental_style: notefy_dsp::AccidentalStyle::Sharps,
            window_sec: 10.0,
            follow_host: true,
            loading: None,
        };

        let _ = run_ui_frame(&ctx, &mut ui, &snapshot, screen, vec![], Some(0.0));
        ui.state.follow_live = false;
        ui.state.view_start_sec = 4.0;
        ui.state.view_span_sec = 10.0;
        let _ = run_ui_frame(&ctx, &mut ui, &snapshot, screen, vec![], Some(0.05));
        let ruler = ui.state.last_ruler_rect;
        assert!(ruler.width() > 0.0);
        assert!((ui.state.view_start_sec - 4.0).abs() < 1e-6);

        let click = ruler.center();
        let act = click_ui(&ctx, &mut ui, &snapshot, screen, click);
        let t = act.seek_to_sec.expect("click must emit seek_to_sec");
        assert!((t - 9.0).abs() < 0.05, "seek to {t}");
        assert!(ui.state.follow_live);
        let next = run_ui_frame(&ctx, &mut ui, &snapshot, screen, vec![], Some(0.5));
        assert!(next.seek_to_sec.is_none(), "seek must be a one-frame pulse");

        // Drag from 25% to 50% of the ruler.
        let start = Pos2::new(ruler.left() + 0.25 * ruler.width(), ruler.center().y);
        let end = Pos2::new(ruler.left() + 0.5 * ruler.width(), ruler.center().y);
        let _ = run_ui_events(
            &ctx,
            &mut ui,
            &snapshot,
            screen,
            vec![
                egui::Event::PointerMoved(start),
                egui::Event::PointerButton {
                    pos: start,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            Some(1.0),
        );
        let act = run_ui_events(
            &ctx,
            &mut ui,
            &snapshot,
            screen,
            vec![egui::Event::PointerMoved(end)],
            Some(1.1),
        );
        let act_release = run_ui_events(
            &ctx,
            &mut ui,
            &snapshot,
            screen,
            vec![egui::Event::PointerButton {
                pos: end,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
            Some(1.2),
        );
        let t = act
            .seek_to_sec
            .or(act_release.seek_to_sec)
            .expect("drag must emit seek_to_sec");
        assert!((t - 9.0).abs() < 0.05, "drag seek to {t}");
    }

    fn run_ui_frame(
        ctx: &egui::Context,
        ui_state: &mut crate::NotefyUi,
        snapshot: &crate::VisualizerSnapshot<'_>,
        screen: Rect,
        events: Vec<egui::Event>,
        time: Option<f64>,
    ) -> crate::UiActions {
        run_ui_events(ctx, ui_state, snapshot, screen, events, time)
    }

    fn run_ui_events(
        ctx: &egui::Context,
        ui_state: &mut crate::NotefyUi,
        snapshot: &crate::VisualizerSnapshot<'_>,
        screen: Rect,
        events: Vec<egui::Event>,
        time: Option<f64>,
    ) -> crate::UiActions {
        let mut actions = crate::UiActions::default();
        let raw = egui::RawInput {
            screen_rect: Some(screen),
            time,
            events,
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    actions = ui_state.show(ui, snapshot);
                });
        });
        actions
    }

    fn click_ui(
        ctx: &egui::Context,
        ui_state: &mut crate::NotefyUi,
        snapshot: &crate::VisualizerSnapshot<'_>,
        screen: Rect,
        pos: Pos2,
    ) -> crate::UiActions {
        let _ = run_ui_events(
            ctx,
            ui_state,
            snapshot,
            screen,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            Some(0.2),
        );
        run_ui_events(
            ctx,
            ui_state,
            snapshot,
            screen,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            Some(0.3),
        )
    }
}
