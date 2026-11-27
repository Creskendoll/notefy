# Tasks: P7B — Settings Cleanup, Transport-First Default & History Punch-In Helper

## 1. Chronological Punch-In Helper in `notefy-dsp`

- [ ] 1.1 In `crates/notefy-dsp/src/history.rs`, implement `pub fn truncate_from(&mut self, time_sec: f64)` to drop events starting at or after `time_sec`, trim any event spanning `time_sec` to `end_sec = time_sec, is_active = false`, ignore non-finite inputs, and clamp negative inputs to `0.0`. Add unit tests `truncate_from_drops_later_and_trims_spanning_event`, `truncate_from_zero_and_negative_clears_all`, and `truncate_from_nan_is_noop`, verified by `cargo test -p notefy-dsp`.

## 2. Host Parameters Cleanup (`notefy-plugin/src/params.rs`)

- [ ] 2.1 In `crates/notefy-plugin/src/params.rs`, remove `timeline_window_sec` (`window_sec`), add `#[id = "show_confidence"] pub show_confidence_meter: BoolParam` (default `false`, name `"Show Confidence Meter"`), and change `sync_transport` default from `false` to `true`. Keep `accidental_style` (`"Accidentals"`, default `Sharps`). Update `NotefyParams::new`, `with_test_values`, and `with_sync_transport(bool)` helper.
- [ ] 2.2 Update unit tests `param_ids_defaults_ranges_are_stable` and `params_state_roundtrip` in `crates/notefy-plugin/src/params.rs`, plus the affected test call sites in `crates/notefy-plugin/src/lib.rs` (`process_channels_sync_disabled_captures_while_paused`, `process_block_10s_passthrough_and_rt_safe`, `initialize_preserves_noise_gate_param`), verified by `cargo test -p notefy-plugin`.

## 3. Settings Drawer Updates (`notefy-plugin/src/settings.rs`)

- [ ] 3.1 In `crates/notefy-plugin/src/settings.rs`, remove `window_sec()` and the `pipeline.set_window_sec(...)` call in `sync_pipeline`, remove the `"Timeline Window"` row in `settings::show`, add the `"Show Confidence Meter"` checkbox row bound to `params.show_confidence_meter`, add an explanatory hover tooltip (`"Display sharp (C#) or flat (Db) note names"`) to `"Accidentals"`, and update unit test `tracker_config_from_params`. Verify with `cargo test -p notefy-plugin`.

## 4. Verification & Manual Validation Checkpoint

- [ ] 4.1 `[AGENT]` Run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `scripts/check-isolation.ps1` (or `scripts/check-isolation.sh`). Confirm all tests pass and `notefy-dsp` remains free of `nih_plug` / `egui`.

## Definition of Done

Per `openspec/PLAN.md` §Parallel Execution Protocol: all checkboxes above are ticked, all workspace checks pass on branch `p7b-params-and-history-punchin`, no files in `crates/notefy-ui/` were modified, and the final report lists files changed, deviations from `CONTRACTS.md` (none), and any notes for `p7c`.
