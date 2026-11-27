# Spec Delta: permanent-note-history

## Purpose

Ensures captured `NoteEvent`s remain permanently in `NoteHistory` without time-based expiration or premature FIFO eviction until the user explicitly clears or resets the board.

## ADDED Requirements

### Requirement: Permanent history disables time-based pruning
`NoteHistory::new_permanent()` SHALL create a history instance that never drops completed events based on `now_sec` or elapsed time.

#### Scenario: Notes survive arbitrary elapsed audio time
- **WHEN** `NoteHistory::new_permanent()` has 100 completed `NoteEvent`s ending between `0.5 s` and `30.0 s` and `prune(86_400.0)` (24 hours) is called
- **THEN** `history.len()` SHALL remain `100` and all 100 events SHALL be preserved in chronological order

#### Scenario: Non-finite timestamps do not corrupt permanent history
- **WHEN** `prune(f64::NAN)` or `prune(f64::INFINITY)` is called on a `NoteHistory::new_permanent()` instance
- **THEN** no panic SHALL occur and all existing events SHALL remain intact

### Requirement: Permanent history retains large note counts without FIFO eviction
`NoteHistory::new_permanent()` SHALL retain more than 512 completed events without evicting older notes.

#### Scenario: More than 512 events are retained
- **WHEN** `10_000` completed `NoteEvent`s are recorded into `NoteHistory::new_permanent()` and `prune(10_000.0)` is called
- **THEN** `history.len()` SHALL equal `10_000` and the first event (`id = 1`) SHALL still be at index `0`

### Requirement: Explicit clear and reset still remove events
Permanent history SHALL still remove completed events on `clear()` (preserving the active event) and remove all events on `reset()`.

#### Scenario: Clear drops completed events while keeping active event
- **WHEN** `NoteHistory::new_permanent()` has 5 completed events and 1 active event and `clear()` is called
- **THEN** `history.len()` SHALL equal `1` and `history.active()` SHALL be `Some`

#### Scenario: Bounded constructor remains backward-compatible
- **WHEN** `NoteHistory::new(512, 60.0)` is constructed and `prune(120.0)` is called after an event ending at `10.0 s`
- **THEN** the expired event SHALL still be dropped as before
