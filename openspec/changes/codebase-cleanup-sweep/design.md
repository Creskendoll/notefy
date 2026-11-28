# Design: codebase-cleanup-sweep — Behavior-Preserving Refactoring, Performance & Agent-Readiness Sweep

## Context

See [proposal.md](proposal.md) for motivation and full scope. All work is subject to Notefy's hard invariants (`AGENTS.md`):
- **Real-time audio thread (`process()`):** zero heap allocations, locks, blocking I/O, or logging; verified by `assert_no_alloc`.
- **Crate isolation:** `notefy-dsp` (`std` + `realfft` only), `notefy-ui` (`egui 0.31` + `notefy-dsp`), `notefy-plugin` (`nih_plug` + `nih_plug_egui` + `notefy-dsp` + `notefy-ui`).
- **No new dependencies:** keep `Cargo.toml` dependencies unchanged (including `egui-baseview` in `crates/notefy-plugin/Cargo.toml`, which enables `windows_keyboard_workaround`).

## Goals / Non-Goals

**Goals:**
- Bring every production `.rs` file in the workspace under ~650 lines so LLM agents can read any module in a single tool call without burning tokens on inline tests.
- Eliminate verified hot-path waste on the RT audio thread (`multi_f0.rs`), clip decode/streaming (`clip.rs`, `editor.rs`), and UI frame loop (`timeline/`).
- Isolate unsafe Win32 FFI into dedicated `#[cfg(windows)]` submodules and eliminate copy-paste state-reset / test-harness drift.
- Prune tautological/no-op tests and add targeted tests for high-risk untested branches.

**Non-Goals:**
- Changing DSP detection thresholds, UI visuals/layout, or host parameter IDs/ranges.
- Introducing traits, generic abstractions, or extra crate layers where a plain function or submodule suffices (Ponytail rule).
- Refactoring `crates/notefy-ui/examples/preview.rs` or `crates/notefy-dsp/examples/*` beyond updating callers of removed dead fields.

## Decisions

### Decision 1: Test Placement Strategy (Single-Read Budget for Production Files)
- **Choice:**
  - Move public-API integration tests in `notefy-dsp` (`pitch.rs` accuracy/regression tests, `wav_cli_round_trip`) into `crates/notefy-dsp/tests/` sharing `crates/notefy-dsp/tests/common/mod.rs`.
  - Move large unit test blocks that access private/crate internals into sibling `#[cfg(test)] #[path = "<name>_tests.rs"] mod tests;` files:
    - `crates/notefy-dsp/src/tracker_tests.rs` (also absorbs the 3 tracker-only `poly_tracker_*` tests from `tests/pipeline.rs`)
    - `crates/notefy-ui/src/lib_tests.rs` + `crates/notefy-ui/src/timeline/tests.rs` + `crates/notefy-ui/src/test_harness.rs` (`#[cfg(test)] mod test_harness;`)
    - `crates/notefy-plugin/src/pipeline_tests.rs`
    - `crates/notefy-plugin/src/lib_tests.rs`
- **Rationale:** Putting `notefy-ui` tests in sibling `#[cfg(test)]` files lets them share `crate::test_harness` and `#[cfg(test)]` rect hooks (`MenuRects`, `HudRects`, `NotefyViewState` rect caches) without leaking test-only APIs into `pub` exports. Moving `notefy-dsp` signal tests to `tests/` lets all 4 integration test binaries share one `tests/common/mod.rs` signal generator instead of 5 copies.
- **Alternative rejected:** Keeping all tests inline (leaves 5 files at 1,100–2,524 lines) or making test hooks `pub` to move UI tests into `tests/` (pollutes public API).

---

### Decision 2: `crates/notefy-dsp` Performance, Visibility & Shared Helpers
- **`MultiF0Workspace` (`crates/notefy-dsp/src/multi_f0.rs`):**
  - Narrow visibility: `pub struct MultiF0Workspace` → `pub(crate) struct MultiF0Workspace` (0 external callers; stops leaking `realfft`).
  - Remove unused `_sample_rate` argument: `pub(crate) fn new(win_len: usize) -> Self`.
  - Add compile-time harmonic weight lookup table (`1.0 / (h as f32).powf(0.75)` for `h = 1..=8`):
    ```rust
    const HARMONIC_WEIGHTS: [f32; 8] = [
        1.0,
        0.594_603_54,
        0.438_691_35,
        0.353_553_38,
        0.299_069_76,
        0.260_847_42,
        0.232_368_08,
        0.210_224_1,
    ];
    ```
  - Compute `let bin_scale = win_len_f / sr;` once at the start of `analyze()` and replace `f0 as f64 * h as f64 * win_len_f / sr` with `f0 as f64 * h as f64 * bin_scale` throughout `analyze()`.
  - Replace `out_voices[..voice_count].sort_by(...)` with `out_voices[..voice_count].sort_unstable_by(...)`.
