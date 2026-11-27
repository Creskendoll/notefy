# Spec Delta

## Purpose
Defines temporal stabilization of `PitchEstimate` streams into discrete `NoteEvent`s and bounded history management.

## ADDED Requirements

### Requirement: Flicker-Free Note Stabilization and Lifecycle
`NoteTracker::process` SHALL ignore frames below `min_confidence`, reject candidates shorter than `min_note_duration_ms` (40 ms), hold notes across vibrato (±25 c) and hysteresis (±65 c), switch legato notes without gaps/overlaps while backdating `start_sec` to the candidate's first frame, bridge dropouts shorter than `release_hang_ms` (60 ms), and close notes after `release_hang_ms` at the last valid frame. `NoteEvent.avg_cents` and `confidence` are the mean over valid frames whose pitch lies inside the note's hysteresis band (frames outside the band are transition/glitch frames and are excluded from running statistics).

#### Scenario: Pluck transient, vibrato, and legato transition
- **WHEN** fed (at 5.33 ms frame period) 15 ms of transient frames (confidence 0.4), then 300 ms of `G3` (196 Hz) with ±25 cent 5.5 Hz vibrato at confidence 0.9, then 300 ms of `A3` (220 Hz) at confidence 0.9, then 200 ms of unvoiced frames
- **THEN** the history contains exactly two events — `G3` then `A3` — none for the transient; `G3.start_sec` is within one frame of 0.015 s, `G3.end_sec` equals `A3.start_sec` within one frame, both are `is_active == false` after the unvoiced tail, and `avg_cents` of `G3` is within ±3 cents

#### Scenario: Short blip and short dropout
- **WHEN** a 25 ms `C4` blip is followed by silence, and separately a 300 ms `C4` contains a 40 ms invalid gap in the middle
- **THEN** the blip creates no event; the gapped note remains one single event

#### Scenario: Boundary hysteresis
- **WHEN** a held note sits at +48 cents and wobbles between +40 and +60 cents (crossing the semitone boundary) for 500 ms
- **THEN** exactly one event is produced (no flicker between two neighbouring notes)

#### Scenario: Active note readout and idle
- **WHEN** a confirmed note is sounding, then frames become invalid for longer than `release_hang_ms`
- **THEN** `active_note()` is `Some(..)` with live cents while sounding and `None` afterwards; `finish()` closes a still-active note immediately and a second `finish()` changes nothing

#### Scenario: Robustness
- **WHEN** frames contain NaN, negative frequencies, or timestamps that go backwards
- **THEN** the tracker does not panic and keeps all history invariants

### Requirement: Bounded Note History Buffer
`NoteHistory` SHALL store events in chronological order up to `max_events` (default 512) and `max_age_sec` (default 60 s), evicting the oldest **completed** events first, never evicting the active event (which is always the last element), with `clear()` dropping completed events only and `reset()` dropping everything.

#### Scenario: Exceeding max capacity
- **WHEN** 600 events are recorded with the last one still active
- **THEN** `len() == 512`, the oldest 88 are gone, and the active event is the last element

#### Scenario: Age pruning
- **WHEN** `prune(now_sec = 100.0)` is called with events ending at 10 s, 50 s, 99 s and an active event
- **THEN** only the event ending at 10 s is dropped (max age 60 s) and the active event stays

#### Scenario: Update without active event
- **WHEN** `update_active` is called when no event is active
- **THEN** it returns `false` and changes nothing
