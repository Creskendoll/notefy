use super::*;
use notefy_dsp::{NoteEvent, NoteInfo};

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
fn hit_test_prefers_newest_overlapping_note() {
    let r = test_rect();
    let events = [
        mk_event(1, 60, 4.0, 8.0, false),
        mk_event(2, 60, 5.0, 7.0, false),
    ];
    let pos = Pos2::new(
        time_to_x(6.0, 10.0, 10.0, r),
        midi_to_y(60.0, 48.0, 72.0, r),
    );
    assert_eq!(
        hit_test(&events, pos, 10.0, 10.0, 48.0, 72.0, r),
        Some(1),
        "the newest event in the slice must win when blocks overlap"
    );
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
        accidental_style: notefy_dsp::AccidentalStyle::Sharps,
        record_armed: true,
        loading: None,
        is_playing: false,
        reanalysis_pending_confirm: false,
        external_file_hovering: false,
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

// ---- Required navigation tests ----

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

// ---- Growing board + scrollbar ----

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

#[test]
fn scrollbar_drag_scrubs_view_start_sec() {
    let ctx = egui::Context::default();
    let mut ui = crate::NotefyUi::new();
    let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(900.0, 520.0));
    let snapshot = || crate::VisualizerSnapshot {
        current_pitch: None,
        active_note: None,
        active_notes: &[],
        events: &[],
        now_sec: 100.0,
        accidental_style: notefy_dsp::AccidentalStyle::Sharps,
        record_armed: true,
        loading: None,
        is_playing: false,
        reanalysis_pending_confirm: false,
        external_file_hovering: false,
    };

    let _ = crate::tests::run_frame_at(&ctx, &mut ui, &snapshot(), screen, vec![], Some(0.0));
    ui.state.auto_focus = false;
    ui.state.follow_live = false;
    ui.state.view_span_sec = 10.0;
    ui.state.view_start_sec = 0.0;
    let _ = crate::tests::run_frame_at(&ctx, &mut ui, &snapshot(), screen, vec![], Some(0.05));

    // The scrollbar is its own allocated strip; drag it from thumb to far right.
    let bar = ui.state.last_scrollbar_rect;
    assert!(
        bar.width() > 0.0 && bar.height() > 0.0,
        "scrollbar: {bar:?}"
    );
    let y = bar.center().y;
    let start = Pos2::new(theme::GUTTER_WIDTH + 6.0, y);
    let end = Pos2::new(bar.right() - 1.0, y);
    let primary = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    // Hover the thumb first so the scrollbar owns the press on the next frame.
    let _ = crate::tests::run_frame_at(
        &ctx,
        &mut ui,
        &snapshot(),
        screen,
        vec![egui::Event::PointerMoved(start)],
        Some(0.9),
    );
    let _ = crate::tests::run_frame_at(
        &ctx,
        &mut ui,
        &snapshot(),
        screen,
        vec![egui::Event::PointerMoved(start), primary(start, true)],
        Some(1.0),
    );
    let _ = crate::tests::run_frame_at(
        &ctx,
        &mut ui,
        &snapshot(),
        screen,
        vec![egui::Event::PointerMoved(end)],
        Some(1.1),
    );
    let _ = crate::tests::run_frame_at(
        &ctx,
        &mut ui,
        &snapshot(),
        screen,
        vec![primary(end, false)],
        Some(1.2),
    );

    // Dragged to the far right end -> max_start = 100 s total - 10 s span.
    assert!(
        (ui.state.view_start_sec - 90.0).abs() < 0.5,
        "view_start={}",
        ui.state.view_start_sec
    );
    assert!(!ui.state.follow_live);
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
fn user_zoom_survives_frames_and_long_recording_fits() {
    let ctx = egui::Context::default();
    let mut ui = crate::NotefyUi::new();
    let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(900.0, 520.0));
    let events: Vec<NoteEvent> = (0..=600)
        .map(|i| mk_event(i + 1, 60, i as f64, i as f64 + 0.5, false))
        .collect();
    let snapshot = || crate::VisualizerSnapshot {
        current_pitch: None,
        active_note: None,
        active_notes: &[],
        events: &events,
        now_sec: 600.0,
        accidental_style: notefy_dsp::AccidentalStyle::Sharps,
        record_armed: true,
        loading: None,
        is_playing: false,
        reanalysis_pending_confirm: false,
        external_file_hovering: false,
    };

    let _ = crate::tests::run_frame_at(&ctx, &mut ui, &snapshot(), screen, vec![], Some(0.0));
    // User zoom wins over later frames.
    ui.state.follow_live = false;
    ui.state.view_span_sec = 4.0;
    ui.state.view_start_sec = 100.0;
    let _ = crate::tests::run_frame_at(&ctx, &mut ui, &snapshot(), screen, vec![], Some(0.1));
    assert!((ui.state.view_span_sec - 4.0).abs() < 1e-3);
    let _ = crate::tests::run_frame_at(&ctx, &mut ui, &snapshot(), screen, vec![], Some(0.2));
    assert!((ui.state.view_span_sec - 4.0).abs() < 1e-3);

    // Zoom-to-fit a 600 s recording expands past 30 s and survives the next frames.
    apply_zoom_to_fit(&mut ui.state, &events, 600.0);
    assert!(
        ui.state.view_span_sec > 600.0,
        "span {}",
        ui.state.view_span_sec
    );
    let _ = crate::tests::run_frame_at(&ctx, &mut ui, &snapshot(), screen, vec![], Some(0.3));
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
fn note_hover_tooltip_uses_middot_separators() {
    assert_eq!(
        note_hover_text("A4", 3.5, 0.9),
        "A4 · Cents: +3.5 · Conf: 90%"
    );
    assert_eq!(
        note_hover_text("A4", f32::NAN, f32::INFINITY),
        "A4 · Cents: +0.0 · Conf: 0%"
    );
}

#[test]
fn offscreen_live_indicators_only_show_while_playhead_moves() {
    let ctx = egui::Context::default();
    let mut ui = crate::NotefyUi::new();
    let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(900.0, 520.0));
    let events = [mk_event(1, 60, 0.0, 100.0, false)];
    let snapshot = |now_sec| crate::VisualizerSnapshot {
        current_pitch: None,
        active_note: None,
        active_notes: &[],
        events: &events,
        now_sec,
        accidental_style: notefy_dsp::AccidentalStyle::Sharps,
        record_armed: true,
        loading: None,
        is_playing: false,
        reanalysis_pending_confirm: false,
        external_file_hovering: false,
    };
    ui.state.auto_focus = false;
    ui.state.follow_live = false;
    ui.state.view_start_sec = 50.0;
    ui.state.view_span_sec = 10.0;

    let _ = crate::tests::run_frame_at(&ctx, &mut ui, &snapshot(10.0), screen, vec![], Some(0.0));
    assert_eq!(ui.state.last_offscreen_rects.left, Rect::NOTHING);
    let _ = crate::tests::run_frame_at(&ctx, &mut ui, &snapshot(10.0), screen, vec![], Some(0.1));
    assert_eq!(ui.state.last_offscreen_rects.left, Rect::NOTHING);

    let _ = crate::tests::run_frame_at(&ctx, &mut ui, &snapshot(10.01), screen, vec![], Some(0.2));
    assert!(ui.state.last_offscreen_rects.left.width() > 0.0);
    let _ = crate::tests::run_frame_at(&ctx, &mut ui, &snapshot(10.01), screen, vec![], Some(0.5));
    assert_eq!(ui.state.last_offscreen_rects.left, Rect::NOTHING);

    ui.state.view_start_sec = 0.0;
    let _ = crate::tests::run_frame_at(&ctx, &mut ui, &snapshot(20.0), screen, vec![], Some(0.6));
    assert_eq!(ui.state.last_offscreen_rects.right, Rect::NOTHING);
    let _ = crate::tests::run_frame_at(&ctx, &mut ui, &snapshot(20.01), screen, vec![], Some(0.7));
    assert!(ui.state.last_offscreen_rects.right.width() > 0.0);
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
        accidental_style: notefy_dsp::AccidentalStyle::Sharps,
        record_armed: true,
        loading: None,
        is_playing: false,
        reanalysis_pending_confirm: false,
        external_file_hovering: false,
    };

    let _ = crate::tests::run_frame_at(&ctx, &mut ui, &snapshot, screen, vec![], Some(0.0));
    ui.state.follow_live = false;
    ui.state.view_start_sec = 4.0;
    ui.state.view_span_sec = 10.0;
    let _ = crate::tests::run_frame_at(&ctx, &mut ui, &snapshot, screen, vec![], Some(0.05));
    let ruler = ui.state.last_ruler_rect;
    assert!(ruler.width() > 0.0);
    assert!((ui.state.view_start_sec - 4.0).abs() < 1e-6);

    let click = ruler.center();
    let act = crate::tests::click_at(&ctx, &mut ui, &snapshot, screen, click);
    let t = act.seek_to_sec.expect("click must emit seek_to_sec");
    assert!((t - 9.0).abs() < 0.05, "seek to {t}");
    assert!(ui.state.follow_live);
    let next = crate::tests::run_frame_at(&ctx, &mut ui, &snapshot, screen, vec![], Some(0.5));
    assert!(next.seek_to_sec.is_none(), "seek must be a one-frame pulse");

    // Drag from 25% to 50% of the ruler.
    let start = Pos2::new(ruler.left() + 0.25 * ruler.width(), ruler.center().y);
    let end = Pos2::new(ruler.left() + 0.5 * ruler.width(), ruler.center().y);
    let _ = crate::tests::run_frame_at(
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
    let act = crate::tests::run_frame_at(
        &ctx,
        &mut ui,
        &snapshot,
        screen,
        vec![egui::Event::PointerMoved(end)],
        Some(1.1),
    );
    let act_release = crate::tests::run_frame_at(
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

// ---- Piano-roll note editing (headless egui) ----

fn piano_snapshot<'a>(events: &'a [NoteEvent]) -> crate::VisualizerSnapshot<'a> {
    crate::VisualizerSnapshot {
        current_pitch: None,
        active_note: None,
        active_notes: &[],
        events,
        now_sec: 10.0,
        accidental_style: notefy_dsp::AccidentalStyle::Sharps,
        record_armed: true,
        loading: None,
        is_playing: false,
        reanalysis_pending_confirm: false,
        external_file_hovering: false,
    }
}

