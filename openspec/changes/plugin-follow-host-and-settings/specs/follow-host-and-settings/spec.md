# Spec: follow-host-and-settings

## ADDED Requirements

### Requirement: Dedicated "Follow Host" toggle button on top of the window
The top menu bar MUST display a toggle button labeled `"Follow Host"` bound to `NotefyParams.sync_transport` (keeping parameter ID `"sync_transport"`, display name `"Follow Host"`, default `true`), emitting a one-frame `UiActions.toggle_follow_host` pulse on click. The Settings drawer MUST NOT contain `"Sync Transport"`.

#### Scenario: Clicking "Follow Host" toggles the host parameter
- **WHEN** `snapshot.follow_host == true` and the user clicks the `"Follow Host"` button in the top menu bar
- **THEN** `UiActions.toggle_follow_host` is `true` for that frame and `false` on the next frame
- **AND** `editor.rs` toggles `params.sync_transport` from `true` to `false` via `begin_set_parameter` / `set_parameter` / `end_set_parameter`.

#### Scenario: Parameter ID remains "sync_transport" for DAW project compatibility
- **WHEN** `NotefyParams::default().param_map()` is inspected
- **THEN** the parameter ID `"sync_transport"` exists with display name `"Follow Host"` and default value `true` (`1.0`).

### Requirement: Automatic note-triggered recording and 5-second silence auto-stop when "Follow Host" is disabled
When `follow_host == false`, `UiPipeline` MUST keep `playhead_sec` frozen while idle, start recording on the first voiced frame (`voice_count > 0`), and auto-stop after `5.0` s of continuous silence, trimming the trailing `5.0` s by rewinding `playhead_sec` to the last active note's end so the next note appends immediately.

#### Scenario: Silence while idle does not advance the playhead
- **WHEN** `follow_host == false` and 10.0 seconds of unvoiced `PitchFrame`s (`voice_count == 0`) are pumped at `48_000.0` Hz
- **THEN** `snapshot.now_sec` remains `0.0` and `snapshot.events` remains empty.

#### Scenario: First voiced note starts recording and 5 seconds of silence auto-stops and trims trailing silence
- **WHEN** `follow_host == false`, `1.0` s of silence is pumped, followed by `0.5` s of A4 (440 Hz), followed by `5.2` s of silence at `48_000.0` Hz
- **THEN** A4 is recorded starting near `0.0` s (`start_sec < 0.1` s) and ending near `0.5` s (`0.4 <= end_sec <= 0.6` s)
- **AND** after the `5.0` s silence threshold is crossed, recording auto-stops and `snapshot.now_sec` is trimmed back to within `0.1` s of A4's `end_sec` (not `5.7` s).

#### Scenario: Next note after auto-stop appends immediately after the previous take
- **WHEN** after the auto-stop above, another `3.0` s of silence is pumped followed by `0.5` s of C5 (523.25 Hz)
- **THEN** `snapshot.events` contains both A4 and C5, and C5's `start_sec` is within `0.15` s of A4's `end_sec` (appended without the silence gap).

#### Scenario: Short silence (< 5.0 s) between notes does NOT stop recording
- **WHEN** `follow_host == false` and A4 (`0.5` s) is followed by `2.0` s of silence and then C5 (`0.5` s)
- **THEN** recording stays active across the `2.0` s gap, so C5 starts at `~2.5` s (`2.3 <= start_sec <= 2.7` s).

#### Scenario: Enabling "Follow Host" restores standard continuous host-synced recording
- **WHEN** `follow_host` is switched back to `true`
- **THEN** incoming frames advance `playhead_sec` continuously without waiting for a voiced note and without 5-second silence auto-stop.

### Requirement: Settings drawer ordered from most useful to least interesting
`settings::show` (`crates/notefy-plugin/src/settings.rs`) MUST render its rows in the exact order:
1. `"Max Voices"`
2. `"Noise Gate"`
3. `"Min Confidence"`
4. `"Min Note Duration"`
5. `"Accidentals"`
6. `"Show Confidence Meter"`
7. `"A4 Reference"`

#### Scenario: Settings row order constant matches specification
- **WHEN** `settings::SETTINGS_ORDER` is checked
- **THEN** it equals `["Max Voices", "Noise Gate", "Min Confidence", "Min Note Duration", "Accidentals", "Show Confidence Meter", "A4 Reference"]` (length `7`, no `"Sync Transport"`).
