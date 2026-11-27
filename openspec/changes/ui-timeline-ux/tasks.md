# Tasks: ui-timeline-ux — Seek Bar Drag/Reset, Active Row Color, Off-Screen Indicators & Auto-Focus Camera

## 1. Active Row Color & Seek Bar Drag / Reset Button

- [ ] 1.1 In `crates/notefy-ui/src/timeline.rs`, add `active_row_colors()` returning `(theme::ACCENT.gamma_multiply(0.10), theme::ACCENT.gamma_multiply(0.25))`, update `paint_active_row` to use it (keeping active note blocks `theme::ACTIVE_NOTE`), and add unit test `active_row_colors_use_seek_bar_accent`. Verify `cargo test -p notefy-ui active_row_colors_use_seek_bar_accent` passes.
- [ ] 1.2 In `crates/notefy-ui/src/lib.rs` (`NotefyViewState`) and `crates/notefy-ui/src/timeline.rs`, add `dragging_ruler: bool` + `#[cfg(test)] last_reset_seek_rect: egui::Rect`, update ruler drag handling so primary drags started inside `ruler_canvas` continue updating `seek_to_sec` from pointer X even when pointer Y leaves the ruler row, and add the `"|<"` reset-to-start button in the `48×22` px ruler gutter corner. Add tests `ruler_drag_continues_outside_ruler_row_and_clamps` and `reset_seek_button_emits_zero_and_scrolls_to_start` in `crates/notefy-ui/src/lib.rs`. Verify `cargo test -p notefy-ui` passes.

## 2. Off-Screen Active Note Indicators

- [ ] 2.1 In `crates/notefy-ui/src/timeline.rs`, add `OffscreenSummary`, `#[cfg(test)] OffscreenIndicatorRects`, and `compute_offscreen(...)`, render clickable directional edge pills (`▲ <note>`, `▼ <note>`, `◀ Live`, `Live ▶`) on `canvas_rect` when active notes are outside the viewport, and jump the view on click. Add unit test `compute_offscreen_detects_above_below_left_right_and_none` in `timeline.rs` and UI test `offscreen_indicator_renders_and_click_jumps_to_note` in `lib.rs`. Verify `cargo test -p notefy-ui` passes.

## 3. Top-Bar Auto-Focus Camera Toggle

- [ ] 3.1 In `crates/notefy-ui/src/lib.rs`, add `auto_focus: bool` (default `true`) to `NotefyViewState`, expose `NotefyUi::auto_focus()` / `set_auto_focus(bool)`, and render the `"Auto-Focus"` toggle button in `draw_menu_bar`. In `crates/notefy-ui/src/timeline.rs`, implement `apply_auto_focus(...)` and clear `state.auto_focus = false` on all manual camera navigation paths. Add `apply_auto_focus_expands_span_for_long_active_note` in `timeline.rs` and `auto_focus_top_bar_button_toggles_and_manual_scroll_disables_it` in `lib.rs`. Verify `cargo test -p notefy-ui` passes.

## Manual Validation Checkpoint

- [ ] `[AGENT]` Run `cargo run -p notefy-ui --example preview` and verify:
  - Dragging from the time ruler down into the note canvas smoothly scrubs the seek bar.
  - Clicking `|<` resets the seek bar to `0:00`.
  - Active note row highlight is sky blue (matching the seek bar), while the active note block stays amber.
  - Scrolling away from the active note shows directional edge pills (`▲`/`▼`/`◀`/`▶`), and clicking them jumps back.
  - `"Auto-Focus"` in the top bar toggles cleanly and frames new notes automatically.
- [ ] `[USER]` Verify all four timeline UX behaviors in FL Studio / standalone.
- [ ] `[AGENT]` Run all workspace checks:
  - `cargo fmt --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - `powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1`

## Definition of Done

- Every task checkbox above is ticked.
- All `AGENTS.md` Section 2 workspace checks pass on the branch.
- Final report lists files changed, verification output, and remaining `[USER]` manual tests.
