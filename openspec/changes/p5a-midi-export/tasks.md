# Tasks: P5A — Pure-Rust MIDI File Export

## Implementation
- [x] **5A.1** Create `crates/notefy-dsp/src/midi.rs` with `events_to_midi_bytes(events: &[NoteEvent], tempo_bpm: f64) -> Vec<u8>`, VLQ encoder, `MThd`/`MTrk` writer, and `SetTempo`/`EndOfTrack` meta events.
- [x] **5A.2** Export `pub mod midi;` in `crates/notefy-dsp/src/lib.rs`.

## Tests
- [x] **5A.3** Create `crates/notefy-dsp/tests/midi.rs` with tests:
  - `empty_events_produces_valid_smf_format_0`
  - `quarter_note_at_120_bpm_is_480_ticks`
  - `consecutive_notes_emit_note_off_before_note_on_on_same_tick`
  - `non_finite_and_out_of_range_inputs_are_sanitized`

## Verification
- [x] **5A.4** `[AGENT]` Run `cargo fmt --check`, `cargo clippy -p notefy-dsp --all-targets -- -D warnings`, and `cargo test -p notefy-dsp`.

## Definition of Done
All checkboxes ticked, `notefy-dsp` tests/clippy/fmt pass on branch `p5a-midi-export`, and `notefy-dsp` remains free of `nih_plug` / `egui` / external MIDI crates.
