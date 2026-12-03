//! Pure geometry, zoom/pan, auto-framing, scrollbar and hit-testing math for the timeline.
//!
//! No `egui::Painter`/`Ui` here: everything is unit-testable without drawing.

use egui::{Pos2, Rect};
use notefy_dsp::{NoteEvent, NoteInfo};

use crate::{theme, NotefyViewState};

pub const NOTE_EDGE_GRAB_PX: f32 = 6.0;
pub const NOTE_MIN_RESIZE_WIDTH_PX: f32 = 14.0;
pub const DEFAULT_NEW_NOTE_SEC: f64 = 0.25;
pub const MIN_EDIT_NOTE_SEC: f64 = 0.020;
pub const DRAG_THRESHOLD_PX: f32 = 4.0;

// ---- span / time sanitizing -------------------------------------------------

/// Clamp horizontal span to `[MIN_WINDOW_SEC, MAX_WINDOW_SEC]`; invalid -> default.
pub(crate) fn clamp_span(span: f32) -> f32 {
    if span.is_finite() {
        span.clamp(theme::MIN_WINDOW_SEC, theme::MAX_WINDOW_SEC)
    } else {
        theme::DEFAULT_WINDOW_SEC
    }
}

pub(crate) fn sanitize_range(lo: f32, hi: f32) -> (f32, f32) {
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

pub(crate) fn finite_or(v: f64, fallback: f64) -> f64 {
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
pub(crate) fn ruler_tick_step(px_per_sec: f32) -> f64 {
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
pub(crate) fn ruler_label(t: f64, step: f64) -> String {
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

/// Exact inverse of `midi_to_y`, rounded to nearest and clamped to `0..=127`.
pub fn y_to_midi(y: f32, rect: Rect, lo_midi: f32, hi_midi: f32) -> u8 {
    let (lo, hi) = sanitize_range(lo_midi, hi_midi);
    if !y.is_finite() || !rect.height().is_finite() || rect.height() <= 0.0 {
        return ((lo + hi) * 0.5).round().clamp(0.0, 127.0) as u8;
    }
    let rows = (hi - lo) + 1.0;
    let t = (rect.bottom() - y) / rect.height();
    (lo - 0.5 + t * rows).round().clamp(0.0, 127.0) as u8
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteHitZone {
    Body,
    LeftEdge,
    RightEdge,
}

/// Which part of a note block `pos` hits; `None` outside `note_rect`.
pub fn hit_test_note_zone(pos: Pos2, note_rect: Rect) -> Option<NoteHitZone> {
    if !note_rect.contains(pos) {
        return None;
    }
    if note_rect.width() <= NOTE_MIN_RESIZE_WIDTH_PX {
        return Some(NoteHitZone::Body);
    }
    if pos.x - note_rect.min.x <= NOTE_EDGE_GRAB_PX {
        return Some(NoteHitZone::LeftEdge);
    }
    if note_rect.max.x - pos.x <= NOTE_EDGE_GRAB_PX {
        return Some(NoteHitZone::RightEdge);
    }
    Some(NoteHitZone::Body)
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
    apply_horizontal_zoom(state, factor, 0.5, render_now, max_event_end_sec);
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
pub(crate) fn active_row_midis<'a>(
    active_notes: &'a [NoteInfo],
    active_note: Option<NoteInfo>,
) -> impl Iterator<Item = u8> + 'a {
    active_notes.iter().map(|n| n.midi).chain(
        active_note
            .filter(|_| active_notes.is_empty())
            .map(|n| n.midi),
    )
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
pub(crate) fn event_rect(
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

#[cfg(test)]
mod viewport_tests {
    use super::*;

    fn vp_rect() -> Rect {
        Rect::from_min_size(Pos2::new(48.0, 120.0), egui::vec2(800.0, 400.0))
    }

    #[test]
    fn y_to_midi_roundtrips_midi_to_y() {
        let r = vp_rect();
        for midi in 48..=72u8 {
            let y = midi_to_y(midi as f32, 48.0, 72.0, r);
            assert_eq!(y_to_midi(y, r, 48.0, 72.0), midi);
        }
    }

    #[test]
    fn y_to_midi_clamps_to_0_127() {
        let r = vp_rect();
        assert_eq!(y_to_midi(r.top() - 1_000_000.0, r, 48.0, 72.0), 127);
        assert_eq!(y_to_midi(r.bottom() + 1_000_000.0, r, 48.0, 72.0), 0);
        assert!(y_to_midi(f32::NAN, r, 48.0, 72.0) <= 127);
    }

    #[test]
    fn hit_test_note_zone_edges_and_body() {
        let rect = Rect::from_min_size(Pos2::new(100.0, 0.0), egui::vec2(100.0, 20.0));
        assert_eq!(
            hit_test_note_zone(Pos2::new(100.0, 10.0), rect),
            Some(NoteHitZone::LeftEdge)
        );
        assert_eq!(
            hit_test_note_zone(Pos2::new(106.0, 10.0), rect),
            Some(NoteHitZone::LeftEdge)
        );
        assert_eq!(
            hit_test_note_zone(Pos2::new(200.0, 10.0), rect),
            Some(NoteHitZone::RightEdge)
        );
        assert_eq!(
            hit_test_note_zone(Pos2::new(194.0, 10.0), rect),
            Some(NoteHitZone::RightEdge)
        );
        assert_eq!(
            hit_test_note_zone(Pos2::new(150.0, 10.0), rect),
            Some(NoteHitZone::Body)
        );
        assert_eq!(hit_test_note_zone(Pos2::new(99.0, 10.0), rect), None);
    }

    #[test]
    fn hit_test_note_zone_narrow_note_is_body_only() {
        let rect = Rect::from_min_size(Pos2::new(100.0, 0.0), egui::vec2(14.0, 20.0));
        assert_eq!(
            hit_test_note_zone(Pos2::new(100.0, 10.0), rect),
            Some(NoteHitZone::Body)
        );
        assert_eq!(
            hit_test_note_zone(Pos2::new(114.0, 10.0), rect),
            Some(NoteHitZone::Body)
        );
    }
}
