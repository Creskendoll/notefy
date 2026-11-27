# Delta Specification: P7C — Seek-Bar Recording, Left-Anchored Playback & Mute-Safe Persistence Wiring

## ADDED Requirements

### Requirement: Recording Anchored at Timeline Start or Seek Position
`UiPipeline` MUST anchor recorded note timestamps to its `playhead_sec` (starting at `0.0 s` initially and after `Clear`), so recording from song playback begins at `0.0 s` on the left edge of the timeline rather than mid-timeline.

#### Scenario: First playback after idle silence records starting at 0.0 s
- **GIVEN** a freshly opened plugin where `playhead_sec == 0.0` and the host stayed paused for `5.0 s` before starting playback
- **WHEN** the host plays a `440 Hz` tone for `1.0 s`
- **THEN** the recorded `A4` `NoteEvent` has `start_sec < 0.15 s` and `snapshot.now_sec` advances from `0.0` to `~1.0 s`

#### Scenario: Clear resets playhead to 0.0 s for the next take
- **GIVEN** recorded notes up to `playhead_sec == 8.0 s`
- **WHEN** `UiActions { clear_history: true, .. }` is applied and playback resumes
- **THEN** `playhead_sec` resets to `0.0 s` and newly recorded notes start near `0.0 s`

### Requirement: Seek Bar Punch-In Recording
`UiPipeline::seek_to(target_sec)` MUST move `playhead_sec` to `target_sec.max(0.0)` without erasing existing notes on seek alone, and MUST truncate overlapping notes from `target_sec` onward once new playback frames arrive to record.

#### Scenario: Moving seek bar does not erase existing notes
- **GIVEN** recorded notes at `[0.0, 2.0]` and `[3.0, 5.0]` with `playhead_sec == 5.0`
- **WHEN** `pipeline.seek_to(1.5)` is called while paused
- **THEN** `snapshot.now_sec == 1.5` and both existing notes remain intact in `snapshot.events`

#### Scenario: Playback after seeking punches in at the seek position
- **GIVEN** recorded notes at `[0.0, 2.0]` (`C4`) and `[3.0, 5.0]` (`E4`) and `pipeline.seek_to(1.5)` was called
- **WHEN** new voiced frames (`A4`, `0.5 s` duration) arrive during playback
- **THEN** `C4` is trimmed to `[0.0, 1.5]`, `E4` is removed, the new `A4` note is recorded starting near `1.5 s`, and `playhead_sec` advances to `~2.0 s`

### Requirement: Mute, Bypass, and Editor Reopen Preserve Recorded Notes
`Plugin::reset()`, host mute/bypass cycles, and editor close/reopen MUST NOT clear `NoteHistory` or a loaded audio clip; they MUST only close any active note, drain stale ring items, and re-anchor detector timestamps to the current `playhead_sec`.

#### Scenario: Muting and unmuting plugin preserves all recorded notes
- **GIVEN** `NoteHistory` contains 2 recorded notes (`C4`, `E4`) up to `playhead_sec == 4.0`
- **WHEN** `Plugin::reset()` is called (simulating FL Studio channel rack / mixer slot mute-unmute) and `pipeline.pump()` runs
- **THEN** both `C4` and `E4` remain in `snapshot.events`, `playhead_sec` remains `4.0`, and subsequent playback continues recording from `4.0`

#### Scenario: Closing and reopening the editor preserves recorded notes
- **GIVEN** `NoteHistory` contains 2 recorded notes up to `playhead_sec == 4.0`
- **WHEN** the editor closes and reopens (`mark_opened()` + audio-thread reopen epoch bump)
- **THEN** both notes remain in `snapshot.events` and `playhead_sec` remains `4.0`

### Requirement: End-to-End Wiring of Confidence Meter Setting and Seek Actions
The plugin editor MUST pass `params.show_confidence_meter.value()` to `NotefyUi::set_show_confidence_meter`, MUST forward `UiActions::seek_to_sec` to `UiPipeline::seek_to`, and MUST NOT call `NotefyUi::set_frozen`.

#### Scenario: Show Confidence Meter parameter controls HUD meter visibility
- **GIVEN** `params.show_confidence_meter` is toggled from `false` to `true`
- **WHEN** the editor update frame runs
- **THEN** `NotefyUi::show_confidence_meter()` reflects `true` (and `false` by default)