fn piano_setup<'a>(
    events: &'a [NoteEvent],
) -> (
    egui::Context,
    crate::NotefyUi,
    Rect,
    crate::VisualizerSnapshot<'a>,
) {
    let ctx = egui::Context::default();
    let mut ui = crate::NotefyUi::new();
    let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(900.0, 520.0));
    let snapshot = piano_snapshot(events);
    let _ = crate::tests::run_frame_at(&ctx, &mut ui, &snapshot, screen, vec![], Some(0.0));
    ui.state.auto_focus = false;
    ui.state.follow_live = false;
    ui.state.manual_view = true;
    ui.state.view = (48.0, 72.0);
    ui.state.view_span_sec = 10.0;
    ui.state.view_start_sec = 0.0;
    let _ = crate::tests::run_frame_at(&ctx, &mut ui, &snapshot, screen, vec![], Some(0.05));
    assert!(ui.state.last_canvas_rect.width() > 0.0);
    (ctx, ui, screen, snapshot)
}

fn piano_pos(canvas: Rect, t: f64, midi: u8) -> Pos2 {
    Pos2::new(
        time_to_x(t, 10.0, 10.0, canvas),
        midi_to_y(midi as f32, 48.0, 72.0, canvas),
    )
}

fn piano_primary(pos: Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

fn piano_drag(
    ctx: &egui::Context,
    ui: &mut crate::NotefyUi,
    snapshot: &crate::VisualizerSnapshot<'_>,
    screen: Rect,
    start: Pos2,
    end: Pos2,
    base: f64,
) -> crate::UiActions {
    let _ = crate::tests::run_frame_at(
        ctx,
        ui,
        snapshot,
        screen,
        vec![egui::Event::PointerMoved(start)],
        Some(base),
    );
    let _ = crate::tests::run_frame_at(
        ctx,
        ui,
        snapshot,
        screen,
        vec![egui::Event::PointerMoved(start), piano_primary(start, true)],
        Some(base + 0.1),
    );
    let _ = crate::tests::run_frame_at(
        ctx,
        ui,
        snapshot,
        screen,
        vec![egui::Event::PointerMoved(end)],
        Some(base + 0.2),
    );
    crate::tests::run_frame_at(
        ctx,
        ui,
        snapshot,
        screen,
        vec![egui::Event::PointerMoved(end), piano_primary(end, false)],
        Some(base + 0.3),
    )
}

#[test]
fn piano_click_empty_creates_note() {
    let events: [NoteEvent; 0] = [];
    let (ctx, mut ui, screen, snapshot) = piano_setup(&events);
    let pos = piano_pos(ui.state.last_canvas_rect, 2.0, 60);
    let act = crate::tests::click_at(&ctx, &mut ui, &snapshot, screen, pos);
    match act.note_edit {
        Some(crate::NoteEditAction::Create {
            midi,
            start_sec,
            end_sec,
        }) => {
            assert_eq!(midi, 60);
            assert!((start_sec - 2.0).abs() < 0.05, "start={start_sec}");
            assert!((end_sec - 2.25).abs() < 0.05, "end={end_sec}");
        }
        other => panic!("expected Create, got {other:?}"),
    }
    assert_eq!(act.audition_note.map(|e| e.midi), Some(60));
}

#[test]
fn piano_drag_body_moves_note() {
    let events = [mk_event(1, 60, 2.0, 4.0, false)];
    let (ctx, mut ui, screen, snapshot) = piano_setup(&events);
    let canvas = ui.state.last_canvas_rect;
    let act = piano_drag(
        &ctx,
        &mut ui,
        &snapshot,
        screen,
        piano_pos(canvas, 3.0, 60),
        piano_pos(canvas, 4.0, 64),
        1.0,
    );
    match act.note_edit {
        Some(crate::NoteEditAction::Update {
            id,
            midi,
            start_sec,
            end_sec,
        }) => {
            assert_eq!(id, 1);
            assert_eq!(midi, 64);
            assert!((start_sec - 3.0).abs() < 0.05, "start={start_sec}");
            assert!((end_sec - 5.0).abs() < 0.05, "end={end_sec}");
        }
        other => panic!("expected Update, got {other:?}"),
    }
    assert_eq!(act.audition_note.map(|e| e.midi), Some(64));
}

#[test]
fn piano_drag_edges_resize_note_with_min_duration() {
    let events = [mk_event(1, 60, 2.0, 4.0, false)];
    let (ctx, mut ui, screen, snapshot) = piano_setup(&events);
    let canvas = ui.state.last_canvas_rect;

    // Right edge: 4.0 -> 6.0.
    let act = piano_drag(
        &ctx,
        &mut ui,
        &snapshot,
        screen,
        piano_pos(canvas, 4.0, 60),
        piano_pos(canvas, 6.0, 60),
        1.0,
    );
    match act.note_edit {
        Some(crate::NoteEditAction::Update {
            id,
            start_sec,
            end_sec,
            ..
        }) => {
            assert_eq!(id, 1);
            assert!((start_sec - 2.0).abs() < 0.05, "start={start_sec}");
            assert!((end_sec - 6.0).abs() < 0.05, "end={end_sec}");
        }
        other => panic!("expected right-edge Update, got {other:?}"),
    }

    // Left edge: 2.0 -> 3.0.
    let act = piano_drag(
        &ctx,
        &mut ui,
        &snapshot,
        screen,
        piano_pos(canvas, 2.0, 60),
        piano_pos(canvas, 3.0, 60),
        2.0,
    );
    match act.note_edit {
        Some(crate::NoteEditAction::Update {
            id,
            start_sec,
            end_sec,
            ..
        }) => {
            assert_eq!(id, 1);
            assert!((start_sec - 3.0).abs() < 0.05, "start={start_sec}");
            assert!((end_sec - 4.0).abs() < 0.05, "end={end_sec}");
        }
        other => panic!("expected left-edge Update, got {other:?}"),
    }

    // Min duration: right edge dragged before the start clamps to start + 0.020.
    let act = piano_drag(
        &ctx,
        &mut ui,
        &snapshot,
        screen,
        piano_pos(canvas, 4.0, 60),
        piano_pos(canvas, 1.0, 60),
        3.0,
    );
    match act.note_edit {
        Some(crate::NoteEditAction::Update { end_sec, .. }) => {
            assert!((end_sec - 2.02).abs() < 0.05, "end={end_sec}")
        }
        other => panic!("expected min-duration Update, got {other:?}"),
    }
}

#[test]
fn piano_drag_left_edge_on_short_note_near_zero_does_not_panic() {
    let events = [mk_event(1, 60, 0.0, 0.01, false)];
    let (ctx, mut ui, screen, snapshot) = piano_setup(&events);
    // Zoom in so the 10 ms note is wider than 14 px and edge-resizable.
    ui.state.view_span_sec = 0.5;
    ui.state.view_start_sec = 0.0;
    let canvas = ui.state.last_canvas_rect;
    let pos = |t: f64, midi: u8| {
        Pos2::new(
            time_to_x(t, 0.5, 0.5, canvas),
            midi_to_y(midi as f32, 48.0, 72.0, canvas),
        )
    };
    let act = piano_drag(
        &ctx,
        &mut ui,
        &snapshot,
        screen,
        pos(0.002, 60),
        pos(0.2, 60),
        1.0,
    );
    match act.note_edit {
        Some(crate::NoteEditAction::Update {
            id,
            start_sec,
            end_sec,
            ..
        }) => {
            assert_eq!(id, 1);
            assert!(start_sec.abs() < 0.01, "start={start_sec}");
            assert!((end_sec - 0.01).abs() < 0.01, "end={end_sec}");
        }
        other => panic!("expected left-edge Update, got {other:?}"),
    }
}

#[test]
fn piano_active_note_cannot_be_edited() {
    let events = [mk_event(1, 60, 2.0, 4.0, true)];
    let (ctx, mut ui, screen, snapshot) = piano_setup(&events);
    let canvas = ui.state.last_canvas_rect;
    let act = piano_drag(
        &ctx,
        &mut ui,
        &snapshot,
        screen,
        piano_pos(canvas, 3.0, 60),
        piano_pos(canvas, 4.0, 64),
        1.0,
    );
    assert!(
        act.note_edit.is_none(),
        "active note must not edit: {:?}",
        act.note_edit
    );
}

#[test]
fn piano_simple_click_still_auditions() {
    let events = [mk_event(1, 60, 2.0, 4.0, false)];
    let (ctx, mut ui, screen, snapshot) = piano_setup(&events);
    let pos = piano_pos(ui.state.last_canvas_rect, 3.0, 60);
    let act = crate::tests::click_at(&ctx, &mut ui, &snapshot, screen, pos);
    assert!(
        act.note_edit.is_none(),
        "click must not edit: {:?}",
        act.note_edit
    );
    assert_eq!(act.audition_note.map(|e| e.id), Some(1));
}

// ---- Ruler-corner Play/Stop icon & collapsed Piano Roll ----

fn corner_snapshot(events: &[NoteEvent], is_playing: bool) -> crate::VisualizerSnapshot<'_> {
    crate::VisualizerSnapshot {
        current_pitch: None,
        active_note: None,
        active_notes: &[],
        events,
        now_sec: 20.0,
        accidental_style: notefy_dsp::AccidentalStyle::Sharps,
        record_armed: true,
        loading: None,
        is_playing,
        reanalysis_pending_confirm: false,
        external_file_hovering: false,
    }
}

