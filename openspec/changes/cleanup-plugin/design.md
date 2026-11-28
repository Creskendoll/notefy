# Design: cleanup-plugin

`notefy-plugin` may use `nih_plug`, `nih_plug_egui`, `notefy-dsp`, `notefy-ui`. The audio thread (`process()`/`capture`) must stay free of allocation, locks and logging; nothing here touches it except the test change in Decision 5.

## Decision 1: Reuse the decode buffer

```rust
let mut buf: Option<SampleBuffer<f32>> = None;
// per packet:
let need = decoded.capacity() as u64;
if buf.as_ref().map_or(true, |b| b.capacity() < need as usize) {
    buf = Some(SampleBuffer::<f32>::new(need, spec));
}
let buf = buf.as_mut().unwrap();
buf.copy_interleaved_ref(decoded);
```

If `spec` (rate/channels) changes mid-stream, symphonia gives a new `AudioBufferRef` spec: recreate when `spec` differs too. Keep `channels == 0` and `sample_rate` handling as they are.

## Decision 2: One analysis loop

`run_job` is the only production loop. Delete `analyze_clip` and `analyze_audio_file`. Tests that used `analyze_clip` (`clip.rs` near lines 489 and 527) call a test helper:

```rust
#[cfg(test)]
fn analyze_bytes(bytes: Vec<u8>, config: TrackerConfig) -> AnalyzedClip {
    let job = ClipAnalysisJob::spawn("t".into(), ClipSource::Bytes(bytes.into()), config, -50.0, Box::new(|| {}));
    loop { match job.rx.recv().unwrap() { ClipJobUpdate::Finished(a) => return a, ClipJobUpdate::Failed(e) => panic!("{e}"), _ => {} } }
}
```

The final-chunk `Progress` suppression: emit when `(chunk_idx + 1) % PROGRESS_EMIT_CHUNKS == 0 && processed < total_samples`. A clip shorter than 16 chunks then emits no `Progress` and goes `Decoding` → `Finished`; the UI handles that (it shows the indeterminate spinner until `Finished`). `streaming_job_emits_progress_and_finished_for_wav` uses a 2 s clip (~94 chunks → 5 `Progress`), so it still passes.

## Decision 3: Coalesced drain

```rust
fn drain_clip_job(job: &ClipAnalysisJob, pipeline: &mut UiPipeline) -> bool {
    let mut latest = None;
    let running = loop {
        match job.try_recv() {
            Ok(ClipJobUpdate::Decoding) => {}
            Ok(ClipJobUpdate::Progress { progress, events, analyzed_sec }) => latest = Some((progress, events, analyzed_sec)),
            Ok(ClipJobUpdate::Finished(a)) => { latest = None; pipeline.finish_clip_load(a); break false; }
            Ok(ClipJobUpdate::Failed(e)) => { latest = None; nih_log!(..); pipeline.fail_clip_load(); break false; }
            Err(TryRecvError::Empty) => break true,
            Err(TryRecvError::Disconnected) => { latest = None; pipeline.fail_clip_load(); break false; }
        }
    };
    if let Some((p, ev, t)) = latest { pipeline.apply_clip_progress(p, ev, t); }
    running
}
```

`poll_clip_job` keeps taking/putting back the job from `state.clip_job` and calls this. Tests construct only a job and a `UiPipeline`.

## Decision 4: `reset_board` scope

See proposal item 3. The five other places that set `last_active_playhead_sec` (`pump` epoch reset, free-play start, auto-stop, stall timeout, `seek_to`) keep their inline code: each sets it to the **current playhead** on purpose, and the auto-stop path reads it back (`playhead_sec = last_active_playhead_sec`).

## Decision 5: Meaningful passthrough tests

`process_buffer` derives `editor_open` from plugin state (false in tests), so `assert_passthrough` currently exercises only the early return. Change it to `plugin.process_channels(&mut slices, true, true)` after `detector.prepare(48_000.0)` and compare bits. Add a case with a mono buffer and one with an empty buffer while the editor is open (`capture` must not panic and must not touch the samples). This replaces the first draft's plan to delete these tests.

## Risks

- **[Risk] A one-chunk clip never reports progress** → covered by the existing `Finished` handling; add `short_clip_finishes_without_progress`.
- **[Risk] Dropping `analyze_clip` changes test timing** → the helper blocks on `recv()` with the same worker the app uses; add a 10 s `recv_timeout` to avoid a hung test.
