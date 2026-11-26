# Spec Delta

## Purpose
Defines equal-temperament frequency-to-note quantization in `notefy-dsp::note`.

## ADDED Requirements

### Requirement: Frequency to Note and Cents Mapping
`freq_to_note(freq_hz, a4_hz, style)` SHALL map any positive finite frequency to the nearest MIDI note (`0..=127`), pitch-class name (`#` or `b` per `AccidentalStyle`), octave (`midi/12 − 1`, so MIDI 60 = C4), and cents deviation in `[-50.0, +50.0]` relative to `a4_hz`. It SHALL return `None` for `freq_hz <= 0`, NaN/inf, `a4_hz <= 0`, or results outside `0..=127`.

#### Scenario: Standard A440 and sharp note
- **WHEN** converting `440.0 Hz` (`a4_hz = 440.0`), the result is MIDI `69`, name `"A"`, octave `4`, `0.0` cents; when converting `83.5 Hz`, the result is MIDI `40`, name `"E"`, octave `2`, `+22.8` cents (±0.1)
- **THEN** `midi_to_label` formats them as `"A4"` and `"E2"`, and MIDI `61` as `"C#4"` for `Sharps` and `"Db4"` for `Flats`

#### Scenario: Alternate A4 reference
- **WHEN** converting `432.0 Hz` with `a4_hz = 432.0`
- **THEN** the result is MIDI `69`, `"A"`, octave 4, `0.0` cents (±0.01); converting `440.0 Hz` with `a4_hz = 432.0` gives MIDI `69` with ≈ `+31.8` cents

#### Scenario: Cents boundaries and invalid input
- **WHEN** converting a frequency exactly between two semitones, `0.0`, `-5.0`, `NaN`, `f32::INFINITY`, or `20000.0 Hz`
- **THEN** cents are always within `[-50, 50]` for valid results (the tie rounds consistently), and the invalid/out-of-range inputs return `None`

#### Scenario: Range extremes
- **WHEN** converting `27.5 Hz` and `4186.0 Hz`
- **THEN** results are MIDI 21 (`"A"`, octave 0) and MIDI 108 (`"C"`, octave 8) with |cents| < 1
