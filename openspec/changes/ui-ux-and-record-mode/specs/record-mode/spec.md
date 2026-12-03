# Spec Delta

## Purpose

Defines armable sound-triggered recording (`Record` toggle), always-enabled Silence Auto-Stop, disarmed live-audio suppression, and coexistence between `Record` mode and timeline playback.

## ADDED Requirements

### Requirement: Record toggle arms and disarms live capture
The top menu bar in plugin (non-standalone) mode SHALL display a selectable toggle labeled `"Record"` backed by the persisted boolean host parameter with stable ID `"sync_transport"` (display name `"Record"`, default `true`). Clicking `"Record"` SHALL emit a one-frame toggle pulse and flip the parameter. In standalone mode, the `"Record"` toggle MUST be hidden.

#### Scenario: Record toggle defaults to armed in plugin mode
- **WHEN** the plugin is instantiated with default parameters at 48,000 Hz in non-standalone mode
- **THEN** the `"Record"` parameter value is `true` and the top menu bar displays `"Record"` in its selected state

#### Scenario: Disarmed Record ignores all incoming audio
- **WHEN** `"Record"` is `false` and a 440 Hz sine tone is processed at 48,000 Hz for 500 ms with editor open and host transport playing or paused
- **THEN** zero samples are analyzed, zero note events are emitted, and the timeline playhead remains unchanged (0.0 s drift)

#### Scenario: Standalone mode hides Record toggle
- **WHEN** the UI renders in standalone mode
- **THEN** no `"Record"` button is displayed in the top menu bar

### Requirement: Sound-triggered auto-recording while Record is active
When `"Record"` is `true` and no offline clip is loading, the plugin SHALL capture audio regardless of DAW `host_playing`. Pre-note silence MUST NOT advance the playhead. Any voiced frame (`voice_count > 0`) SHALL start recording at the playhead and auto-stop after continuous silence `>= silence_stop_sec` (default `2.0 s`, range `0.5..=10.0 s`, clamped `0.1..=60.0 s`), rewinding the playhead to the last active note within `<= 10.7 ms` at 48,000 Hz.

#### Scenario: Voiced input triggers recording while DAW transport is stopped
- **WHEN** `"Record"` is `true`, DAW transport `host_playing` is `false`, and a 440 Hz note is played for 400 ms at 48,000 Hz followed by 3.2 s of silence with `Silence Auto-Stop` at 2.0 s
- **THEN** the note is recorded onto the timeline, recording auto-stops after >= 2.0 s of silence, and the playhead rewinds to the end of the recorded note

#### Scenario: Pre-note silence does not advance the playhead
- **WHEN** `"Record"` is `true` and 2.0 s of unvoiced silence is processed at 48,000 Hz before any voiced note
- **THEN** the playhead remains at `0.0 s` and no live audio samples are appended to the re-analysis buffer

#### Scenario: Active clip loading suppresses live recording
- **WHEN** `"Record"` is `true` and an offline audio clip is still decoding/loading
- **THEN** incoming live frames and audio samples are drained and ignored without modifying the clip or playhead

### Requirement: Opening audio disarms Record and re-arming overwrites the clip
Opening or dropping an audio file SHALL set `"Record"` (`sync_transport`) to `false` and disarm live capture immediately. Manually re-enabling `"Record"` afterward SHALL record incoming voiced audio starting at the current playhead (`playhead_sec`), overwriting loaded clip notes from that position. If no seek occurs after loading, overwriting starts at the clip's playhead (`0.0 s`).

#### Scenario: Opening an audio file disarms Record
- **WHEN** an audio file is opened or dropped while `"Record"` is `true`
- **THEN** `"Record"` becomes `false`, live capture stops immediately, and the loaded clip's notes remain on the board

#### Scenario: Re-armed Record overwrites from the seek bar
- **WHEN** a loaded clip exists and the user re-enables `"Record"` and seeks to 0.5 s
- **THEN** incoming voiced audio records from 0.5 s, clip notes at or after 0.5 s are overwritten, and earlier clip notes remain

#### Scenario: Re-armed Record without seeking overwrites from the clip start
- **WHEN** a loaded clip exists, no seek occurs, and the user re-enables `"Record"` and plays
- **THEN** recording starts at the clip's playhead (`0.0 s`) and replaces the clip's notes

### Requirement: Silence Auto-Stop setting is always enabled in plugin mode
In the Settings panel in plugin (non-standalone) mode, the `"Silence Auto-Stop"` label and slider (`0.5..=10.0 s`, step `0.1 s`, default `2.0 s`) SHALL remain enabled and interactive whether `"Record"` is `true` or `false`. In standalone mode, `"Silence Auto-Stop"` MUST remain hidden.

#### Scenario: Silence Auto-Stop is interactive when Record is active
- **WHEN** `"Record"` is `true` and the user opens the Settings drawer in plugin mode and adjusts the `"Silence Auto-Stop"` slider
- **THEN** the slider is enabled and updates the `"silence_auto_stop"` host parameter

#### Scenario: Silence Auto-Stop remains hidden in standalone mode
- **WHEN** the Settings drawer is opened in standalone mode
- **THEN** the `"Silence Auto-Stop"` row is not rendered

### Requirement: Timeline playback coexists with active Record mode
Timeline playback (triggered by the Play/Stop icon button or the `Space` shortcut) SHALL be enabled whenever at least one note event exists on the board, regardless of whether `"Record"` is `true` or `false`. While playback is running with `"Record"` active, the arrival of an incoming voiced frame (`voice_count > 0`) MUST stop timeline playback immediately (flushing queued audition audio) and start recording at the current playhead.

#### Scenario: Playback starts and stops while Record is active
- **WHEN** `"Record"` is `true`, at least 1 completed note exists on the board, and the user toggles playback via `Space` or the Play/Stop icon button
- **THEN** timeline playback starts (`is_playing == true`), and toggling again stops playback (`is_playing == false`)

#### Scenario: Incoming voiced sound interrupts playback and starts recording
- **WHEN** `"Record"` is `true`, timeline playback is running (`is_playing == true`), and a voiced frame (`voice_count > 0`, 440 Hz at 48,000 Hz) arrives
- **THEN** timeline playback stops (`is_playing == false`), the audition ring flush epoch increments by 1, and auto-recording begins immediately

#### Scenario: Playback stays disabled when the board is empty
- **WHEN** `"Record"` is `true` and the board contains 0 note events
- **THEN** pressing `Space` does not emit a playback toggle and the Play/Stop button is disabled

### Requirement: Settings drawer offers a Reset button on rows that differ from default
In the Settings drawer, every row whose current value differs from its parameter default SHALL render a compact `"Reset"` button next to the control. Clicking `"Reset"` SHALL restore that single host parameter to its default value, leaving all other settings unchanged. Rows already at their default value MUST NOT show a `"Reset"` button.

#### Scenario: Reset restores one changed setting
- **WHEN** the user changes `"Noise Gate"` away from its default in the Settings drawer
- **THEN** a `"Reset"` button appears next to `"Noise Gate"`, and clicking it restores `"Noise Gate"` to its default while every other setting keeps its value and the button disappears

#### Scenario: Default-valued rows hide the Reset button
- **WHEN** every Settings row equals its default value
- **THEN** no `"Reset"` button is rendered in the Settings drawer

#### Scenario: Reset re-syncs the audio pipeline
- **WHEN** the user resets a setting that feeds detection or recording
- **THEN** the host applies the default through the parameter setter and calls the pipeline sync so the next processed frame uses the default value
