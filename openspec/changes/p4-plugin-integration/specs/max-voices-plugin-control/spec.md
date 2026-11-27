# Spec: max-voices-plugin-control

## ADDED Requirements

### Requirement: Max Voices host parameter
`NotefyParams` MUST expose a persisted, host-automatable integer parameter with ID `"max_voices"`, name `"Max Voices"`, range `1..=8`, and default `1`.

#### Scenario: Default parameter value is monophonic
- **WHEN** `NotefyParams::default()` is constructed
- **THEN** `params.max_voices.value()` equals `1`

#### Scenario: Parameter clamps to valid voice range
- **WHEN** `max_voices` is queried or mapped to `TrackerConfig`
- **THEN** values outside `1..=8` are clamped to `1..=8`

### Requirement: End-to-end polyphonic audio and offline clip pipeline
Setting `max_voices > 1` MUST configure both the audio-thread `PitchDetector` and UI-thread `NoteTracker` (as well as offline `analyze_clip`) to detect, track, and display up to `max_voices` simultaneous notes.

#### Scenario: Live stereo polyphonic capture populates VisualizerSnapshot
- **WHEN** `NotefyPlugin` with `max_voices = 4` processes 0.5 s of a C4+E4+G4 stereo buffer with `editor_open = true`, and `UiPipeline::pump` runs
- **THEN** `UiPipeline` snapshot `active_notes` and `events` contain C4, E4, and G4

#### Scenario: Offline clip analysis respects max_voices
- **WHEN** `clip::analyze_clip` runs on a 3-note chord `LoadedClip` with `TrackerConfig { max_voices: 4, .. }`
- **THEN** `AnalyzedClip.events` contains overlapping `NoteEvent`s for all 3 chord tones