- **Shared DSP helpers in `crates/notefy-dsp/src/pitch.rs` (no new file):**
  ```rust
  /// Copy the most recent `out.len()` samples from circular `ring` ending at `write_pos`,
  /// returning the sum of squares (`f64`) of the copied samples.
  pub(crate) fn copy_ring_window(ring: &[f32], write_pos: usize, out: &mut [f32]) -> f64

  /// Parabolic peak interpolation offset in `[-0.5, 0.5]` from 3 consecutive samples.
  pub(crate) fn parabolic_peak_offset(left: f64, center: f64, right: f64) -> f64
  ```
  Used by `WindowWorkspace::analyze`, `PitchDetector::short_window_rms_db`, and `MultiF0Workspace::analyze` (eliminates 3 ring-read copies and 2 parabolic copies).
- **`NoteTracker` (`crates/notefy-dsp/src/tracker.rs`):**
  - Replace `sort_by` in `Median5::push` with `sort_unstable_by`.
  - In `validate_voice`, compute `let midi_f = hz_to_midi_f64(hz);` once and validate `midi_f.is_finite() && (0.0..=127.0).contains(&midi_f)` instead of calling `freq_to_note` and discarding it.
- **`NoteHistory` (`crates/notefy-dsp/src/history.rs`):**
  - Extract private `fn apply_event_update(ev: &mut NoteEvent, end_sec: f64, confidence: f32, cents_offset: f32)` and `fn close_event_inner(ev: &mut NoteEvent, end_sec: f64)`.
  - Delete dead `NoteHistory::update_active` and `NoteHistory::active`.
- **Dead code in `src/lib.rs` and `src/note.rs`:**
  - Delete `extern crate realfft as _;` in `src/lib.rs`.
  - Delete dead `note::hz_to_midi` and redundant `pub use crate::types::{...}` re-exports in `src/note.rs`.

---

### Decision 3: `crates/notefy-ui` Module Split, Frame Hot-Path & Dead Field Cleanup
- **Split `crates/notefy-ui/src/timeline.rs` into `crates/notefy-ui/src/timeline/`:**
  - `timeline/viewport.rs`: all pure geometry, clamping, zoom/pan, auto-frame, ruler tick/label math, hit-testing, and off-screen summary (~450 prod lines).
  - `timeline/mod.rs`: `pub(crate) fn show(...)` decomposed into focused private helpers (~550 prod lines):
    - `handle_timeline_input(...)`
    - `paint_ruler(...)`
    - `paint_grid_and_gutter(...)`
    - `paint_notes(...)`
    - `paint_offscreen_badges(...)` (shared helper for vertical/horizontal badge pairs)
    - `paint_scrollbar(...)`
    - `paint_drop_overlay(...)`
  - `timeline/tests.rs`: `#[cfg(test)]` tests for timeline viewport + rendering.
- **Hot-path fixes in `timeline/`:**
  - Change `auto_frame` signature to accept `vis: &[NoteEvent]` so `show()` calls `visible_events()` **once** per frame instead of twice.
  - Change `compute_offscreen` to accumulate up to `notefy_dsp::MAX_VOICES` (8) sounding MIDI notes in stack arrays (`[u8; MAX_VOICES]` + `usize` lengths) instead of allocating 3 `Vec<u8>`s per frame.
  - Delegate `horizontal_zoom_center(state, factor, total_sec)` to `apply_horizontal_zoom(state, factor, 0.5, total_sec)`.
  - Fix `ruler_label(t, step)` minute-rollover bug: when `step >= 1.0`, compute `let total = t.round().max(0.0) as u64; format!("{}:{:02}", total / 60, total % 60)` so `59.9` formats as `"1:00"` instead of `"0:60"`.
  - Remove redundant scrollbar gutter `rect_filled(PANEL_BG)`.
- **Dead API & test-plumbing cleanup in `crates/notefy-ui/src/lib.rs`:**
  - Remove unread fields `VisualizerSnapshot::sample_rate` and `VisualizerSnapshot::window_sec` (and update struct literals in `notefy-plugin/src/pipeline.rs`, `examples/preview.rs`, and tests).
  - Remove unused `NotefyUi::set_auto_focus` and `NotefyUi::last_render_now`.
  - Gate `MenuRects` under `#[cfg(test)]` so `draw_menu_bar` returns `()` in non-test builds and `MenuRects` only in `#[cfg(test)]`.
  - Extract shared `#[cfg(test)] mod test_harness;` (`crates/notefy-ui/src/test_harness.rs`) consolidating the 3 duplicate headless `egui::Context` harnesses from `lib.rs`, `timeline.rs`, and `hud.rs`.

---

