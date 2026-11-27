# Tasks: p4 — Plugin Integration, Max Voices Parameter & Clip Analysis

## 1. Host Parameter & Settings UI

- [x] 1.1 Add `#[id = "max_voices"] pub max_voices: IntParam` (`1..=MAX_VOICES as i32`, default `1`) and `#[cfg(test)] with_max_voices` helper to `NotefyParams` in `crates/notefy-plugin/src/params.rs`; update existing tests `param_ids_defaults_ranges_are_stable` (7 -> 8 params + `max_voices` assertions) and `params_state_roundtrip`.
- [x] 1.2 Wire `max_voices` in `crates/notefy-plugin/src/settings.rs` (`tracker_config` and `"Max Voices"` `ParamSlider` in `show`) and update `settings::tests::tracker_config_from_params`.

## 2. Audio-to-UI Ring Buffer & Clip Analysis

- [x] 2.1 Switch `NotefyPlugin` (`crates/notefy-plugin/src/lib.rs`) and `editor::create` (`crates/notefy-plugin/src/editor.rs`) to `rtrb::RingBuffer<PitchFrame>` / `rtrb::Consumer<PitchFrame>`, apply `set_max_voices` in `prepare_detector()` and `capture()`, use `push_samples_poly` / `push_stereo_poly`, and update existing consumer tests in `lib.rs` (`frame.voice_count > 0`).
- [x] 2.2 Switch `UiPipeline` (`crates/notefy-plugin/src/pipeline.rs`) to `rtrb::Consumer<PitchFrame>`, update `remap` to `PitchFrame`, set `current_pitch = (frame.voice_count > 0).then(|| frame.primary_estimate())`, process frames with `tracker.process_frame`, cache `active_notes` (clearing it on epoch/clip/stall/seek/clear paths), fix `delete_note_id` active check across all active events, populate `VisualizerSnapshot.active_notes`, and update existing `pipeline.rs` test helpers to `PitchFrame`.
- [x] 2.3 Update `analyze_clip` in `crates/notefy-plugin/src/clip.rs` to set `detector.set_max_voices(config.max_voices)` and use `push_samples_poly` + `process_frame`.
- [x] 2.4 Add integration tests in `crates/notefy-plugin` (`pipeline_poly_chord_updates_active_notes`, `clip_analyze_poly_chord`) and run `cargo test -p notefy-plugin`.

## Manual Validation Checkpoint

- [x] `[AGENT]` Build bundles and run standalone smoke check:
  `cargo xtask bundle notefy-plugin --release`
  `cargo run -p notefy-plugin -- --backend dummy` (verify window opens cleanly)
- [ ] `[USER]` Load `target/bundled/Notefy.vst3` in FL Studio (or standalone with audio input), open Settings → set **Max Voices** to `4`, play a 3-note chord (e.g. C4-E4-G4), and verify all 3 notes appear in the HUD and piano roll, and that setting **Max Voices** back to `1` restores monophonic MPM behavior.
- [x] `[AGENT]` Run workspace checks:
  - `cargo fmt --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - `powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1`

## Definition of Done

- All task checkboxes above are ticked.
- All `AGENTS.md` Section 2 workspace checks pass on the branch.
- Report lists files changed, verification output, and `[USER]` FL Studio check result.
