# Delta Specification: P7B — Settings Cleanup, Transport-First Default & History Punch-In Helper

## ADDED Requirements

### Requirement: Chronological Punch-In Truncation on NoteHistory
`NoteHistory::truncate_from(time_sec)` MUST remove all events with `start_sec >= time_sec`, MUST clamp any event spanning `time_sec` (`start_sec < time_sec` and `(is_active || end_sec > time_sec)`) to `end_sec = time_sec` and `is_active = false`, and MUST leave events with `end_sec <= time_sec` untouched.

#### Scenario: Truncating mid-timeline removes later notes and trims spanning note
- **GIVEN** a `NoteHistory` containing notes at `[0.0, 1.0]`, `[1.5, 3.0]`, and `[3.5, 4.5]`
- **WHEN** `truncate_from(2.0)` is called
- **THEN** `[0.0, 1.0]` is untouched, `[1.5, 3.0]` is trimmed to `[1.5, 2.0]` with `is_active = false`, and `[3.5, 4.5]` is removed

#### Scenario: Truncating at 0.0 clears all events
- **GIVEN** a `NoteHistory` containing 5 notes starting at `>= 0.0`
- **WHEN** `truncate_from(0.0)` is called
- **THEN** `NoteHistory::is_empty()` is `true`

#### Scenario: Non-finite or negative timestamp handled safely
- **GIVEN** a `NoteHistory` containing 2 notes at `[1.0, 2.0]` and `[3.0, 4.0]`
- **WHEN** `truncate_from(f64::NAN)` is called
- **THEN** `NoteHistory` is unchanged and does not panic
- **WHEN** `truncate_from(-5.0)` is called
- **THEN** it behaves identically to `truncate_from(0.0)` and clears all events starting at `>= 0.0`

### Requirement: Removal of Timeline Window Parameter and Setting
`NotefyParams` MUST NOT expose a `window_sec` / `Timeline Window` parameter, and the Settings drawer MUST NOT render a `Timeline Window` control.

#### Scenario: Parameter map excludes window_sec
- **WHEN** `NotefyParams::default().param_map()` is inspected
- **THEN** no parameter with id `"window_sec"` or name `"Timeline Window"` exists

### Requirement: Opt-In Show Confidence Meter Host Parameter
`NotefyParams` MUST expose a boolean host parameter with id `"show_confidence"`, name `"Show Confidence Meter"`, and default value `false`, and the Settings drawer MUST render a checkbox controlling it.

#### Scenario: Show Confidence Meter defaults to false and round-trips state
- **WHEN** `NotefyParams::default()` is constructed
- **THEN** `show_confidence_meter.value()` is `false` and the parameter normalizes/parses cleanly through `ParamPtr` for both `false` (`0.0`) and `true` (`1.0`)

### Requirement: Transport-Synced Recording Enabled by Default
`NotefyParams::sync_transport` MUST default to `true` so recording follows host song playback by default while remaining toggleable in the Settings drawer.

#### Scenario: Sync Transport defaults to true
- **WHEN** `NotefyParams::default()` is constructed
- **THEN** `sync_transport.value()` is `true` and `default_plain_value()` is `1.0`

### Requirement: Retained Accidentals Setting With Explanatory Tooltip
`NotefyParams` MUST retain the `"accidental"` (`"Accidentals"`) parameter defaulting to `Sharps`, and the Settings drawer MUST retain its control with a hover tooltip explaining sharp (`C#`) vs flat (`Db`) display.

#### Scenario: Accidentals parameter preserved
- **WHEN** `NotefyParams::default()` is constructed
- **THEN** `"accidental"` exists with name `"Accidentals"` and default `AccidentalStyleParam::Sharps`
