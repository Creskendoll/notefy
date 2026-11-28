# Design: cleanup-ui

`notefy-ui` stays `egui 0.31` + `notefy-dsp` only; no `nih_plug`.

## Decision 1: Where to cut `timeline.rs`

Cut by job, not by line count:

- **viewport.rs (pure, no `egui::Painter`/`Ui`):** `clamp_span`, `sanitize_range`, `row_height`, `max_event_end`, `total_duration_sec`, `max_start_sec`, `clamp_view_start`, `time_to_x`, `x_to_time`, `max_span_sec`, `apply_follow_playhead`, `apply_auto_focus`, `ruler_tick_step`, `ruler_label`, `midi_to_y`, `visible_events`, zoom/pan/scroll/key functions, `zoom_to_fit`, `scrollbar_thumb_rect`, `auto_frame`, `midi_row_rect`, `OffscreenSummary`, `compute_offscreen`, `event_rect`, `hit_test*`.
- **timeline.rs (painting):** `paint_active_row`, `paint_drop_overlay`, `paint_offscreen_pill`, `OffscreenIndicatorRects` (cfg(test)), `is_black_key`, `show()`.

Functions that take `&mut NotefyViewState` stay in `viewport.rs`; they don't touch egui drawing. If a function turns out to need `egui::Painter`, it stays in `timeline.rs`. Re-export so `crate::timeline::{visible_events, ...}` paths used by `lib.rs` and tests don't change.

## Decision 2: Test files without new test API

`#[cfg(test)] mod tests;` in `lib.rs` and `timeline.rs` points at `src/tests.rs` and `src/timeline/tests.rs`. Both are children of the crate, so they keep access to `pub(crate)` items and the `#[cfg(test)]` rect fields (`last_canvas_rect`, `last_offscreen_rects`, ...), so nothing becomes `pub`. `hud.rs` tests use `crate::tests::run_frame`.

## Decision 3: Field removal order

1. Delete the two fields in `VisualizerSnapshot`.
2. Fix compile errors in `notefy-ui` (tests, `preview.rs`).
3. In `notefy-plugin/src/pipeline.rs`: drop the two literal lines in `snapshot()`, the `window_sec` field + `DEFAULT_WINDOW_SEC`, `window_sec()`/`set_window_sec()`, and the test that asserts on them (around `pipeline.rs:1251-1265`).
4. Delete the UI test `window_sec_does_not_override_user_zoom_and_long_recording_fits`' `window_sec` parameter (keep its zoom assertions: user zoom wins, long recording fits).

## Decision 4: New tests only for real gaps

Before adding, list the existing tests (`cargo test -p notefy-ui -- --list`). Add only what no test already exercises: scrollbar drag scrubs `view_start_sec`; clicking the below/left/right off-screen badge jumps the view; `hit_test` prefers the newest overlapping note.

## Risks

- **[Risk] Re-export hides a missed item** → `cargo clippy --workspace --all-targets -- -D warnings` catches unused/missing imports on Windows; Linux CI catches the rest (push after this change).
- **[Risk] Test names change on move** → compare `-- --list` before and after; only `active_row_colors_use_seek_bar_accent` and the `window_sec` test may disappear.
