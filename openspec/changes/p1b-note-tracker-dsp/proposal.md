# Proposal: P1B — Note Tracker & History DSP

- **Read first:** `openspec/PLAN.md`, `openspec/CONTRACTS.md` (§3 conventions, §4 types, §5.2–5.4 signatures)
- **Depends on:** `p0-bootstrap-and-contracts`
- **Parallelizable with:** `p1a-pitch-detection-dsp`, `p1c-visualizer-ui`
- **Owned Crates / Files:** `crates/notefy-dsp/src/note.rs`, `crates/notefy-dsp/src/tracker.rs`, `crates/notefy-dsp/src/history.rs` (no `Cargo.toml`/`lib.rs`/`types.rs` edits)

## Why
Raw `PitchEstimate` frames flicker on pluck transients, vibrato, and decaying tails. Notefy needs musical note quantization and a temporal `NoteTracker` + `NoteHistory`. Because it consumes `PitchEstimate` and produces `NoteInfo`/`NoteEvent` (all frozen in p0), an agent can build and exhaustively unit-test this with synthetic frame sequences in parallel with `p1a` and `p1c`.

## What Changes
- `note.rs`: `hz_to_midi`, `freq_to_note` and re-exports of the p0 helpers (`CONTRACTS.md §5.2`).
- `tracker.rs`: `TrackerConfig` + `NoteTracker` exactly per `CONTRACTS.md §5.3` — state machine with median filter, hysteresis, onset confirmation with **backdated start**, legato transitions, release hang.
- `history.rs`: bounded `NoteHistory` exactly per `CONTRACTS.md §5.4` (FIFO cap + age pruning, active event always last and never evicted).

**Out of Scope:**
- Audio F0 extraction (`p1a`), `egui` rendering (`p1c`), guitar tab mapping (Iteration 2).
- Re-attack detection of the same pitch without silence (stretch goal only; documented limitation).
- Beat/BPM quantization.

## Capabilities

### New Capabilities
- `note-quantization`: Equal-temperament Hz → MIDI/name/octave/cents with configurable A4 and `#`/`b` display.
- `note-event-tracking`: Flicker-free `NoteTracker` state machine and bounded `NoteHistory` with an exact event lifecycle.

## Impact
- Modifies only `note.rs`, `tracker.rs`, `history.rs`.