fn cursor_at(
    ctx: &egui::Context,
    ui_state: &mut crate::NotefyUi,
    snapshot: &crate::VisualizerSnapshot<'_>,
    screen: Rect,
    pos: Pos2,
) -> egui::CursorIcon {
    let mut cursor = egui::CursorIcon::Default;
    for events in [vec![egui::Event::PointerMoved(pos)], Vec::new()] {
        let raw = egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        let out = ctx.run(raw, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    let _ = ui_state.show(ui, snapshot);
                });
        });
        cursor = out.platform_output.cursor_icon;
    }
    cursor
}

#[test]
fn ruler_corner_renders_reset_and_play_icon_buttons_without_overlap() {
    let ctx = egui::Context::default();
    let mut ui = crate::NotefyUi::new();
    let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(900.0, 520.0));
    let events = [mk_event(1, 60, 0.0, 2.0, false)];
    let snapshot = |playing| corner_snapshot(&events, playing);

    let _ = crate::tests::run_frame_at(&ctx, &mut ui, &snapshot(false), screen, vec![], Some(0.0));
    let ruler = ui.state.last_ruler_rect;
    let reset = ui.state.last_reset_seek_rect;
    let play = ui.state.last_play_rect;
    assert!(ruler.width() > 0.0, "ruler canvas: {ruler:?}");

    // 3 px pad + 24 px reset + 2 px gap + 24 px play + 3 px pad = 56 px gutter.
    let gutter_left = ruler.left() - theme::GUTTER_WIDTH;
    assert!((reset.left() - gutter_left - 3.0).abs() <= 0.5);
    assert!((reset.width() - 24.0).abs() <= 0.5);
    assert!(
        (reset.height() - 16.0).abs() <= 0.5,
        "reset={reset:?} play={play:?}"
    );
    assert!((play.left() - reset.right() - 2.0).abs() <= 0.5);
    assert!((play.width() - 24.0).abs() <= 0.5);
    assert!((gutter_left + 53.0 - play.right()).abs() <= 0.5);
    assert!(!reset.intersects(play), "reset={reset:?} play={play:?}");

    assert_eq!(play_icon(false), "▶");
    assert_eq!(play_icon(true), "■");

    let act = crate::tests::click_at(&ctx, &mut ui, &snapshot(false), screen, play.center());
    assert!(act.toggle_playback, "play click must toggle playback");

    // Stop glyph + pointing-hand cursor while playing.
    let _ = crate::tests::run_frame_at(&ctx, &mut ui, &snapshot(true), screen, vec![], Some(0.1));
    let play = ui.state.last_play_rect;
    assert_eq!(
        cursor_at(&ctx, &mut ui, &snapshot(true), screen, play.center()),
        egui::CursorIcon::PointingHand
    );

    // Disabled with an empty board: no action and no pointing-hand cursor.
    let empty: [NoteEvent; 0] = [];
    let empty_snapshot = corner_snapshot(&empty, false);
    let _ = crate::tests::run_frame_at(&ctx, &mut ui, &empty_snapshot, screen, vec![], Some(0.2));
    let play = ui.state.last_play_rect;
    let act = crate::tests::click_at(&ctx, &mut ui, &empty_snapshot, screen, play.center());
    assert!(
        !act.toggle_playback,
        "disabled play button must not toggle playback"
    );
    assert_ne!(
        cursor_at(&ctx, &mut ui, &empty_snapshot, screen, play.center()),
        egui::CursorIcon::PointingHand
    );
}

