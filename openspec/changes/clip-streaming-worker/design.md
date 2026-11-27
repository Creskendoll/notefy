# Design: clip-streaming-worker — Background Streaming Audio Clip Analyzer

## Architectural Context for Implementing Agent

- **Crate isolation:** `crates/notefy-plugin/src/clip.rs` runs strictly on UI/background threads (never the audio thread). Use `std::thread`, `std::sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc}` — do NOT add new crate dependencies.
- **Single-file ownership:** Edit ONLY `crates/notefy-plugin/src/clip.rs`. Keep existing `decode_audio`, `analyze_clip`, `analyze_audio_file`, and `export_midi_to_path` untouched.

## Pinned Public API in `crates/notefy-plugin/src/clip.rs`

```rust
/// Emit a progressive UI snapshot every N analysis chunks (~16 * 1024 = 16,384 samples ≈ 0.34 s @ 48 kHz).
const PROGRESS_EMIT_CHUNKS: usize = 16;

/// Input payload for background clip analysis.
#[derive(Debug, Clone)]
pub enum ClipSource {
    Path(std::path::PathBuf),
    Bytes(std::sync::Arc<[u8]>),
}

/// Incremental status sent from the background analyzer thread to the UI thread.
pub enum ClipJobUpdate {
    /// Decoding has started (progress = 0.0).
    Decoding,
    /// Chunked note-tracking progress with a full snapshot of events discovered so far.
    Progress {
        /// Fraction in `[0.0, 1.0]`.
        progress: f32,
        /// Chronological events discovered so far (may include currently active notes).
        events: Vec<NoteEvent>,
        /// Audio time analyzed so far (seconds).
        analyzed_sec: f64,
        /// Total clip duration (seconds).
        duration_sec: f64,
    },
    /// Analysis completed; all notes closed (`tracker.finish`).
    Finished(AnalyzedClip),
    /// Decoding failed with a human-readable error.
    Failed(String),
}

/// Handle to an in-flight background decode + analysis job.
pub struct ClipAnalysisJob {
    name: String,
    rx: std::sync::mpsc::Receiver<ClipJobUpdate>,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
}
```

### Methods on `ClipAnalysisJob`
```rust
impl ClipAnalysisJob {
    /// Spawn a background thread to decode `source` and stream note analysis updates.
    /// `on_update` is invoked after every pushed message (e.g. `ctx.request_repaint()`).
    pub fn spawn(
        name: String,
        source: ClipSource,
        config: TrackerConfig,
        noise_gate_db: f32,
        on_update: Box<dyn Fn() + Send + 'static>,
    ) -> Self

    pub fn name(&self) -> &str

    /// Non-blocking poll for the next update from the worker thread.
    pub fn try_recv(&self) -> Result<ClipJobUpdate, std::sync::mpsc::TryRecvError>

    /// Request early termination at the next chunk boundary.
    pub fn cancel(&self)
}

impl Drop for ClipAnalysisJob {
    fn drop(&mut self) {
        self.cancel();
    }
}
```

### Worker Thread Algorithm (`run_job`)
1. Send `ClipJobUpdate::Decoding` and call `on_update()`.
2. If `cancel.load(Ordering::Acquire)` → return early.
3. Decode audio:
   - `ClipSource::Path(p)` → `decode_audio(name.clone(), Some(&p), None)`
   - `ClipSource::Bytes(b)` → `decode_audio(name.clone(), None, Some(&b))`
   - On `Err(msg)` → send `ClipJobUpdate::Failed(msg)`, call `on_update()`, return.
4. If `cancel.load(Ordering::Acquire)` → return early.
5. Prepare `PitchDetector` (`prepare(clip.sample_rate)`, `set_noise_gate_db(noise_gate_db)`, `set_max_voices(config.max_voices)`), `NoteTracker::new(clip.sample_rate, config)`, `NoteHistory::new_permanent()`.
6. `let total_samples = clip.samples.len().max(1);`
   `let duration_sec = clip.samples.len() as f64 / clip.sample_rate as f64;`
7. Loop `for (chunk_idx, chunk) in clip.samples.chunks(ANALYSIS_CHUNK).enumerate()`:
   - If `cancel.load(Ordering::Acquire)` → return early (do NOT send `Finished`).
   - `detector.push_samples_poly(chunk, |frame| tracker.process_frame(&frame, &mut history));`
   - `let processed = ((chunk_idx + 1) * ANALYSIS_CHUNK).min(total_samples);`
   - If `(chunk_idx + 1) % PROGRESS_EMIT_CHUNKS == 0 || processed == total_samples`:
     - `let progress = (processed as f32 / total_samples as f32).clamp(0.0, 1.0);`
     - `let analyzed_sec = processed as f64 / clip.sample_rate as f64;`
     - Send `ClipJobUpdate::Progress { progress, events: history.events().to_vec(), analyzed_sec, duration_sec }`.
     - If send returns `Err(_)` (receiver dropped), return early.
     - Call `on_update()`.
8. If `cancel.load(Ordering::Acquire)` → return early.
9. Call `tracker.finish(&mut history);`
10. Send `ClipJobUpdate::Finished(AnalyzedClip { clip, events: history.events().to_vec(), duration_sec })` and call `on_update()`.

## Unit Tests in `crates/notefy-plugin/src/clip.rs`

Add inside `#[cfg(test)] mod tests`:
1. `streaming_job_emits_progress_and_finished_for_wav`:
   - Spawn `ClipAnalysisJob` on `a4_wav_bytes(2.0)` with an `Arc<AtomicUsize>` counter in `on_update`.
   - Collect all messages (with a 5 s timeout loop sleeping 5 ms on `TryRecvError::Empty`).
   - Assert first message is `Decoding`, >= 2 `Progress` messages with monotonic `progress` in `[0.0, 1.0]`, at least one `Progress` has `events` containing `midi == 69`, final message is `Finished` with 1 closed A4 event and `duration_sec ≈ 2.0`, and `on_update` counter >= 4.
2. `streaming_job_emits_failed_on_corrupt_bytes`:
   - Spawn on `b"not audio"` bytes; assert `Failed(msg)` with `!msg.is_empty()`.
3. `streaming_job_cancel_stops_before_finished`:
   - Spawn on `a4_wav_bytes(10.0)` and immediately call `job.cancel()`; drain channel and assert `Finished` is not guaranteed / cancellation flag is true and thread terminates cleanly without panic.
