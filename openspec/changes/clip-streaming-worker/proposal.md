# Proposal: clip-streaming-worker — Background Streaming Audio Clip Analyzer

## Parallelization & Dependencies

- **Wave:** `Wave 1` (`[PARALLEL]`)
- **Can run in parallel with:** `ui-hud-stability`, `ui-timeline-ux`
- **Depends on:** None
- **Owned crates/files:**
  - `crates/notefy-plugin/src/clip.rs`
- **Out of scope:**
  - Wiring the worker into `UiPipeline` / `editor.rs` / top-bar loading indicator (owned by Wave 3 `clip-progressive-ui`).
  - `notefy-ui` or `notefy-dsp` changes, guitar tab / fretboard mapping.

## Why

Currently `clip::decode_audio` and `clip::analyze_clip` run synchronously to completion on the UI thread, freezing the plugin editor while large WAV/MP3/FLAC/OGG files are decoded and analyzed, and offering no incremental progress or partial note snapshots. To show a responsive loading indicator and draw notes gradually as they are processed, `crates/notefy-plugin/src/clip.rs` needs a non-blocking, cancellable background worker API that streams chunked progress and note updates.

## What Changes

- Add a non-blocking background clip analysis job (`ClipAnalysisJob`, `ClipJobUpdate`, `ClipSource`) to `crates/notefy-plugin/src/clip.rs` using `std::thread::spawn`, `std::sync::mpsc`, and `Arc<AtomicBool>` cancellation.
- Keep existing synchronous `decode_audio`, `analyze_clip`, `analyze_audio_file`, and `export_midi_to_path` functions intact for backward compatibility and existing tests.
- Stream incremental `ClipJobUpdate::Progress { progress: f32, events: Vec<NoteEvent>, analyzed_sec: f64 }` batches as chunks are analyzed (throttled to at most once every `~16` analysis chunks / `~0.34 s` of audio so the channel is never flooded), followed by `ClipJobUpdate::Finished(AnalyzedClip)` or `ClipJobUpdate::Failed(String)`.
- Support clean cancellation (`job.cancel()` / `Drop`) so opening or dropping a second file aborts the in-flight worker promptly without leaking threads or panicking.

## Capabilities

### New Capabilities
- `clip-streaming-analysis`: Background, cancellable audio decode + chunked note-tracking worker that emits incremental progress (`0.0..=1.0`) and partial `NoteEvent` snapshots.

### Modified Capabilities
- None.

## Impact

- Additive API inside `crates/notefy-plugin/src/clip.rs` only; zero overlap with Wave 1 UI changes and zero impact on the real-time audio thread.
