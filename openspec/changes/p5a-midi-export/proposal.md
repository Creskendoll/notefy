# Proposal: P5A — Pure-Rust MIDI File Export

- **Read first:** `openspec/PLAN.md`, `openspec/CONTRACTS.md` (§2, §4)
- **Depends on:** `p4c-transport-sync` (Phase 4 checkpoint)
- **Parallelizable with:** `p5b-drag-drop-export-ui`
- **Owned Crates / Files:** `crates/notefy-dsp/src/midi.rs` (new), `crates/notefy-dsp/src/lib.rs` (add `pub mod midi;`), `crates/notefy-dsp/tests/midi.rs` (new; no `Cargo.toml` changes)

## Why
Users want to export/save their captured or clip-analyzed notes as a Standard MIDI File (`.mid`) for use in FL Studio's Piano Roll or other DAWs.

## What Changes
- Add `crates/notefy-dsp/src/midi.rs` implementing a zero-dependency Standard MIDI File (SMF Format 0, single track, 480 PPQN) serializer:
  - `pub fn events_to_midi_bytes(events: &[NoteEvent], tempo_bpm: f64) -> Vec<u8>`
- Handles `SetTempo` meta event (`0xFF 0x51 0x03`), `NoteOn` (`0x90`, velocity `100`), `NoteOff` (`0x80`, velocity `0`), VLQ delta-time encoding, and `EndOfTrack` (`0xFF 0x2F 0x00`).
- Safely handles empty slices, non-finite timestamps, active/zero-length notes, and out-of-range MIDI/tempo values.

**Out of Scope:**
- Guitar tab / fretboard mapping (Iteration 2).
- Native file save dialog (`p5c-clip-import-and-midi-io`), HUD button (`p5b-drag-drop-export-ui`).
- Polyphonic multi-track MIDI export.

## Capabilities

### New Capabilities
- `midi-export`: Pure-Rust Standard MIDI File (SMF Format 0) serialization from `&[NoteEvent]` with configurable tempo.

### Modified Capabilities
<!-- None -->

## Impact
- Adds `crates/notefy-dsp/src/midi.rs`, `crates/notefy-dsp/tests/midi.rs`, and exports `pub mod midi;` in `crates/notefy-dsp/src/lib.rs`.
- Zero new crate dependencies (`std` only).
