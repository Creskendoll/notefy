# Tasks: p2-b — Polyphonic Note Tracker, History & MIDI Export

## 1. Generalize NoteHistory for Concurrent Active Events

- [ ] 1.1 Update `crates/notefy-dsp/src/history.rs`: allow multiple `is_active == true` events in `begin_event`, add `update_event(id, ...)` and `close_event(id, ...)`, update `close_active` to close all active events, and ensure `prune` / `evict_over_cap` / `truncate_from` handle non-adjacent active events.
- [ ] 1.2 Add unit tests in `crates/notefy-dsp/src/history.rs` (`multiple_active_events_coexist`, `close_event_by_id_leaves_others_active`, `prune_preserves_mid_queue_active_event`) and verify `cargo test -p notefy-dsp history::tests` passes.

## 2. Implement Polyphonic NoteTracker

- [ ] 2.1 Add `pub max_voices: u8` (default `1`, clamped `1..=MAX_VOICES as u8`) to `TrackerConfig` in `crates/notefy-dsp/src/tracker.rs`.
- [ ] 2.2 Refactor `NoteTracker` to use `[VoiceSlot; MAX_VOICES]`, implement `process_frame(&mut self, frame: &PitchFrame, history: &mut NoteHistory)` and `active_notes(&self) -> Vec<NoteInfo>`, and delegate `process(&PitchEstimate, ...)` via `PitchFrame::from_mono`.
- [ ] 2.3 Add polyphonic tracker tests in `crates/notefy-dsp/tests/pipeline.rs` (`poly_tracker_simultaneous_triad`, `poly_tracker_independent_release_hang`, `poly_tracker_shrinking_max_voices_closes_excess`) and verify `cargo test -p notefy-dsp --test pipeline` passes.

## 3. Overlap-Safe MIDI Export

- [ ] 3.1 Update `events_to_midi_bytes` in `crates/notefy-dsp/src/midi.rs` to track per-pitch active counts so overlapping same-pitch notes never leave hanging notes, and add test `overlapping_same_pitch_notes_pair_cleanly` in `crates/notefy-dsp/tests/midi.rs`. Verify `cargo test -p notefy-dsp --test midi` passes.

## Manual Validation Checkpoint

- [ ] `[AGENT]` Run workspace checks:
  - `cargo fmt --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - `powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1`

## Definition of Done

- All task checkboxes above are ticked.
- All `AGENTS.md` Section 2 workspace checks pass on the branch.
- Report lists files changed and verification output.
