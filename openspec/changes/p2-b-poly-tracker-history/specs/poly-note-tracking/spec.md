# Spec: poly-note-tracking

## ADDED Requirements

### Requirement: Concurrent active note events in NoteHistory
`NoteHistory` MUST support up to `MAX_VOICES` simultaneous `is_active == true` `NoteEvent`s, updating and closing them independently by `id` without evicting any active event during `prune()`.

#### Scenario: Begin two overlapping notes
- **WHEN** `begin_event` is called for `id = 1` (C4, `start_sec = 0.0`) and then `id = 2` (E4, `start_sec = 0.1`)
- **THEN** both events remain `is_active == true` in `events()` until explicitly closed by `close_event(id, end_sec)` or `close_active(end_sec)`

#### Scenario: Prune skips active events
- **WHEN** `NoteHistory::new(2, 1.0)` has an active event at `start_sec = 0.0` followed by 3 completed events, and `prune(5.0)` is called
- **THEN** completed events are evicted to satisfy caps, while the active event remains in `events()`

### Requirement: Polyphonic voice-slot tracking in NoteTracker
`NoteTracker` MUST track up to `config.max_voices` simultaneous notes from `PitchFrame`s using independent per-voice median smoothing, onset confirmation (`min_note_duration_ms`), pitch hysteresis (`hysteresis_cents`), and release hang (`release_hang_ms`).

#### Scenario: Track a three-note chord and drop one voice
- **WHEN** `NoteTracker` with `max_voices == 4` receives 100 ms of frames containing C4, E4, and G4, followed by 100 ms of frames containing only C4 and G4
- **THEN** `active_notes()` contains `[C4, E4, G4]` during the triad, and after `release_hang_ms` (60 ms) E4 closes while C4 and G4 remain active without re-triggering

#### Scenario: Shrink max_voices while multiple voices are active
- **WHEN** 3 voices are active and `set_config` reduces `max_voices` to `1` on the next frame
- **THEN** at most 1 voice remains active and the 2 closed voices have `is_active == false` in `history`

### Requirement: Overlap-safe MIDI export
`events_to_midi_bytes` MUST emit valid SMF Format 0 NoteOn/NoteOff pairs for simultaneous notes at different pitches and handle overlapping events on the same MIDI pitch without leaving hanging notes.

#### Scenario: Export simultaneous chord to MIDI
- **WHEN** `events_to_midi_bytes` encodes C4, E4, and G4 all spanning `0.0..=1.0` seconds
- **THEN** the resulting SMF track contains 3 NoteOn events at tick 0 and 3 NoteOff events at the 1.0 s tick
