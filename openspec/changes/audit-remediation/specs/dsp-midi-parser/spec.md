# Spec Delta

## Purpose

Defines deterministic, hardened, and scalable SMF MIDI import and export behavior in `notefy-dsp`.

## ADDED Requirements

### Requirement: Stable tempo map ordering and zero-tempo protection
The MIDI parser SHALL preserve track-encounter order for tempo meta events sharing the same tick (including tick `0`, where an explicit `Set Tempo` event MUST override the default `500_000` µs/quarter-note = 120 BPM tempo regardless of total tempo-event count). Tempo meta events with `mpqn == 0` MUST be ignored rather than corrupting subsequent timestamps to zero duration.

#### Scenario: Tick-0 tempo override survives 32 tempo changes
- **WHEN** an SMF Format 0 or Format 1 file has a tick-0 `Set Tempo` of `250_000` µs (240 BPM), 32 subsequent tempo changes, and a quarter-note at tick 0 with division `480`
- **THEN** the note duration is `0.25 s` within `±1e-6 s` (not `0.50 s` from default 120 BPM)

#### Scenario: Zero-microsecond tempo meta event is ignored
- **WHEN** an SMF track contains `0xFF 0x51 0x03 0x00 0x00 0x00` followed by a quarter-note at division `480`
- **THEN** the zero tempo is ignored and the note uses the prior valid tempo (`0.50 s` at default 120 BPM, `end_sec > start_sec`)

### Requirement: Explicit rejection of unsupported System Common and Real-Time status bytes
The MIDI track parser SHALL only accept channel voice status bytes `0x80..=0xEF`, meta events (`0xFF`), and SysEx events (`0xF0`, `0xF7`). Any other `0xF*` status byte (`0xF1..=0xF6`, `0xF8..=0xFE`) MUST return an `Err` rather than updating running status or misparsing payload bytes.

#### Scenario: Timing Clock status byte returns an error
- **WHEN** an SMF track contains a `0xF8` status byte between valid note events
- **THEN** `midi_bytes_to_events` returns `Err` and does not emit corrupted note timestamps

#### Scenario: Truncated SysEx or oversized VLQ returns an error
- **WHEN** an SMF track contains a truncated `0xF0` SysEx payload or a variable-length quantity longer than 4 bytes
- **THEN** `midi_bytes_to_events` returns `Err` without panicking

### Requirement: Overflow-safe MIDI parsing and export tick clamping
The MIDI parser SHALL use checked offset arithmetic for chunk boundaries and saturating addition for accumulated ticks and minimum note tick length (`end.max(start.saturating_add(1))`), preventing panics on malformed or extreme tick values. During MIDI export, `start_tick` SHALL be clamped to `<= u64::MAX - 1` so that `end_tick` is always strictly greater than `start_tick` and NoteOn is never emitted after its own NoteOff.

#### Scenario: Extreme start timestamp exports balanced NoteOn and NoteOff
- **WHEN** `events_to_midi_bytes` receives a `NoteEvent` with `start_sec = 1e18` and `end_sec = 1e18 + 1.0`
- **THEN** export succeeds without panicking, and `end_tick > start_tick` so NoteOn precedes NoteOff

#### Scenario: Crafted max-tick track does not panic
- **WHEN** `midi_bytes_to_events` parses a track whose accumulated delta ticks saturate `u64::MAX`
- **THEN** parsing completes without integer-overflow panic in debug or release builds

### Requirement: Bounded note pairing and tempo conversion complexity
The MIDI parser SHALL pair NoteOn and NoteOff events in `O(1)` amortized FIFO time per channel and key, and convert ticks to seconds in `O(log M)` time using precomputed cumulative tempo segments, where `M` is the number of tempo entries.

#### Scenario: Large MIDI with 10,000 notes and 5,000 tempo changes parses within 250 ms
- **WHEN** `midi_bytes_to_events` parses a valid SMF containing `10_000` overlapping/sequential notes and `5_000` tempo changes
- **THEN** all `10_000` notes are paired in FIFO order with finite `end_sec > start_sec` in `< 250 ms` on a standard developer CPU
