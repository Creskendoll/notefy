# Tasks: P4B — Timeline Navigation, Growing Board & FL Studio Keybinds

## Implementation
- [x] **4B.1** In `crates/notefy-ui/src/theme.rs`, add `MIN_WINDOW_SEC`, `MAX_WINDOW_SEC`, `AUTO_FRAME_MIN_SEMITONES`, `H_ZOOM_IN_FACTOR`, `H_ZOOM_OUT_FACTOR`, `H_SCROLL_FRACTION`, `SCROLLBAR_HEIGHT`, and lower `MIN_VISIBLE_SEMITONES` to `8.0` for vertical zoom.
- [x] **4B.2** In `crates/notefy-ui/src/lib.rs`, extend `NotefyViewState` with `view_start_sec`, `view_span_sec`, `follow_live`, and `last_param_window_sec`; add `NotefyUi::set_frozen(&mut self, frozen: bool, now_sec: f64)` and `NotefyUi::set_follow_live(&mut self, follow: bool)`.
- [x] **4B.3** In `crates/notefy-ui/src/timeline.rs`, implement `total_duration_sec` calculation, pure navigation helpers (`zoom_horizontal_at`, `zoom_vertical_at`, `pan_horizontal`, `zoom_to_fit`), FL Studio mouse/keyboard bindings (`Wheel`, `Shift+Wheel`, `Ctrl+Wheel`, `Alt+Wheel`, `Middle Drag`, `Ctrl+Right-Click`, `Home`, `End`, `Left`/`Right`, `Ctrl+=`/`Ctrl+-`), and the bottom horizontal scrollbar widget. Ctrl+wheel reads egui's zoom channel (`zoom_delta`), Playlist-style: down compresses (more seconds, narrower blocks), up zooms in, cursor-anchored + board-clamped.
- [x] **4B.4** In `crates/notefy-ui/src/hud.rs`, add a compact `Live` follow toggle pill (highlighted when `follow_live` is active, clickable to snap back to live when panned back).
- [x] **4B.5** In `crates/notefy-ui/examples/preview.rs`, keep the preview running smoothly with long-running synthetic notes so navigation/zooming can be tested interactively.

## Tests
- [x] **4B.6** Add unit tests in `crates/notefy-ui/src/timeline.rs` and `crates/notefy-ui/src/lib.rs`:
  - `ctrl_wheel_zoom_anchors_cursor_timestamp`
  - `shift_wheel_pans_horizontally_and_disables_follow_live`
  - `alt_wheel_zooms_vertically_within_bounds`
  - `middle_drag_pans_2d`
  - `ctrl_right_click_zooms_to_fit_notes`
  - `home_and_end_keys_jump_start_and_live`
  - `external_set_frozen_locks_render_now`
- [x] **4B.6b** Add the real-input regression `ctrl_wheel_compresses_and_zooms_horizontal_timeline` in `crates/notefy-ui/src/lib.rs`: drive actual egui `MouseWheel` (Ctrl) events through the widget for both directions; assert span grows on wheel-down / shrinks on wheel-up, live edge stays cursor-anchored, and vertical `view` + `last_param_window_sec` are unchanged.

## Verification
- [x] **4B.7** `[AGENT]` Run `cargo fmt --check`, `cargo clippy -p notefy-ui --all-targets -- -D warnings`, and `cargo test -p notefy-ui`.
- [ ] **4B.8** `[USER]` Run `cargo run -p notefy-ui --example preview` and verify all FL Studio scroll/zoom/pan/fit shortcuts and scrollbar behave smoothly.

## Definition of Done
All checkboxes ticked, `notefy-ui` tests/clippy/fmt pass on branch `p4b-timeline-navigation`, and no files outside `crates/notefy-ui/` were modified.
