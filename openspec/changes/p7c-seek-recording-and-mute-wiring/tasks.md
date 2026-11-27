# Tasks: P7C — Seek-Bar Recording, Left-Anchored Playback & Mute-Safe Persistence Wiring

## 1. Timeline-Anchored Recording, Seek Punch-In & Mute-Safe Persistence (`pipeline.rs`)

- [ ] 1.1 In `crates/notefy-plugin/src/pipeline.rs`, add `playhead_sec`, `record_anchor_playhead_sec`, `record_anchor_raw_samples`, and `pending_punch_in` to `UiPipeline`. Remap incoming `PitchEstimate.timestamp_samples` relative to `record_anchor_raw_samples` starting at `playhead_sec` (default `0.0`) so playback recording always starts from `0.0` (or the seek position) rather than mid-timeline. Add unit test `recording_starts_at_zero_even_after_idle_or_reset`, verified by `cargo test -p notefy-plugin`.
- [ ] 1.2 In `crates/notefy-plugin/src/pipeline.rs`, update `pump_at()` so epoch changes (`Plugin::reset()`, mute/bypass) and `just_opened` (editor reopen) drain stale ring items, call `tracker.finish(&mut history)`, update `sample_rate` / reset `tracker`, and reset `record_anchor_raw_samples = None` WITHOUT calling `history.reset()` or `clear_clip()`. Update `epoch_change_clears_state_and_updates_sample_rate` and `reopen_discards_stale_frames` (renaming/adding `mute_reset_and_reopen_preserve_recorded_notes`) and verify with `cargo test -p notefy-plugin`.
- [ ] 1.3 In `crates/notefy-plugin/src/pipeline.rs`, implement `pub fn seek_to(&mut self, target_sec: f64)`: clamps `>= 0.0`, finishes/resets tracker, moves `playhead_sec = target`, clears `record_anchor_raw_samples`, and sets `pending_punch_in = true` so the next incoming playback frame calls `history.truncate_from(playhead_sec)`. Reset `playhead_sec = 0.0` on `Clear` and `load_analyzed_clip`. Return `self.playhead_sec` in `snapshot().now_sec`. Add unit tests `seek_to_moves_playhead_without_erasing_until_playback` and `seek_to_and_record_punches_in_at_target_time`, verified by `cargo test -p notefy-plugin`.

## 2. Editor Wiring & Shim Cleanup (`editor.rs`, `notefy-ui/src/lib.rs`)

- [ ] 2.1 In `crates/notefy-plugin/src/editor.rs`, remove the `state.ui.set_frozen(...)` call, call `state.ui.set_show_confidence_meter(state.params.show_confidence_meter.value())` before `state.ui.show`, and forward `actions.seek_to_sec` to `pipeline.seek_to(sec)`. Verify with `cargo test -p notefy-plugin`.
- [ ] 2.2 In `crates/notefy-ui/src/lib.rs`, remove the temporary `is_frozen`, `set_frozen`, and `set_follow_live` shims left over from `p7a`. Verify with `cargo test --workspace`.

## 3. Verification & Manual Validation Checkpoint

- [ ] 3.1 `[AGENT]` Run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `scripts/check-isolation.ps1` (or `scripts/check-isolation.sh`), and `cargo xtask bundle notefy-plugin --release`. Confirm all automated tests (including `assert_no_alloc` real-time tests) pass.
- [ ] 3.2 `[USER]` FL Studio acceptance test on Windows (load updated `Notefy.vst3` on a mixer track):
  1. Confirm confidence meter is hidden by default; enable `"Show Confidence Meter"` in Settings and verify it appears directly beneath the note pitch bar.
  2. Open `File` menu and verify `Open Audio...` and `Export MIDI...` work as expected; confirm no inline `Open`, `MIDI`, `Freeze`, or `Live` buttons exist in the HUD.
  3. Hover over a recorded note block and confirm no relative time/duration text is shown.
  4. Press Play in FL Studio and confirm recorded notes start from the beginning (left edge) of the timeline, matching opening an audio file.
  5. Mute and unmute the plugin on the FL Studio channel rack / mixer slot and confirm all recorded notes stay intact.
  6. Drag the top seek bar playhead back to an earlier timestamp, press Play, and confirm recording takes place starting from the new seek bar position.
  7. Open Settings and confirm `"Timeline Window"` is gone, `"Sync Transport"` is enabled by default, and `"Accidentals"` remains with a helpful tooltip.

## Definition of Done

Per `openspec/PLAN.md` §Parallel Execution Protocol: all `[AGENT]` checkboxes are ticked, all workspace checks and bundle build pass on branch `p7c-seek-recording-and-mute-wiring`, and the final report lists files changed, deviations from `CONTRACTS.md` (none), workarounds cleaned up, and the `[USER]` FL Studio acceptance steps above.
