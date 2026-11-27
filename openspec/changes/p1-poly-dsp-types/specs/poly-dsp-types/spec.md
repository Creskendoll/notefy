# Spec: poly-dsp-types

## ADDED Requirements

### Requirement: Fixed-size polyphonic pitch frame type
`notefy-dsp` MUST provide a `Copy`, non-allocating `PitchFrame` type with capacity `MAX_VOICES = 8` for lock-free ring-buffer transport between the audio and UI threads.

#### Scenario: Construct empty unvoiced frame
- **WHEN** `PitchFrame::default()` is created
- **THEN** `voice_count` is `0`, `voices()` returns an empty slice `&[]`, `rms_db` is `0.0`, and `timestamp_samples` is `0`

#### Scenario: Slice active voices clamps to MAX_VOICES
- **WHEN** `PitchFrame` has `voice_count` set to `12` (exceeding `MAX_VOICES = 8`)
- **THEN** `frame.voices()` returns a slice of length `8` without panicking

### Requirement: Monophonic interoperability helpers
`PitchFrame` MUST convert losslessly from `PitchEstimate` and project back to a primary `PitchEstimate` so existing monophonic callers remain compatible.

#### Scenario: Convert voiced monophonic estimate to PitchFrame
- **WHEN** `PitchFrame::from_mono(est)` is called with `est.is_voiced == true`, `frequency_hz = 440.0`, `confidence = 0.92`, `rms_db = -18.0`, `timestamp_samples = 1024`
- **THEN** `voice_count` is `1`, `voices()[0]` has `frequency_hz == 440.0` and `confidence == 0.92`, and `primary_estimate()` equals `est`

#### Scenario: Convert unvoiced or non-finite monophonic estimate to PitchFrame
- **WHEN** `PitchFrame::from_mono(est)` is called with `est.is_voiced == false` or `est.frequency_hz = f32::NAN`
- **THEN** `voice_count` is `0`, `voices()` is empty, and `primary_estimate().is_voiced` is `false`

#### Scenario: primary_estimate sanitizes non-finite confidence and rms_db
- **WHEN** a `PitchFrame` is constructed directly with `voices[0] = PitchVoice { frequency_hz: 440.0, confidence: f32::NAN }`, `voice_count = 1`, and `rms_db = f32::NAN`
- **THEN** `primary_estimate()` returns `is_voiced == true`, `confidence == 0.0`, and `rms_db == -120.0` (no `NaN` or `inf` emitted)
