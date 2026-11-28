# Proposal: codebase-cleanup-sweep — Behavior-Preserving Refactoring, Performance & Agent-Readiness Sweep

## Dependencies & Scope

- **Depends on:** None (targets current `main` after PRs #44–#48).
- **Owned crates/files:**
  - `crates/notefy-dsp/src/{lib.rs, pitch.rs, multi_f0.rs, tracker.rs, history.rs, note.rs}`, `crates/notefy-dsp/tests/`
  - `crates/notefy-ui/src/{lib.rs, timeline.rs -> timeline/{mod.rs, viewport.rs}, hud.rs}`, `crates/notefy-ui/tests/`
  - `crates/notefy-plugin/src/{lib.rs, pipeline.rs, clip.rs, editor.rs, settings.rs, audition.rs}` plus new `#[cfg(windows)]` FFI submodules (`win_clipboard.rs`, `win_drop.rs`) and `crates/notefy-plugin/tests/`
- **Out of scope:**
  - Any user-facing feature additions, visual redesigns, or DSP algorithm changes (observable app behavior stays identical, aside from performance improvements and two minor edge-case bug fixes noted below).
  - Guitar tab / fretboard mapping (out of scope for Iteration 1).
  - Archiving or editing older `openspec/changes/*` folders, modifying `Cargo.toml` pinned `nih_plug` / `egui-baseview` revs (note: `egui-baseview` in `crates/notefy-plugin/Cargo.toml` is intentionally kept for the `windows_keyboard_workaround` feature), or adding new third-party dependencies.

## Why

After rapid feature delivery across DSP, UI, and plugin integration, five core source files have grown past 1,000 lines (`timeline.rs` 2,524 L, `notefy-ui/src/lib.rs` 1,862 L, `pipeline.rs` 1,302 L, `tracker.rs` 1,110 L, `pitch.rs` 1,101 L)—exceeding a single-read window for LLM agents—largely due to 40–76% inline test bloat and mixed responsibilities. At the same time, hot paths carry avoidable CPU and allocation waste (including ~96k `powf()` calls/hop on the real-time audio thread in `multi_f0.rs` and per-packet `SampleBuffer` allocations in `clip.rs`), duplicated state resets and test harnesses cause drift bugs, raw Win32 FFI is entangled with core plugin logic, and several risky paths lack tests while tautological/no-op tests pad the suite.

## What Changes

### 1. LLM-Agent-Friendly File Sizes & Module Boundaries (Split by Job, Move Large Tests Out)
- **Move large inline test suites out of production files** (into `tests/` or `#[cfg(test)] #[path = "..."]` files) for `notefy-dsp` (`pitch.rs`, `tracker.rs`), `notefy-ui` (`lib.rs`, `timeline.rs`), and `notefy-plugin` (`pipeline.rs`, `lib.rs`). Every production `.rs` file drops below ~650 lines so agents can read any module in one call without paying token cost for 500–1,400 lines of inline tests.
- **Split `crates/notefy-ui/src/timeline.rs` (1,605 prod lines) by job** into:
  - `timeline/viewport.rs`: pure coordinate, span, clamp, zoom/pan, auto-frame, hit-test, and off-screen geometry math.
  - `timeline/mod.rs`: egui rendering with the 665-line `show()` decomposed into focused functions (`handle_input`, `paint_ruler`, `paint_grid_and_gutter`, `paint_notes`, `paint_offscreen_badges`, `paint_scrollbar`).
- **Isolate unsafe Win32 FFI** for portability and modularity:
  - Move `win_clipboard` out of `crates/notefy-plugin/src/clip.rs` into `crates/notefy-plugin/src/win_clipboard.rs` (`#[cfg(windows)]`).
  - Move `WithFileDrops` / `win_drop` out of `crates/notefy-plugin/src/editor.rs` into `crates/notefy-plugin/src/win_drop.rs` (`#[cfg(windows)]`), adding a guard against double-subclassing the same `HWND` (which would otherwise infinitely recurse) and removing the dead `#[cfg(target_os = "macos")]` branch in `editor.rs`.
- **Decompose `editor.rs::create()`**'s 158-line nested update closure into focused helpers (`handle_ui_actions`, `handle_file_drops`) and tighten `notefy-dsp::multi_f0::MultiF0Workspace` visibility from `pub` to `pub(crate)` (stops leaking `realfft`).

### 2. High-Impact Performance Improvements (Zero Behavior Change)
- **RT audio thread (`crates/notefy-dsp/src/multi_f0.rs`)**: Replace inner-loop `1.0 / (h as f32).powf(0.75)` (~96k calls/hop) with a `const HARMONIC_WEIGHTS: [f32; 8]` table, precompute `bin_scale = win_len_f / sr` outside the loop (eliminating ~96k divisions/hop), and replace `sort_by` with `sort_unstable_by` for guaranteed zero-alloc sorting.
- **Clip decode & progressive loading (`crates/notefy-plugin/src/clip.rs`, `editor.rs`)**:
  - Reuse a single `SampleBuffer::<f32>` across packets in `decode_audio` instead of allocating per packet.
  - Suppress the duplicate final-chunk `Progress` clone right before `Finished`, and coalesce queued `Progress` updates in `poll_clip_job` so `NoteHistory` is rebuilt at most once per UI frame.
  - Pass `&[NoteEvent]` directly to MIDI export/clipboard instead of cloning `snapshot().events.to_vec()`.
- **Per-frame UI hot path (`crates/notefy-ui/src/timeline.rs`)**:
  - Call `visible_events` once per frame and pass the slice into `auto_frame` (halving full-history scans).
  - Replace 3 per-frame `Vec<u8>` allocations in `compute_offscreen` with fixed-size stack buffers (`[u8; MAX_VOICES]`), and avoid `vec![Pos2; 3]` for the playhead triangle.

### 3. Deduplication & Dead Code Removal (Ponytail Pass)
- **Deduplicate shared logic**:
  - `notefy-dsp`: Extract `pub(crate)` ring-buffer window read (3 copies) and parabolic peak interpolation (2 copies); unify `history.rs` event sanitization/close helpers; consolidate duplicated test signal generators (`Xorshift64`, `sine`, `saw`, `pluck`, `cents_error` across 5 files) into `tests/common/mod.rs`.
  - `notefy-ui`: Consolidate the 3 near-identical headless `egui::Context` test harnesses (`lib.rs`, `timeline.rs`, `hud.rs`) into one shared test helper; delegate `horizontal_zoom_center` to `apply_horizontal_zoom`; deduplicate `NotefyUi::set_auto_focus` / `draw_menu_bar` auto-focus toggle and duplicated off-screen badge blocks.
  - `notefy-plugin`: Extract `UiPipeline::reset_live_segment()` and `load_events_into_history()` to replace 6 copy-pasted reset blocks (fixing the drift bug where `begin_clip_load` forgot to reset `last_active_playhead_sec`) and 2 bulk-load loops; unify the duplicated offline analysis loop shared by `clip::analyze_clip` and `clip::run_job`.
- **Delete dead code & unused fields/APIs**:
  - `notefy-dsp`: unused `extern crate realfft as _;`, dead `NoteHistory::{update_active, active}`, dead `note::hz_to_midi`, redundant `note.rs` re-exports.
  - `notefy-ui`: unread `VisualizerSnapshot::{sample_rate, window_sec}`, unused `NotefyUi::{set_auto_focus, last_render_now}`, redundant scrollbar corner fill, `#[cfg(test)]`-only `MenuRects` built in non-test builds.
  - `notefy-plugin`: dead `settings::SETTINGS_ORDER`, dead `clip::analyze_audio_file`, unused `ClipAnalysisJob::name` / `ClipJobUpdate::Progress::duration_sec`, dead `pipeline.rs` `window_sec` and `toggle_accidental_style` branch.

### 4. Test Suite Hygiene (Prune Junk, Close Risky Gaps)
- **Remove tautological / no-op / duplicate tests**: `settings::settings_order_matches_priority_list`, `lib.rs::vst3_class_id_is_16_bytes`, the 3 no-op `editor_open = false` passthrough tests in `notefy-plugin/src/lib.rs`, `pipeline.rs::{host_playing_defaults_true_and_roundtrips, style_toggle_flips_names}`, `timeline.rs::active_row_colors_use_seek_bar_accent`, `history.rs::permanent_history_clear_and_reset`. Move `wav_cli_round_trip` out of `src/pitch.rs` into `tests/`, and move tracker-only tests out of `tests/pipeline.rs`.
- **Add targeted tests for risky untested paths**:
  - `notefy-dsp`: end-to-end polyphonic audio pipeline test (`PitchDetector` poly → `NoteTracker` → `NoteHistory`), `MultiF0Workspace` NaN/zero/octave-guard edge cases, `events_to_midi_bytes` active-note / NaN / VLQ boundary tests, `NoteTracker` poly dedup & eviction tests.
  - `notefy-ui`: scrollbar drag scrubbing, `below`/`left`/`right` off-screen badge jumps, `hit_test` overlap precedence, and `ruler_label` minute-rollover fix (`59.9s` → `"1:00"` instead of `"0:60"`).
  - `notefy-plugin`: `editor.rs` `poll_clip_job` progress coalescing & failure/disconnect handling, `clip.rs` stereo downmix / `ClipSource::Path` error / drop-cancel tests, `audition.rs` ring backpressure & edge-case tests, `pipeline.rs` `fail_clip_load` recovery & `seek_to(NaN/negative)`.

## Capabilities

### New Capabilities
- None (pure behavior-preserving refactoring, performance, and test-hygiene sweep; `skip_specs: true` set in `.openspec.yaml`).

### Modified Capabilities
- None.

## Impact

- **Zero user-facing behavioral regressions**: All existing DSP accuracy, UI layout/interactions, VST3/CLAP/standalone hosting, and RT audio-thread invariants are preserved.
- **Estimated net reduction**: ~600–900 lines of duplicated/dead code and redundant tests removed; every production source file reduced to <650 lines; measurable CPU/allocation reduction in `multi_f0`, `clip`, and `timeline`.
- **Execution model**: Structured into 3 independent crate waves (`notefy-dsp`, `notefy-ui`, `notefy-plugin`) that can be implemented cleanly one crate at a time with full workspace checks after each wave.