#[test]
fn collapsed_piano_keeps_ruler_play_button_and_scrollbar_visible() {
    let ctx = egui::Context::default();
    let mut ui = crate::NotefyUi::new();
    let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(900.0, 520.0));
    let events = [
        mk_event(1, 60, 0.0, 10.0, false),
        mk_event(2, 64, 10.0, 20.0, false),
    ];
    let snapshot = corner_snapshot(&events, false);

    ui.set_show_piano(false);
    ui.set_show_tab(true);
    let _ = crate::tests::run_frame_at(&ctx, &mut ui, &snapshot, screen, vec![], Some(0.0));
    ui.state.auto_focus = false;
    ui.state.follow_live = false;
    ui.state.view_start_sec = 0.0;
    ui.state.view_span_sec = 10.0;
    let _ = crate::tests::run_frame_at(&ctx, &mut ui, &snapshot, screen, vec![], Some(0.1));

    assert_eq!(ui.state.last_canvas_rect, Rect::NOTHING);
    assert_eq!(ui.state.last_offscreen_rects.above, Rect::NOTHING);
    assert_eq!(ui.state.last_offscreen_rects.below, Rect::NOTHING);
    assert_eq!(ui.state.last_offscreen_rects.left, Rect::NOTHING);
    assert_eq!(ui.state.last_offscreen_rects.right, Rect::NOTHING);

    let ruler = ui.state.last_ruler_rect;
    let header = ui.state.last_piano_toggle_rect;
    let play = ui.state.last_play_rect;
    let scrollbar = ui.state.last_scrollbar_rect;
    assert!((ruler.height() - theme::RULER_HEIGHT).abs() <= 0.5);
    assert!(
        header.width() > 0.0 && header.height() > 0.0,
        "piano header={header:?}"
    );
    assert!(
        ruler.bottom() <= header.top(),
        "ruler must sit above the Piano Roll header: ruler={ruler:?} header={header:?}"
    );
    assert!(play.width() > 0.0 && play.height() > 0.0, "play={play:?}");
    assert!(scrollbar.width() > 0.0, "scrollbar={scrollbar:?}");
    assert!((scrollbar.height() - theme::SCROLLBAR_HEIGHT).abs() <= 0.5);

    let act = crate::tests::click_at(&ctx, &mut ui, &snapshot, screen, ruler.center());
    assert!(
        act.seek_to_sec.is_some(),
        "collapsed ruler must stay seekable"
    );
}

