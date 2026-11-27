# Spec Delta: midi-export

## Purpose

Serializes a chronological slice of `NoteEvent`s into a valid Standard MIDI File (SMF Format 0) byte stream ready to be saved to disk and imported into any DAW.

## ADDED Requirements

### Requirement: Valid SMF Format 0 header and track structure
`events_to_midi_bytes(events, tempo_bpm)` SHALL produce a valid SMF Format 0 file with `MThd` header (`format = 0`, `ntrks = 1`, `division = 480` PPQN) and a single `MTrk` chunk ending with `0xFF 0x2F 0x00` (`EndOfTrack`).

#### Scenario: Empty event slice produces valid empty MIDI track
- **WHEN** `events_to_midi_bytes(&[], 120.0)` is called
- **THEN** the returned bytes SHALL start with `b"MThd\x00\x00\x00\x06\x00\x00\x00\x01\x01\xe0"`, contain `MTrk` with a `SetTempo` meta event and `EndOfTrack`, and have exact `MTrk` byte length matching its 4-byte length field

### Requirement: Accurate NoteOn and NoteOff timing
Each `NoteEvent` with finite `start_sec` SHALL emit a `NoteOn` (`0x90`, velocity `100`) at `round(start_sec * ticks_per_sec)` and a `NoteOff` (`0x80`, velocity `0`) at `round(end_sec * ticks_per_sec)` (clamped to at least `start_tick + 1`), sorted chronologically with VLQ delta times.

#### Scenario: Quarter-note at 120 BPM maps to 480 ticks
- **WHEN** a `NoteEvent` with `midi = 60`, `start_sec = 0.0`, `end_sec = 0.5` is exported at `120.0 BPM`
- **THEN** `NoteOn(60)` SHALL appear at tick `0` and `NoteOff(60)` SHALL appear at tick `480`

#### Scenario: Non-finite or zero-length events do not panic or emit invalid MIDI
- **WHEN** `events` contains an event with `start_sec = f64::NAN`, `midi = 200`, or `end_sec < start_sec` and `tempo_bpm = -10.0`
- **THEN** non-finite events SHALL be skipped, `midi` SHALL clamp to `0..=127`, `tempo_bpm` SHALL clamp to `[20.0, 300.0]`, and `NoteOff` tick SHALL be strictly `>= NoteOn` tick
