# Spec: clip-streaming-analysis

## ADDED Requirements

### Requirement: Non-blocking streaming clip analysis worker
`crates/notefy-plugin/src/clip.rs` MUST provide a `ClipAnalysisJob` that decodes and analyzes an audio file (from `PathBuf` or `Arc<[u8]>`) on a background `std::thread` and emits incremental `ClipJobUpdate` messages over an `mpsc::Receiver` without blocking the caller.

#### Scenario: Multi-second WAV emits incremental Progress updates before Finished
- **WHEN** `ClipAnalysisJob::spawn` runs on a 2.0 s 48 kHz mono 440 Hz WAV buffer with `TrackerConfig::default()` and `noise_gate_db = -50.0`
- **THEN** `try_recv()` yields at least 2 `ClipJobUpdate::Progress` messages with monotonically non-decreasing `progress` in `[0.0, 1.0]` and `analyzed_sec >= 0.0`, where at least one `Progress` message already contains a detected A4 (`midi == 69`) `NoteEvent`
- **AND** the final message is `ClipJobUpdate::Finished(analyzed)` with `analyzed.events.len() == 1`, `analyzed.events[0].midi == 69`, `!analyzed.events[0].is_active`, and `(analyzed.duration_sec - 2.0).abs() < 0.02`.

#### Scenario: Decode error emits Failed without panicking
- **WHEN** `ClipAnalysisJob::spawn` runs on invalid/corrupt audio bytes (`b"not audio"`)
- **THEN** the worker emits `ClipJobUpdate::Failed(msg)` with non-empty `msg` and exits cleanly without panicking.

#### Scenario: Cancelling a running job stops work promptly
- **WHEN** `job.cancel()` is called (or `job` is dropped) mid-analysis
- **THEN** the cancellation `AtomicBool` is set to `true` and the background worker exits at the next chunk boundary without sending `ClipJobUpdate::Finished`.

#### Scenario: Completion callback wakes the UI
- **WHEN** an optional `on_update: Box<dyn Fn() + Send + 'static>` callback is passed to `ClipAnalysisJob::spawn`
- **THEN** the worker invokes `on_update()` after pushing each `Progress`, `Finished`, or `Failed` message so an egui host can call `ctx.request_repaint()`.
