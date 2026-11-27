# Tasks: plugin-follow-host-and-settings — Top-Bar "Follow Host" Toggle, Auto-Record / 5s Silence Stop & Settings Reorder

## 1. Top-Bar "Follow Host" Button in `notefy-ui`

- [x] 1.1 In `crates/notefy-ui/src/lib.rs`, add `pub follow_host: bool` to `VisualizerSnapshot`, `pub toggle_follow_host: bool` to `UiActions`, and render the `"Follow Host"` toggle button in `draw_menu_bar` (recording its rect on `MenuRects`). Update `VisualizerSnapshot` literals in `crates/notefy-ui/src/lib.rs` tests and `crates/notefy-ui/examples/preview.rs`, and add `follow_host_button_emits_one_frame_toggle_pulse`. Verify `cargo test -p notefy-ui` passes.

## 2. Parameter Name, Settings Reorder & Editor Wiring

- [x] 2.1 In `crates/notefy-plugin/src/params.rs`, rename the display string of `sync_transport` to `"Follow Host"` (keeping `#[id = "sync_transport"]` unchanged) and update `param_ids_defaults_ranges_are_stable`. In `crates/notefy-plugin/src/settings.rs`, remove the `"Sync Transport"` row, reorder the remaining 7 settings to `SETTINGS_ORDER`, call `pipeline.set_follow_host(params.sync_transport.value())` in `sync_pipeline`, and add `settings_order_matches_priority_list`. Verify `cargo test -p notefy-plugin params::tests settings::tests` passes.
- [x] 2.2 In `crates/notefy-plugin/src/editor.rs`, handle `actions.toggle_follow_host` via `ParamSetter` on `state.params.sync_transport` and re-sync `pipeline`. Verify `cargo check -p notefy-plugin --all-targets` succeeds.

## 3. Free-Play Auto-Record & 5s Silence Auto-Stop in `UiPipeline`

- [x] 3.1 In `crates/notefy-plugin/src/pipeline.rs`, add `AUTO_STOP_SILENCE_SEC = 5.0`, `follow_host` / `auto_recording` / `last_active_playhead_sec` / `silence_since_sec` state, `set_follow_host` / `follow_host`, and implement note-triggered start + 5-second silence auto-stop with trailing-silence trim in `pump_at` (plus state resets on epoch/seek/clip/clear/stall and `follow_host` in `snapshot()`).
- [x] 3.2 Add unit tests `free_play_silence_does_not_advance_playhead`, `free_play_auto_starts_on_note_and_auto_stops_after_5s_silence_trimming_tail`, `free_play_short_silence_under_5s_keeps_recording`, and `free_play_next_note_after_auto_stop_appends_at_last_note_end` in `crates/notefy-plugin/src/pipeline.rs`. Verify `cargo test -p notefy-plugin` passes.

## Manual Validation Checkpoint

- [x] `[AGENT]` Build bundles and run standalone smoke check:
  `cargo xtask bundle notefy-plugin --release`
  `cargo run -p notefy-plugin -- --backend dummy`
- [ ] `[USER]` In FL Studio / standalone:
  - Toggle `"Follow Host"` off at the top of the window; verify silence does not move the playhead.
  - Play a phrase, stop for > 5 seconds, verify recording stops and trailing silence is trimmed, then play again and verify the new phrase appends cleanly.
  - Open Settings and verify the 7 controls appear in priority order (`Max Voices` first, `A4 Reference` last) with no `"Sync Transport"` row.
- [x] `[AGENT]` Run all workspace checks:
  - `cargo fmt --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - `powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1`

## Definition of Done

- Every task checkbox above is ticked.
- All `AGENTS.md` Section 2 workspace checks pass on the branch.
- Final report lists files changed, verification output, and remaining `[USER]` manual tests.
