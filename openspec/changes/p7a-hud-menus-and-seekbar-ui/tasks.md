# Tasks: P7A — HUD Menus, Confidence Meter Relocation, Hover Cleanup & Playlist Seek Bar UI

## 1. Public API & Top `File` Submenu

- [ ] 1.1 In `crates/notefy-ui/src/theme.rs`, add `pub const MENU_BAR_HEIGHT: f32 = 24.0;` and `pub const RULER_HEIGHT: f32 = 22.0;`. Verify with `cargo check -p notefy-ui`.
- [ ] 1.2 In `crates/notefy-ui/src/lib.rs`, add `pub seek_to_sec: Option<f64>` to `UiActions` (default `None`), add `show_confidence_meter: bool` (default `false`) to `NotefyViewState`, add `NotefyUi::set_show_confidence_meter(&mut self, show: bool)` and `NotefyUi::show_confidence_meter(&self) -> bool`, and keep `is_frozen` / `set_frozen` / `set_follow_live` as temporary compatibility shims for `notefy-plugin`. Render the top `egui::menu::bar` with `File` -> `Open Audio...` and `Export MIDI...` (disabled when `snapshot.events.is_empty()`). Add unit tests `file_menu_open_audio_emits_action` and `file_menu_export_midi_disabled_when_empty_and_enabled_with_events` in `crates/notefy-ui/src/lib.rs`, verified by `cargo test -p notefy-ui`.

## 2. HUD Cleanup & Opt-In Confidence Meter Under Pitch Bar

- [ ] 2.1 In `crates/notefy-ui/src/hud.rs`, remove the inline `Open`, `MIDI`, `Freeze`, and `Live` buttons and `paint_signal_meters` from `draw_right_controls`, keeping only `Clear` and `#`/`b` (reducing `controls_w` to `96.0 px`). Verify `actions_are_one_frame_pulses` passes via `cargo test -p notefy-ui`.
- [ ] 2.2 In `crates/notefy-ui/src/hud.rs`, update `paint_tuning_bar` to accept `show_confidence_meter: bool`: omit the confidence meter when `false` (default) and render a compact `"CONF"` bar directly beneath the `-50c / 0 / +50c` scale labels in `center_rect` when `true`, sanitizing non-finite values. Add unit test `confidence_meter_hidden_by_default_and_toggles_cleanly` in `crates/notefy-ui/src/lib.rs`, verified by `cargo test -p notefy-ui`.

## 3. FL Studio-Style Seek Bar, Left-Anchored Viewport, Unbounded Zoom & Hover Cleanup

- [ ] 3.1 In `crates/notefy-ui/src/timeline.rs`, remove the `{rel_start:.2} s -> {rel_end:.2} s ({dur_ms} ms)` time line from the note hover tooltip (`notefy_note_tooltip`), keeping only the note label and `Cents` / `Conf`. Verify with `cargo test -p notefy-ui`.
- [ ] 3.2 In `crates/notefy-ui/src/timeline.rs`, remove the `snapshot.window_sec` override block and compute dynamic max horizontal zoom span as `total_duration_sec.max(theme::MAX_WINDOW_SEC as f64) as f32` so recordings of arbitrary duration can be zoomed out completely. Add unit test `window_sec_does_not_override_user_zoom_and_long_recording_fits`, verified by `cargo test -p notefy-ui`.
- [ ] 3.3 In `crates/notefy-ui/src/timeline.rs`, add `x_to_time`, reserve the top `RULER_HEIGHT` seek bar strip above `canvas_rect` with time ticks (`m:ss`), paint the playhead handle and vertical playhead line at `time_to_x(snapshot.now_sec, ...)`, emit `seek_to_sec` on click/drag, and keep `view_start_sec` anchored at `0.0` until `playhead_sec` exceeds the visible right edge. Add unit tests `seek_bar_click_and_drag_emits_seek_to_sec`, `playback_starts_from_left_edge_and_auto_scrolls_past_right_edge`, and `x_to_time_handles_edges_and_nan`, and update `crates/notefy-ui/examples/preview.rs` to handle `seek_to_sec` and toggle confidence meter visibility. Verify with `cargo test -p notefy-ui`.

## 4. Verification & Manual Validation Checkpoint

- [ ] 4.1 `[AGENT]` Run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `scripts/check-isolation.ps1` (or `scripts/check-isolation.sh`). Confirm zero warnings and zero `nih_plug` dependencies in `notefy-ui`.
- [ ] 4.2 `[AGENT]` Launch `cargo run -p notefy-ui --example preview` (or verify headless render tests) and confirm: `File` menu shows `Open Audio...` and `Export MIDI...`; confidence meter is hidden by default; no `Freeze` or `Live` buttons appear; seek bar is visible at top of timeline; note hover shows only note name + cents/conf.

## Definition of Done

Per `openspec/PLAN.md` §Parallel Execution Protocol: all checkboxes above are ticked, all workspace checks pass on branch `p7a-hud-menus-and-seekbar-ui`, no files outside `crates/notefy-ui/` were modified, and the final report lists files changed, deviations from `CONTRACTS.md` (none), temporary `set_frozen`/`set_follow_live` shims for `p7c` to clean up, and any remaining `[USER]` checks.
