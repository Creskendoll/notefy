# Spec Delta

## Purpose

Defines live-audio trim/punch-in synchronization, polyphonic clip/delete integrity, bounded cancellable audio decoding, zero-clone re-analysis, stale banner clearing, and scalable audition playback in `notefy-plugin`.

## ADDED Requirements

### Requirement: Live audio buffer stays aligned with timeline on auto-stop trim and punch-in
When sound-triggered auto-recording auto-stops after silence `>= silence_stop_sec` and rewinds `playhead_sec` to `last_active_playhead_sec`, `UiPipeline` SHALL truncate `live_audio` to `(last_active_playhead_sec * f64::from(live_audio_sample_rate)).round() as usize`. When `pending_punch_in` truncates history at `playhead_sec`, `UiPipeline` SHALL also truncate `live_audio` to `(playhead_sec * f64::from(live_audio_sample_rate)).round() as usize`.

#### Scenario: Auto-stop trims trailing silence from live_audio
- **WHEN** 0.5 s of voiced audio is recorded at 48,000 Hz followed by 2.0 s of silence triggering auto-stop (`last_active_playhead_sec ≈ 0.5 s`)
- **THEN** `live_audio.len()` is truncated to `<= (last_active_playhead_sec * 48_000.0).round() as usize` (approx. `24_000` samples, not `120_000`)

#### Scenario: Punch-in seek truncates live_audio at seek position
- **WHEN** 2.0 s of live audio is recorded at 48,000 Hz, the user seeks to `0.5 s`, and new voiced input triggers punch-in
- **THEN** `live_audio` is truncated to `24_000` samples before appending the new recording

### Requirement: Polyphonic active-voice integrity during clip progress and deletion
During progressive clip loading (`apply_clip_progress`), adding a closed note MUST NOT call global `history.close_active(...)` in a way that prematurely closes sibling `is_active: true` polyphonic voices. When `delete_note_id` deletes an active note during polyphonic capture, `UiPipeline` SHALL call `tracker.finish(&mut history)` before `tracker.reset()` so sibling active voices are cleanly closed rather than left stuck `is_active = true`.

#### Scenario: Progressive polyphonic clip preserves active voice alongside closed note
- **WHEN** `apply_clip_progress` receives an active voice `ev1` (`is_active: true`) followed by a closed note `ev2` (`is_active: false`)
- **THEN** `ev1` remains `is_active == true` while `ev2` is stored as `is_active == false`

#### Scenario: Deleting one active polyphonic note closes sibling voices cleanly
- **WHEN** two polyphonic voices (`id = 1`, `id = 2`) are active and `delete_note_id(1)` is called
- **THEN** event `1` is removed and event `2` has `is_active == false` with a finite `end_sec`

### Requirement: Bounded, cancellable, and sanitized offline audio decoding
`decode_audio` SHALL accept `cancel: &AtomicBool`, check `cancel.load(Ordering::Relaxed)` on every decoded packet (exiting promptly without decoding the rest of the file), cap decoded mono samples to `MAX_CLIP_AUDIO_SEC = 600.0` seconds (`(sample_rate * 600.0) as usize`), and replace any non-finite (`NaN`/`inf`) input sample with `0.0`.

#### Scenario: Cancelled decode aborts before reading entire file
- **WHEN** `cancel` is set to `true` before or during `decode_audio`
- **THEN** `decode_audio` returns early without allocating the remaining file duration

#### Scenario: Non-finite float WAV samples are sanitized to zero
- **WHEN** `decode_audio` decodes a 32-bit float WAV containing `f32::NAN` and `f32::INFINITY`
- **THEN** every output sample in `LoadedClip::samples` satisfies `s.is_finite()`

### Requirement: Zero-clone re-analysis and stale reanalysis state clearing
`AnalyzedClip.clip` SHALL store `Arc<LoadedClip>` so re-analysis never clones the decoded audio `Vec<f32>`. Starting a new audio or MIDI clip load (`start_clip_job`) SHALL clear `reanalysis_due_at = None` and `reanalysis_pending_confirm = false`.

#### Scenario: Starting a new clip clears pending reanalysis confirmation
- **WHEN** `reanalysis_pending_confirm == true` and `reanalysis_due_at.is_some()` and the user opens or drops a new audio or MIDI file
- **THEN** `reanalysis_pending_confirm` becomes `false` and `reanalysis_due_at` becomes `None` immediately

### Requirement: Windowed O(active) audition playback without per-sample powf
`AuditionPlayer::start_sequence` SHALL precompute `(start_sec, end_sec, freq_hz)` sorted by `start_sec`. `AuditionPlayer::pump_sequence` SHALL select only events overlapping the current lookahead window (`<= 80 ms`) once per call rather than scanning all events and calling `powf` per sample.

#### Scenario: 3,000-note sequence pumps 80 ms chunk at 48,000 Hz within 5 ms
- **WHEN** `AuditionPlayer::start_sequence` is given `3_000` notes spanning 10 minutes and `pump_sequence` fills an 80 ms chunk (`3_840` samples) at 48,000 Hz
- **THEN** `pump_sequence` completes in `< 5 ms` with finite non-silent output when notes overlap the playhead