#[test]
fn collapsed_timeline_fits_exact_ruler_plus_scrollbar_height() {
    let ctx = egui::Context::default();
    let events = [mk_event(1, 60, 0.0, 10.0, false)];
    let snapshot = corner_snapshot(&events, false);
    let mut state = test_state();
    state.show_piano = false;
    let mut actions = crate::UiActions::default();
    let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(900.0, 520.0));

    let raw = egui::RawInput {
        screen_rect: Some(screen),
        ..Default::default()
    };
    let _ = ctx.run(raw, |ctx| {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                // Wave 1C allocates exactly ruler + Piano Roll header for the body and a
                // separate bottom strip for the scrollbar.
                let timeline_rect = Rect::from_min_size(
                    ui.min_rect().min,
                    egui::vec2(
                        screen.width(),
                        theme::RULER_HEIGHT + theme::PIANO_HEADER_HEIGHT,
                    ),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(timeline_rect), |ui| {
                    super::show_without_scrollbar(
                        ui,
                        &snapshot,
                        &mut state,
                        20.0,
                        1.0 / 60.0,
                        max_event_end(snapshot.events, snapshot.now_sec),
                        &mut actions,
                    );
                });
                let scrollbar_rect = Rect::from_min_size(
                    Pos2::new(0.0, screen.bottom() - theme::SCROLLBAR_HEIGHT),
                    egui::vec2(screen.width(), theme::SCROLLBAR_HEIGHT),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(scrollbar_rect), |ui| {
                    super::show_scrollbar(
                        ui,
                        &snapshot,
                        &mut state,
                        max_event_end(snapshot.events, snapshot.now_sec),
                    );
                });
            });
    });

    assert_eq!(state.last_canvas_rect, Rect::NOTHING);
    assert!(
        (state.last_ruler_rect.height() - theme::RULER_HEIGHT).abs() <= 0.5,
        "ruler={:?}",
        state.last_ruler_rect
    );
    assert!(
        state.last_piano_toggle_rect.width() > 0.0 && state.last_piano_toggle_rect.height() > 0.0,
        "piano header={:?}",
        state.last_piano_toggle_rect
    );
    assert!(
        state.last_ruler_rect.bottom() <= state.last_piano_toggle_rect.top(),
        "ruler={:?} header={:?}",
        state.last_ruler_rect,
        state.last_piano_toggle_rect
    );
    assert!(
        (state.last_scrollbar_rect.height() - theme::SCROLLBAR_HEIGHT).abs() <= 0.5,
        "scrollbar={:?}",
        state.last_scrollbar_rect
    );
}