### Decision 4: `crates/notefy-plugin` FFI Isolation, Deduplication & Streaming Perf
- **Win32 FFI extraction (consistent `#[cfg(windows)]` everywhere):**
  - `crates/notefy-plugin/src/win_clipboard.rs` (`#[cfg(windows)] mod win_clipboard;`):
    ```rust
    pub(crate) fn copy_midi_bytes(smf_bytes: &[u8]) -> Result<(), String>
    ```
  - `crates/notefy-plugin/src/win_drop.rs` (`#[cfg(windows)] mod win_drop;`):
    ```rust
    pub(crate) struct WithFileDrops<E> { /* ... */ }
    pub(crate) fn wrap_editor<E: Editor>(inner: E, drops: Arc<Mutex<Vec<PathBuf>>>) -> Box<dyn Editor>
    ```
    In `install(hwnd, drops)`, check `if subclasses().lock().contains_key(&key) { return; }` before calling `SetWindowLongPtrW` so a duplicate call can never set `old_proc = wnd_proc` and cause infinite recursion.
  - Delete dead `#[cfg(target_os = "macos")]` branch in `editor.rs::start_dialog`.
- **Clip decode & streaming worker (`crates/notefy-plugin/src/clip.rs`):**
  - Reuse one `Option<SampleBuffer<f32>>` across packets in `decode_audio`, reallocating only when `buf.capacity() < decoded.capacity()` or `spec` changes.
  - Extract shared analysis helper:
    ```rust
    fn analyze_decoded_clip(
        clip: DecodedClip,
        config: TrackerConfig,
        noise_gate_db: f32,
        cancel: Option<&AtomicBool>,
        mut on_progress: impl FnMut(f32, &[NoteEvent], f64) -> bool,
    ) -> Option<AnalyzedClip>
    ```
    Used by both `run_job` and `#[cfg(test)] pub(crate) fn analyze_clip(...)`.
  - In `run_job`, emit `ClipJobUpdate::Progress` only when `(chunk_idx + 1) % PROGRESS_EMIT_CHUNKS == 0 && processed < total_samples` (suppresses the redundant final-chunk clone immediately preceding `Finished`).
  - Delete dead `pub fn analyze_audio_file`, unused `ClipAnalysisJob::name` field/method, and unused `ClipJobUpdate::Progress::duration_sec` field.
- **Editor progress coalescing & decomposition (`crates/notefy-plugin/src/editor.rs`):**
  - In `poll_clip_job`, drain all pending messages from `job.try_recv()`, retain only the most recent `Progress` payload, and apply it at most once per UI frame (if `Finished` or `Failed` arrives in the same drain, skip the superseded `Progress` and apply the terminal update directly).
  - Extract `fn handle_ui_actions(...)` and `fn handle_file_drops(...)` from `create()`'s 158-line update closure.
  - Pass `pipeline.events()` (`&[NoteEvent]`) directly to `export_midi_to_path` and `copy_midi_to_clipboard` (zero-clone).
- **Pipeline deduplication & dead code (`crates/notefy-plugin/src/pipeline.rs`):**
  - Extract `fn reset_live_segment(&mut self)` (resets `active_notes`, `current_pitch`, `record_anchor_raw_samples`, `auto_recording`, `silence_since_sec`, `last_active_playhead_sec = 0.0`) and `fn load_events_into_history(&mut self, events: &[NoteEvent])` to replace 6 copy-pasted reset blocks and 2 bulk-load loops. This fixes the drift bug where `begin_clip_load` left `last_active_playhead_sec` stale.
  - Add `pub fn events(&self) -> &[NoteEvent] { self.history.events() }`.
  - Delete dead `window_sec` field + `window_sec()` / `set_window_sec()`, and dead `toggle_accidental_style` branch in `apply_actions`.
- **Minor plugin cleanups:**
  - `crates/notefy-plugin/src/settings.rs`: delete dead `pub const SETTINGS_ORDER`.
  - `crates/notefy-plugin/src/lib.rs`: narrow `pub fn take_audition_tx()` to `pub(crate)`.

## Risks / Trade-offs

- **[Risk] Removing `VisualizerSnapshot::{sample_rate, window_sec}` is a breaking struct-literal change inside the workspace** → Only 3 internal callers (`notefy-plugin/src/pipeline.rs`, `notefy-ui/examples/preview.rs`, and `notefy-ui` tests); all are updated in Wave 2/3 and verified by `cargo clippy --workspace --all-targets -- -D warnings`.
- **[Risk] Suppressing the final-chunk `Progress` in `clip::run_job` could affect `streaming_job_emits_progress_and_finished_for_wav` if a test clip is shorter than 16 chunks** → The existing test uses a 2.0 s clip (~94 chunks @ 48 kHz, emitting ~5 `Progress` messages before `Finished`), so it still emits >= 2 `Progress` messages; verify explicitly in Wave 3.
- **[Risk] Moving `win_drop` and `win_clipboard` into `#[cfg(windows)]` modules could break Linux CI compilation if non-Windows stubs drift** → Keep thin non-Windows stubs (`#[cfg(not(windows))]`) with matching signatures and verify both Windows local checks and Linux CI.
- **[Risk] Reordering/pruning tests could accidentally drop coverage of a real behavior** → Only delete tests proven tautological, dead-branch, or no-op (`editor_open = false`), and add targeted tests for every identified untested risky path in the same wave.
