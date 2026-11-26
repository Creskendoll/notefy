# Spec Delta

## Purpose
Defines real-time-safe monophonic pitch detection and noise gating in `notefy-dsp::pitch`, covering A0 (27.5 Hz) to C7 (2093 Hz).

## ADDED Requirements

### Requirement: Pre-Allocated Sliding Window Pitch Detection
`PitchDetector` SHALL pre-allocate all analysis buffers and FFT plans in `prepare(sample_rate)` and perform zero heap allocations during `push_samples()` / `push_stereo()`, SHALL emit exactly one `PitchEstimate` per hop (256 samples at 44.1/48 kHz) once the short window is filled, and SHALL treat empty input slices as a no-op.

#### Scenario: Variable DAW block sizes
- **WHEN** `push_samples()` is called with arbitrary slice lengths (0, 1, 64, 128, 256, 512, 1024, 4096) over the same 2 s signal
- **THEN** the emitted `PitchEstimate` sequence (timestamps and frequencies) is identical for every block-size choice, with zero heap allocations (verified by `assert_no_alloc` in `tests/no_alloc.rs`)

#### Scenario: Timestamps
- **WHEN** 48000 samples are pushed after `prepare(48000.0)`
- **THEN** every estimate's `timestamp_samples` is a multiple of the hop, strictly increasing by exactly one hop, and the last equals the largest hop multiple ≤ 48000

#### Scenario: Call before prepare / non-finite input
- **WHEN** `push_samples` is called before `prepare`, or the input contains NaN/inf
- **THEN** it does not panic and never emits NaN/inf in any `PitchEstimate` field

### Requirement: Accurate Monophonic Pitch Across A0–C7
`PitchDetector` SHALL estimate F0 for clean tones from `A0` (27.5 Hz) to `C7` (2093 Hz) within **±5 cents** (sine, sawtooth, Karplus-Strong pluck, piano-like partials) at 44.1, 48 and 96 kHz, with no octave errors, and `confidence >= 0.7` for voiced steady tones. Tones up to `C8` SHALL map to the correct semitone.

#### Scenario: Pure and harmonic tones across the range
- **WHEN** fed sines and sawtooth waves at A0 (27.5), E2 (82.41), A2 (110), A4 (440), C6 (1046.5), C7 (2093) Hz for 1 s each at 44.1 and 48 kHz
- **THEN** the median frequency of the last 0.5 s of each tone is within ±5 cents of the true value (`|1200·log2(f/f_true)| ≤ 5`) and median confidence ≥ 0.7

#### Scenario: Weak fundamental (piano-like low note)
- **WHEN** fed a synthetic tone at A1 (55 Hz) with partial amplitudes `[0.2, 1.0, 0.8, 0.6, 0.4]`
- **THEN** the reported frequency is 55 Hz (±5 cents), not 110 Hz

#### Scenario: Plucked decay and onset
- **WHEN** fed a Karplus-Strong pluck at E2 and one at A4, each decaying over 2 s
- **THEN** no voiced frame during the sustained part (first 1 s after the first 100 ms) deviates by more than a semitone from the true note

### Requirement: Silence and Noise Gating
`PitchDetector` SHALL emit `is_voiced = false`, `frequency_hz = 0.0`, `confidence = 0.0` when the short-window RMS is below the noise gate (default −50 dBFS, settable via `set_noise_gate_db`, clamped to [−100, −10] dB), with 3 dB release hysteresis, and SHALL NOT report voiced pitch for white noise at a level above the gate with confidence ≥ 0.7.

#### Scenario: Silence vs. tone
- **WHEN** fed 1 s of digital silence, then 1 s of A3 at −20 dBFS, then silence again
- **THEN** frames during silence have `is_voiced=false`, `rms_db == -120.0`, and the tone frames are voiced; the first voiced frame appears no later than 60 ms after the tone starts

#### Scenario: Quiet tone below the gate
- **WHEN** A3 is fed at −60 dBFS with the default gate (−50)
- **THEN** all frames are unvoiced; after `set_noise_gate_db(-70.0)` the same signal is voiced

#### Scenario: White noise
- **WHEN** 2 s of seeded white noise at −20 dBFS are fed
- **THEN** fewer than 5% of frames are voiced with `confidence >= 0.7`

### Requirement: Reproducible WAV Tooling
`examples/gen_test_wav.rs` SHALL generate deterministic WAV files and `examples/analyze_wav.rs` SHALL print one CSV line per estimate plus a summary, exiting with code 2 and a readable message on unsupported input.

#### Scenario: Round trip
- **WHEN** `gen_test_wav --kind pluck --freq 82.41 --dur 2 --rate 48000 --out /tmp/e2.wav` is followed by `analyze_wav /tmp/e2.wav`
- **THEN** the summary line shows `median_freq_hz` within ±5 cents of 82.41 and generating twice yields byte-identical files