#[test]
fn show_without_scrollbar_and_show_scrollbar_render_separately() {
    let ctx = egui::Context::default();
    let events = [mk_event(1, 60, 0.0, 10.0, false)];
    let snapshot = corner_snapshot(&events, false);
    let mut state = test_state();
    let mut actions = crate::UiActions::default();
    let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(900.0, 520.0));
    let mut body_rect = Rect::NOTHING;

    let raw = egui::RawInput {
        screen_rect: Some(screen),
        ..Default::default()
    };
    let _ = ctx.run(raw, |ctx| {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                // Wave 1C renders the body above the Guitar Tab and the scrollbar below it.
                body_rect =
                    Rect::from_min_size(ui.min_rect().min, egui::vec2(screen.width(), 200.0));
                ui.scope_builder(egui::UiBuilder::new().max_rect(body_rect), |ui| {
                    super::show_without_scrollbar(
                        ui,
                        &snapshot,
                        &mut state,
                        20.0,
                        1.0 / 60.0,
                        max_event_end(snapshot.events, snapshot.now_sec),
                        &mut actions,
                    );
                });
                let bar_rect = Rect::from_min_size(
                    body_rect.left_bottom(),
                    egui::vec2(screen.width(), theme::SCROLLBAR_HEIGHT),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(bar_rect), |ui| {
                    super::show_scrollbar(
                        ui,
                        &snapshot,
                        &mut state,
                        max_event_end(snapshot.events, snapshot.now_sec),
                    );
                });
            });
    });

    assert!(
        (state.last_ruler_rect.height() - theme::RULER_HEIGHT).abs() <= 0.5,
        "ruler={:?}",
        state.last_ruler_rect
    );
    assert!(
        state.last_ruler_rect.bottom() <= state.last_piano_toggle_rect.top(),
        "ruler={:?} header={:?}",
        state.last_ruler_rect,
        state.last_piano_toggle_rect
    );
    assert!(
        state.last_canvas_rect.height() > 0.0,
        "canvas={:?}",
        state.last_canvas_rect
    );
    assert!(
        (state.last_canvas_rect.bottom() - body_rect.bottom()).abs() <= 0.5,
        "canvas={:?} body={body_rect:?}",
        state.last_canvas_rect
    );
    assert!(
        (state.last_scrollbar_rect.height() - theme::SCROLLBAR_HEIGHT).abs() <= 0.5,
        "scrollbar={:?}",
        state.last_scrollbar_rect
    );
    assert!(
        (state.last_scrollbar_rect.top() - body_rect.bottom()).abs() <= 0.5,
        "scrollbar must start below the body: scrollbar={:?} body={body_rect:?}",
        state.last_scrollbar_rect
    );
}

