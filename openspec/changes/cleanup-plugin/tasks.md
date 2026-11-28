# Tasks: cleanup-plugin

## 1. clip.rs

- [x] 1.1 Reuse the `SampleBuffer` across packets (design Decision 1).
- [x] 1.2 Suppress the final-chunk `Progress`; delete `analyze_audio_file`, `ClipAnalysisJob::name` (+ `name()`), `Progress::duration_sec`; delete `analyze_clip` and switch its tests to the `analyze_bytes` helper (design Decision 2). Grep the tree before each deletion.
- [x] 1.3 Add tests: `decode_stereo_wav_downmixes_to_mono`, `streaming_job_path_missing_file_fails`, `streaming_job_drop_cancels_cleanly`, `short_clip_finishes_without_progress`. Verify `cargo test -p notefy-plugin clip`.

## 2. editor.rs

- [x] 2.1 Add `drain_clip_job` and call it from `poll_clip_job` (design Decision 3). Delete the macOS branch in `start_dialog`. Add the duplicate-`HWND` guard in `win_drop::install` (`[USER]`-verified only).
- [x] 2.2 Add `drain_clip_job_applies_finished_and_skips_superseded_progress` and `drain_clip_job_failed_input_clears_loading` (bad bytes) using `ClipAnalysisJob::spawn` and a `UiPipeline`. Verify `cargo test -p notefy-plugin editor`.

## 3. pipeline.rs, settings.rs, lib.rs

- [x] 3.1 Add `reset_board` and use it in `apply_actions(clear_history)`, `begin_clip_load`, `load_analyzed_clip` only. Add `fail_clip_load_resumes_live_capture` (after a failed load, new frames reach the history and the later auto-stop does not rewind past the new notes) and `seek_to_sanitizes_nan_and_negative` (NaN is a no-op, negative clamps to 0).
- [x] 3.2 Delete the `toggle_accidental_style` branch in `apply_actions` and `style_toggle_flips_names`; delete `SETTINGS_ORDER` + `settings_order_matches_priority_list`; delete `vst3_class_id_is_16_bytes`.
- [x] 3.3 Make `assert_passthrough` run with `editor_open = true`; add the mono and empty-buffer-with-editor-open cases (design Decision 5). Keep `host_playing_defaults_true_and_roundtrips`.
- [x] 3.4 Move `pipeline.rs` tests to `src/pipeline/tests.rs`. Compare `cargo test -p notefy-plugin -- --list` before/after; only the names deleted above may disappear.
- [x] 3.5 Add `audition_*` tests (ring backpressure streams across frames; NaN/out-of-range note bounds) only if `audition.rs` doesn't already test them (it currently has one test, `audition_clip_slice_matches_duration_and_fades_edges`).

## 4. Verification

- [x] 4.1 `[AGENT]` `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1`. Push so Linux CI runs too.
- [x] 4.2 `[AGENT]` Every file in `crates/notefy-plugin/src/` is under ~1,000 lines (soft target).
- [ ] 4.3 `[USER]` FL Studio (or standalone) on Windows: live detection, drag a long WAV/MP3 (progressive load, cancel by dropping a second file, drop a corrupt file → spinner clears and live capture resumes), Copy MIDI into the Piano Roll, mute/unmute the track then play (playhead must not jump to 0).

## Definition of Done

All boxes ticked, 4.1 green on Windows and Linux CI, final report lists files changed, test names removed/added, and the remaining `[USER]` tests.
