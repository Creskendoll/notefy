## ADDED Requirements

### Requirement: Playback availability and triggers

The system SHALL allow starting and stopping timeline note playback via the `Space` key (when no text input widget has keyboard focus) and via a toolbar `Play` / `Stop` button. Playback MUST be enabled in standalone mode and in VST3/CLAP mode when `Follow Host` is off, and MUST be disabled when `Follow Host` is on.

#### Scenario: Start and stop playback with Spacebar in standalone mode
- **WHEN** the application is in standalone mode with at least one note in the timeline and the user presses `Space` while no text field has focus
- **THEN** playback starts from the current playhead position, the toolbar button label changes to `Stop`, and pressing `Space` again stops playback in place

#### Scenario: Start playback in VST/CLAP mode when Follow Host is off
- **WHEN** the plugin is running in a DAW with `Follow Host` turned off and at least one note exists, and the user clicks `Play` or presses `Space`
- **THEN** playback starts from the current playhead position and mixes synthesized sine audio into the plugin output without requiring DAW transport playback

#### Scenario: Playback blocked when Follow Host is on
- **WHEN** the plugin is running in a DAW with `Follow Host` turned on
- **THEN** the toolbar `Play` button is disabled and pressing `Space` does not start playback

#### Scenario: Spacebar ignored while typing in a text field
- **WHEN** a text input widget (such as the instrument rename field) has keyboard focus and the user presses `Space`
- **THEN** the `Space` key inserts a space into the text field and does not toggle playback

#### Scenario: Spacebar with empty timeline is a no-op
- **WHEN** the timeline contains zero notes and the user presses `Space` or clicks `Play`
- **THEN** playback does not start and the playhead does not move

### Requirement: Polyphonic sine-wave synthesis matching click audition

During playback, the system SHALL synthesize active notes as pure sine waves at `midi_to_hz(midi + avg_cents / 100.0, a4_hz)` with `0.2` per-voice gain and `5 ms` raised-cosine fade. For `N > 1` simultaneous notes, summed output MUST scale by `1.0 / sqrt(N)` and stay finite within `[-1.0, 1.0]` at `44100`, `48000`, and `96000 Hz`.

#### Scenario: Single note playback matches click audition pitch and envelope
- **WHEN** a single note (`midi = 69`, `avg_cents = 0.0`, `start_sec = 0.0`, `end_sec = 0.5`, `a4_hz = 440.0`) is played back at `48000 Hz`
- **THEN** the rendered audio contains a `440.0 Hz` (±`0.5 Hz`) sine wave for `0.5 s` (±`1 ms`) with peak amplitude `0.2` (±`0.005`), `0.0` at the first and last sample, and zero `NaN` or `inf` samples

#### Scenario: Overlapping chord notes play simultaneously without clipping
- **WHEN** 8 simultaneous notes play at `48000 Hz`
- **THEN** all 8 frequencies are present in the output buffer and every output sample satisfies `sample.is_finite() && sample.abs() <= 1.0`

#### Scenario: Non-finite note fields do not produce non-finite audio
- **WHEN** a note has `avg_cents = NaN` or `a4_hz <= 0.0`
- **THEN** playback substitutes `0.0` cents and `440.0 Hz` A4 reference and emits only finite samples

### Requirement: Playhead advancement, end-of-sequence stop, and immediate flush

During playback, the playhead SHALL advance with the audio timeline and auto-stop at `max(end_sec) + 50 ms`. Starting at or past `max(end_sec)` MUST wrap to `0.0 s`. Stopping, seeking, clearing history, or enabling `Follow Host` MUST flush buffered audio within one callback (`<= 1024` samples at `48000 Hz`) with zero audio-thread allocations or locks.

#### Scenario: Playhead wraps to zero when starting at the end of the timeline
- **WHEN** the last note ends at `4.0 s`, the playhead is at `4.0 s` (or `4.5 s`), and the user starts playback
- **THEN** the playhead resets to `0.0 s` and playback starts from `0.0 s`

#### Scenario: Playback stops automatically after the last note finishes
- **WHEN** playback is active and the playhead reaches the maximum `end_sec` of all notes (`+ 50 ms` tail tolerance)
- **THEN** playback stops automatically and the toolbar button returns to `Play`

#### Scenario: Stop or seek flushes queued audio immediately
- **WHEN** playback is active and the user presses `Space` to stop or drags the ruler to seek
- **THEN** queued audio in the audition ring is discarded on the next audio callback so stale audio stops within one buffer without blocking or allocating on the audio thread

#### Scenario: Enabling Follow Host stops active playback
- **WHEN** playback is active in VST/CLAP mode and the user toggles `Follow Host` on
- **THEN** playback stops immediately and queued playback audio is flushed