#[test]
fn collapsed_piano_tiny_viewport_does_not_panic() {
    let ctx = egui::Context::default();
    let mut ui = crate::NotefyUi::new();
    let empty: [NoteEvent; 0] = [];
    let snapshot = corner_snapshot(&empty, false);
    ui.set_show_piano(false);

    for (w, h) in [(900.0, 90.0), (120.0, 80.0), (56.0, 60.0)] {
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(w, h));
        let _ = crate::tests::run_frame_at(&ctx, &mut ui, &snapshot, screen, vec![], Some(0.0));
        let _ = crate::tests::run_frame_at(&ctx, &mut ui, &snapshot, screen, vec![], Some(0.1));
    }
}

// ---- Timeline edge cases: tiny height, long span, active-note delete guard ----

fn render_shapes(
    ctx: &egui::Context,
    ui_state: &mut crate::NotefyUi,
    snapshot: &crate::VisualizerSnapshot<'_>,
    screen: Rect,
) -> Vec<egui::Shape> {
    fn flatten(shape: egui::Shape, out: &mut Vec<egui::Shape>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.into_iter().for_each(|s| flatten(s, out)),
            other => out.push(other),
        }
    }
    let raw = egui::RawInput {
        screen_rect: Some(screen),
        ..Default::default()
    };
    let out = ctx.run(raw, |ctx| {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let _ = ui_state.show(ui, snapshot);
            });
    });
    let mut shapes = Vec::new();
    for clipped in out.shapes {
        flatten(clipped.shape, &mut shapes);
    }
    shapes
}

