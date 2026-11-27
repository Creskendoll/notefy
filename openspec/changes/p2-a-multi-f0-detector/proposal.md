# Proposal: p2-a — Multi-F0 Polyphonic Pitch Detector

## Why

Notefy's `PitchDetector` currently uses monophonic MPM (`WindowWorkspace`), which produces pitch-jumping or low-confidence output when chords or multiple simultaneous notes are played. Adding a real-time-safe multi-F0 estimator when `max_voices > 1` while keeping MPM for `max_voices == 1` preserves monophonic accuracy and enables polyphonic recognition.

## What Changes

- Add `crates/notefy-dsp/src/multi_f0.rs` implementing a zero-allocation, iterative spectral-salience + harmonic-subtraction multi-F0 estimator (`MultiF0Workspace`) using `realfft`.
- Extend `PitchDetector` in `crates/notefy-dsp/src/pitch.rs` with:
  - `set_max_voices(&mut self, max_voices: u8)` (clamped `1..=MAX_VOICES as u8`, default `1`, no allocation).
  - `push_samples_poly(&mut self, mono: &[f32], on_frame: impl FnMut(PitchFrame))` and `push_stereo_poly(...)`.
  - When `max_voices == 1`, execute the existing MPM path untouched and emit `PitchFrame::from_mono(...)`.
  - When `max_voices > 1`, execute `MultiF0Workspace::analyze(...)` and emit up to `max_voices` detected `PitchVoice`s per hop.
- Extend `crates/notefy-dsp/tests/no_alloc.rs` to prove zero heap allocations for `max_voices = 4` as well as `max_voices = 1`.
- Add `crates/notefy-dsp/tests/multi_f0.rs` testing two-note intervals, major/minor triads, octave dyads, and `max_voices` cap enforcement across 44.1 kHz and 48 kHz.
- Extend `gen_test_wav` (`--chord`) and `analyze_wav` (`--max-voices`) examples for local CLI validation.

## Dependencies & Ownership

- **Depends on:** `p1-poly-dsp-types` (`PitchFrame`, `PitchVoice`, `MAX_VOICES`).
- **Parallelizable with:** `p2-b-poly-tracker-history`.
- **Owned crates/files:**
  - `crates/notefy-dsp/src/multi_f0.rs` (new)
  - `crates/notefy-dsp/src/pitch.rs`
  - `crates/notefy-dsp/src/lib.rs` (add `pub mod multi_f0;` or `mod multi_f0;`)
  - `crates/notefy-dsp/tests/no_alloc.rs`
  - `crates/notefy-dsp/tests/multi_f0.rs` (new)
  - `crates/notefy-dsp/examples/gen_test_wav.rs`
  - `crates/notefy-dsp/examples/analyze_wav.rs`
- **Out of scope:**
  - `NoteTracker`, `NoteHistory`, `midi.rs` (`p2-b`).
  - `notefy-ui` and `notefy-plugin` (`p3`, `p4`).
  - Guitar tab / fretboard mapping.

## Capabilities

### New Capabilities
- `multi-f0-detection`: Real-time-safe polyphonic multi-F0 pitch detection in `notefy-dsp` gated by `max_voices` (`1` = MPM, `2..=8` = iterative spectral salience + harmonic subtraction).

### Modified Capabilities
- None.

## Impact

- `notefy-dsp` remains pure Rust (`std` + `realfft` only).
- Existing `PitchDetector::push_samples` / `push_stereo` signatures and monophonic MPM behavior remain unchanged.
