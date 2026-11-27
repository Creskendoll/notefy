# Spec: multi-f0-detection

## ADDED Requirements

### Requirement: Monophonic mode preserves MPM behavior
When `max_voices` is `1` (the default), `PitchDetector` MUST execute the existing monophonic MPM detector and emit at most `1` voice per `PitchFrame`.

#### Scenario: Single voice mode on A4 sine
- **WHEN** `PitchDetector` with `max_voices == 1` processes 0.5 s of 440.0 Hz sine at 48000 Hz
- **THEN** voiced frames have `voice_count == 1` and `voices()[0].frequency_hz` within `±1.5 Hz` of `440.0 Hz`

### Requirement: Polyphonic mode detects simultaneous harmonic notes
When `max_voices` is in `2..=8`, `PitchDetector` MUST detect simultaneous voiced pitches in `A0 (27.5 Hz)..=C7 (2093 Hz)` up to `max_voices` per frame.

#### Scenario: Detect C major triad (C4, E4, G4)
- **WHEN** `PitchDetector` with `max_voices == 4` processes 0.5 s of synthesized harmonic C4 (261.63 Hz) + E4 (329.63 Hz) + G4 (392.00 Hz) at 48000 Hz
- **THEN** stabilized voiced frames report `voice_count == 3` with detected frequencies matching C4, E4, and G4 within `±25 cents` and each voice having `confidence >= 0.60` (compatible with `TrackerConfig::default().min_confidence`)

#### Scenario: Detect octave dyad (C4 + C5)
- **WHEN** `PitchDetector` with `max_voices == 4` processes 0.5 s of synthesized harmonic C4 (261.63 Hz) + C5 (523.25 Hz) at 48000 Hz
- **THEN** stabilized voiced frames report both C4 and C5 within `±25 cents` without harmonic subtraction erasing C5

#### Scenario: Enforce max_voices upper bound
- **WHEN** `PitchDetector` with `max_voices == 2` processes a 3-note chord (C4 + E4 + G4)
- **THEN** every emitted `PitchFrame` has `voice_count <= 2`

### Requirement: Real-time audio-thread safety
`PitchDetector::push_samples_poly`, `push_stereo_poly`, `set_max_voices`, and `reset` MUST perform zero heap allocations, zero locks, and zero blocking I/O, and MUST handle empty slices as a no-op without emitting `NaN` or `inf`.

#### Scenario: Zero allocations during polyphonic processing
- **WHEN** `push_samples_poly` and `push_stereo_poly` run with `max_voices == 4` under `assert_no_alloc`
- **THEN** zero heap allocations occur and all emitted `frequency_hz`, `confidence`, and `rms_db` values are finite

#### Scenario: Empty slice is a no-op
- **WHEN** `push_samples_poly(&[], ...)` or `push_stereo_poly(&[], &[], ...)` is called
- **THEN** the callback is never invoked and detector state is unchanged