#[test]
fn tiny_height_with_show_piano_keeps_ruler_and_play_button() {
    let ctx = egui::Context::default();
    let events = [mk_event(1, 60, 0.0, 10.0, false)];
    let snapshot = corner_snapshot(&events, false);
    let mut state = test_state();
    let mut actions = crate::UiActions::default();
    let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(900.0, 520.0));

    let raw = egui::RawInput {
        screen_rect: Some(screen),
        ..Default::default()
    };
    let _ = ctx.run(raw, |ctx| {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                // Exactly one ruler height plus 1 px: no room left for the piano canvas.
                let timeline_rect = Rect::from_min_size(ui.min_rect().min, egui::vec2(900.0, 23.0));
                ui.scope_builder(egui::UiBuilder::new().max_rect(timeline_rect), |ui| {
                    super::show_without_scrollbar(
                        ui,
                        &snapshot,
                        &mut state,
                        20.0,
                        1.0 / 60.0,
                        max_event_end(snapshot.events, snapshot.now_sec),
                        &mut actions,
                    );
                });
            });
    });

    assert!(
        (state.last_ruler_rect.height() - theme::RULER_HEIGHT).abs() <= 0.5,
        "ruler={:?}",
        state.last_ruler_rect
    );
    assert!(
        state.last_play_rect.width() > 0.0 && state.last_play_rect.height() > 0.0,
        "play={:?}",
        state.last_play_rect
    );
    assert_eq!(state.last_canvas_rect, Rect::NOTHING);
}

#[test]
fn long_span_1000s_renders_grid_lines_past_512s() {
    let ctx = egui::Context::default();
    let mut ui = crate::NotefyUi::new();
    let events = [mk_event(1, 60, 0.0, 10.0, false)];
    let snapshot = corner_snapshot(&events, false);
    let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(900.0, 520.0));

    let _ = crate::tests::run_frame_at(&ctx, &mut ui, &snapshot, screen, vec![], Some(0.0));
    ui.state.auto_focus = false;
    ui.state.follow_live = false;
    ui.state.view_start_sec = 0.0;
    ui.state.view_span_sec = 1000.0;
    let shapes = render_shapes(&ctx, &mut ui, &snapshot, screen);

    let canvas = ui.state.last_canvas_rect;
    assert!(canvas.width() > 0.0, "canvas={canvas:?}");
    let past_512 = time_to_x(512.0, 1000.0, 1000.0, canvas);
    let grid_past_512 = shapes.iter().any(|shape| match shape {
        egui::Shape::LineSegment { points, .. } => {
            let [a, b] = points;
            (a.x - b.x).abs() < 0.5
                && a.x > past_512
                && a.y <= canvas.top() + 1.0
                && b.y >= canvas.bottom() - 1.0
        }
        _ => false,
    });
    assert!(
        grid_past_512,
        "expected a vertical grid line past 512 s on a 1000 s span"
    );
}

#[test]
fn right_click_active_note_does_not_delete() {
    let events = [mk_event(1, 60, 2.0, 4.0, true)];
    let (ctx, mut ui, screen, snapshot) = piano_setup(&events);
    let pos = piano_pos(ui.state.last_canvas_rect, 3.0, 60);
    let secondary = |pressed| egui::Event::PointerButton {
        pos,
        button: PointerButton::Secondary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };

    let pressed_act = crate::tests::run_frame_at(
        &ctx,
        &mut ui,
        &snapshot,
        screen,
        vec![egui::Event::PointerMoved(pos), secondary(true)],
        Some(1.0),
    );
    let released_act = crate::tests::run_frame_at(
        &ctx,
        &mut ui,
        &snapshot,
        screen,
        vec![secondary(false)],
        Some(1.1),
    );

    assert_eq!(pressed_act.delete_note_id, None);
    assert_eq!(released_act.delete_note_id, None);
}
