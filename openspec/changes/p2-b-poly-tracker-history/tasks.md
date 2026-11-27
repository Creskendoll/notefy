# Tasks: p2-b — Polyphonic Note Tracker, History & MIDI Export

## 1. Generalize NoteHistory for Concurrent Active Events

- [x] 1.1 Update `crates/notefy-dsp/src/history.rs`: allow multiple `is_active == true` events in `begin_event` (closing only an existing active event with the *same* `id`), add `update_event(id, ...)` and `close_event(id, ...)`, update `active()` to scan `iter().rev().find(|ev| ev.is_active)`, update `close_active` to close all active events, and ensure `prune` / `evict_over_cap` / `truncate_from` handle non-adjacent active events.
- [x] 1.2 Update existing test `begin_event_while_active_closes_previous_or_panics_never` in `crates/notefy-dsp/src/history.rs` (same-ID closes previous, different-IDs coexist) and add new unit tests (`multiple_active_events_coexist`, `close_event_by_id_leaves_others_active`, `prune_preserves_mid_queue_active_event`). Verify `cargo test -p notefy-dsp history::tests` passes.

## 2. Implement Polyphonic NoteTracker

- [x] 2.1 Add `pub max_voices: u8` (default `1`, clamped `1..=MAX_VOICES as u8`) to `TrackerConfig` in `crates/notefy-dsp/src/tracker.rs`.
- [x] 2.2 Refactor `NoteTracker` to use `[VoiceSlot; MAX_VOICES]` (with `start_sec` and `pending_candidate` on `SlotState::Active`), implement `process_frame(&mut self, frame: &PitchFrame, history: &mut NoteHistory)` (keeping `max_voices == 1` on slot 0's `pending_candidate` fast path) and `active_notes(&self) -> Vec<NoteInfo>`, update `finish()` to call `history.close_event(act.id, act.last_valid_sec)` per active slot, and delegate `process(&PitchEstimate, ...)` via `PitchFrame::from_mono`.
- [x] 2.3 Add polyphonic tracker tests in `crates/notefy-dsp/tests/pipeline.rs` (`poly_tracker_simultaneous_triad`, `poly_tracker_independent_release_hang`, `poly_tracker_shrinking_max_voices_closes_excess`) and verify `cargo test -p notefy-dsp --test pipeline` passes.

## 3. Overlap-Safe MIDI Export

- [x] 3.1 Update `events_to_midi_bytes` in `crates/notefy-dsp/src/midi.rs` to track `active_count: [u16; 128]` (emit `NoteOn` only on `0 -> 1`, emit `NoteOff` only on `1 -> 0`), and add test `overlapping_same_pitch_notes_pair_cleanly` in `crates/notefy-dsp/tests/midi.rs` (asserting C4 `[0.0, 1.0]` + C4 `[0.5, 1.5]` at 120 BPM emits `[(0, 0x90, 60), (1440, 0x80, 60)]`). Verify `cargo test -p notefy-dsp --test midi` passes.

## Manual Validation Checkpoint

- [x] `[AGENT]` Run workspace checks:
  - `cargo fmt --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - `powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1`

## Definition of Done

- All task checkboxes above are ticked.
- All `AGENTS.md` Section 2 workspace checks pass on the branch.
- Report lists files changed and verification output.
