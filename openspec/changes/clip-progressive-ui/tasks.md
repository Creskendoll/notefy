# Tasks: clip-progressive-ui — Loading Indicator & Progressive Note Drawing for Opened/Dropped Audio

## 1. Top-Bar Loading Indicator in `notefy-ui`

- [x] 1.1 In `crates/notefy-ui/src/lib.rs`, add `pub struct LoadingProgress { pub label: String, pub progress: Option<f32> }`, add `pub loading: Option<LoadingProgress>` to `VisualizerSnapshot`, render the right-aligned spinner + label + `64×6` px progress bar in `draw_menu_bar` (recording `loading_bar` and `loading_fill` on `MenuRects`), and update `VisualizerSnapshot` literals in `lib.rs` tests and `crates/notefy-ui/examples/preview.rs`. Add `loading_indicator_renders_determinate_bar_and_clamps_hostile_values` in `lib.rs`. Verify `cargo test -p notefy-ui` passes.

## 2. Progressive Clip State in `UiPipeline`

- [x] 2.1 In `crates/notefy-plugin/src/pipeline.rs`, add `loading: Option<LoadingProgress>` to `UiPipeline`, drain live ring frames while `loading.is_some()`, implement `begin_clip_load`, `apply_clip_progress`, `finish_clip_load`, and `fail_clip_load`, clear `loading` on `clear_history`, and populate `snapshot.loading`. Add `progressive_clip_load_updates_events_and_ignores_live_frames` and `clear_history_cancels_loading_state`. Verify `cargo test -p notefy-plugin pipeline::tests` passes.

## 3. Background Job Wiring in `editor.rs`

- [x] 3.1 In `crates/notefy-plugin/src/editor.rs`, add `clip_job: Mutex<Option<ClipAnalysisJob>>` to `EditorUserState`, poll `ClipJobUpdate` messages each frame, cancel on `Clear`, and replace synchronous `load_file` / `decode_audio` + `analyze_clip` calls for `OpenAudio`, Win32 `WM_DROPFILES`, and `dropped_audio` with `start_clip_job`. Verify `cargo test -p notefy-plugin` passes.

## Manual Validation Checkpoint

- [x] `[AGENT]` Build bundles and run standalone smoke check:
  `cargo xtask bundle notefy-plugin --release`
  `cargo run -p notefy-plugin -- --backend dummy`
- [ ] `[USER]` Open or drag-and-drop a multi-second WAV/MP3/FLAC/OGG file into Notefy in FL Studio / standalone and verify:
  - The editor stays responsive (no UI freeze) while the top-bar spinner & percentage progress bar advance.
  - Notes appear gradually on the piano roll as chunks finish processing.
  - Once complete, the loading indicator disappears, the playhead resets to `0:00`, and clicking any note auditions its audio slice.
  - Dropping a second file mid-load cleanly cancels the first job and loads the new file.
- [x] `[AGENT]` Run all workspace checks:
  - `cargo fmt --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - `powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1`

## Definition of Done

- Every task checkbox above is ticked.
- All `AGENTS.md` Section 2 workspace checks pass on the branch.
- Final report lists files changed, verification output, and remaining `[USER]` manual tests.
