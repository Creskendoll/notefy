# Proposal: clip-progressive-ui — Loading Indicator & Progressive Note Drawing for Opened/Dropped Audio

## Parallelization & Dependencies

- **Wave:** `Wave 3` (`[SEQUENTIAL after clip-streaming-worker and plugin-follow-host-and-settings]`)
- **Depends on:** `clip-streaming-worker` (Wave 1), `plugin-follow-host-and-settings` (Wave 2)
- **Owned crates/files:**
  - `crates/notefy-ui/src/lib.rs`
  - `crates/notefy-ui/examples/preview.rs`
  - `crates/notefy-plugin/src/pipeline.rs`
  - `crates/notefy-plugin/src/editor.rs`
- **Out of scope:**
  - `crates/notefy-plugin/src/clip.rs` worker internals (owned by Wave 1 `clip-streaming-worker`).
  - Real-time audio thread (`crates/notefy-plugin/src/lib.rs`).
  - Guitar tab / fretboard mapping.

## Why

Opening or dragging in an audio file currently blocks the UI thread until decoding and full analysis finish, leaving the window frozen with no feedback and popping all notes in at once at the end. With `ClipAnalysisJob` from `clip-streaming-worker` in place, this change wires background loading into `editor.rs` and `UiPipeline`, displays a live loading indicator in the top bar, and gradually draws notes into the piano roll as chunks are processed.

## What Changes

- **Top-bar loading indicator (`notefy-ui`):** Add `pub struct LoadingProgress { pub label: String, pub progress: Option<f32> }` and `pub loading: Option<LoadingProgress>` to `VisualizerSnapshot`. When `snapshot.loading` is `Some`, render a compact spinner + label (`"Loading <name>…"` / `"Analyzing <name> 42%"`) + thin `60×6` px progress bar on the right side of the top menu bar (`draw_menu_bar`).
- **Incremental clip state (`UiPipeline`):** Add `begin_clip_load`, `apply_clip_progress`, `finish_clip_load`, and `fail_clip_load` to `UiPipeline` so incoming `ClipJobUpdate::Progress` batches progressively populate `history` and advance `playhead_sec` while draining live ring frames, and `Finished` attaches the `LoadedClip` for auditioning, resets `playhead_sec` to `0.0`, and clears the loading indicator.
- **Non-blocking editor integration (`editor.rs`):** Replace synchronous `load_file` / `decode_audio` + `analyze_clip` calls with `ClipAnalysisJob::spawn` for both `File → Open Audio...` and drag-and-drop (Win32 `WM_DROPFILES` and egui `dropped_audio`), polling updates each frame and cancelling any prior in-flight job on a new file drop or `Clear`.

## Capabilities

### New Capabilities
- `clip-progressive-loading-ui`: Top-bar loading indicator and gradual on-canvas note rendering while an opened or dragged-in audio clip is being decoded and analyzed.

### Modified Capabilities
- None.

## Impact

- Eliminates UI-thread freezes when opening or dropping multi-minute WAV/MP3/FLAC/OGG files.
- Real-time audio thread (`NotefyPlugin::process`) remains completely untouched.
