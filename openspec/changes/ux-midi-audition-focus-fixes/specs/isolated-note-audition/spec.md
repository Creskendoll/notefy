# Spec Delta

## Purpose

Ensures clicking a note block or tab fret badge always plays the isolated pitch of that note rather than a mixed audio clip slice.

## ADDED Requirements

### Requirement: Always synthesize isolated note frequency on audition
Clicking any note on the timeline or Guitar Tab panel SHALL synthesize an isolated sine tone at `midi_to_hz(event.midi + avg_cents / 100.0, a4_hz)` (clamped duration `[0.15 s, 2.0 s]`, `0.2` gain, `5 ms` raised-cosine fade), whether or not an audio clip is currently loaded.

#### Scenario: Clicking a note with an audio clip loaded plays isolated pitch
- **WHEN** an audio clip is loaded and the user clicks a `NoteEvent` (e.g. A4, MIDI 69, `avg_cents = 0.0`, `a4_hz = 440.0`)
- **THEN** the audition buffer SHALL contain a finite 440.0 Hz tone (duration clamped to `[0.15 s, 2.0 s]`) with zero samples from `LoadedClip::samples`

#### Scenario: Invalid note parameters produce no NaN or Inf
- **WHEN** an auditioned `NoteEvent` has non-finite `start_sec`, `end_sec`, or `avg_cents`
- **THEN** every emitted audition sample SHALL be finite (`is_finite()`) and bounded in `[-1.0, 1.0]`
