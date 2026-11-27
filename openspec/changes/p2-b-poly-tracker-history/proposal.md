# Proposal: p2-b — Polyphonic Note Tracker, History & MIDI Export

## Why

`NoteHistory` currently assumes at most one active `NoteEvent` at the back of its queue, and `NoteTracker` holds a single `Median5` + `State` machine. To stabilize polyphonic `PitchFrame`s into simultaneous `NoteEvent`s on the timeline and export overlapping notes cleanly to MIDI, both `NoteHistory` and `NoteTracker` must support up to `MAX_VOICES` concurrent active notes.

## What Changes

- Generalize `NoteHistory` (`crates/notefy-dsp/src/history.rs`) to support multiple concurrent active `NoteEvent`s via ID-addressed `update_event(id, ...)` and `close_event(id, ...)`, without `begin_event` closing unrelated active notes, and update `prune` / `close_active` / `truncate_from` to handle multiple active events.
- Add `pub max_voices: u8` (default `1`, clamped `1..=MAX_VOICES as u8`) to `TrackerConfig` in `crates/notefy-dsp/src/tracker.rs`.
- Refactor `NoteTracker` to manage `[VoiceSlot; MAX_VOICES]`, each with its own `Median5`, `Candidate`/`Active` state, `id`, `NoteStats`, and `release_hang_ms` / `min_note_duration_ms` logic.
- Add `NoteTracker::process_frame(&mut self, frame: &PitchFrame, history: &mut NoteHistory)` and `NoteTracker::active_notes(&self) -> Vec<NoteInfo>` (sorted ascending by `midi`), while keeping `process(&PitchEstimate, ...)` and `active_note(&self) -> Option<NoteInfo>` working for monophonic callers.
- Harden `crates/notefy-dsp/src/midi.rs` so overlapping notes on the same MIDI pitch never emit an unmatched `NoteOff` before the second note ends.

## Dependencies & Ownership

- **Depends on:** `p1-poly-dsp-types` (`PitchFrame`, `PitchVoice`, `MAX_VOICES`).
- **Parallelizable with:** `p2-a-multi-f0-detector`.
- **Owned crates/files:**
  - `crates/notefy-dsp/src/history.rs`
  - `crates/notefy-dsp/src/tracker.rs`
  - `crates/notefy-dsp/src/midi.rs`
  - `crates/notefy-dsp/tests/pipeline.rs`
  - `crates/notefy-dsp/tests/midi.rs`
- **Out of scope:**
  - Multi-F0 DSP (`p2-a`).
  - `notefy-ui` and `notefy-plugin` (`p3`, `p4`).
  - Guitar tab / fretboard mapping.

## Capabilities

### New Capabilities
- `poly-note-tracking`: Multi-voice temporal note stabilization, concurrent active `NoteHistory` management, and overlap-safe MIDI export.

### Modified Capabilities
- None.

## Impact

- Existing monophonic `NoteTracker` and `NoteHistory` unit/integration tests continue to pass when `max_voices == 1`.
- All work is in `notefy-dsp` (UI-thread side of `rtrb`, still pure Rust `std` only).
