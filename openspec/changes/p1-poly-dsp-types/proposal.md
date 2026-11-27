# Proposal: p1 — Polyphonic DSP Types & Contracts

## Why

Notefy's audio-to-UI pipeline (`rtrb` ring buffer) and note tracker currently pass a single-pitch `PitchEstimate` per analysis hop. Supporting polyphonic recognition with a configurable `max_voices` setting requires a fixed-size, `Copy`, zero-allocation polyphonic frame type and shared constants in `notefy-dsp` before the multi-F0 detector (`p2-a`) and polyphonic tracker (`p2-b`) can be built in parallel.

## What Changes

- Add `MAX_VOICES: usize = 8` constant to `notefy-dsp`.
- Add `PitchVoice` (`Copy`, `Clone`, `Debug`, `Default`, `PartialEq`) representing one detected pitch (`frequency_hz: f32`, `confidence: f32`).
- Add `PitchFrame` (`Copy`, `Clone`, `Debug`, `Default`, `PartialEq`) holding a fixed array `[PitchVoice; MAX_VOICES]`, `voice_count: u8`, `rms_db: f32`, and `timestamp_samples: u64`.
- Add helper methods on `PitchFrame`: `voices(&self) -> &[PitchVoice]`, `from_mono(est: PitchEstimate) -> Self`, and `primary_estimate(&self) -> PitchEstimate`.
- Keep `PitchEstimate` intact and re-exported from `notefy-dsp` so existing monophonic callers and tests continue to compile without breakage.

## Dependencies & Ownership

- **Depends on:** None (foundational package).
- **Unlocks:** `p2-a-multi-f0-detector` and `p2-b-poly-tracker-history` (which can run in parallel).
- **Owned crates/files:**
  - `crates/notefy-dsp/src/types.rs`
  - `crates/notefy-dsp/src/lib.rs`
- **Out of scope:**
  - Multi-F0 pitch detection algorithm (`p2-a`).
  - Polyphonic `NoteTracker` and `NoteHistory` (`p2-b`).
  - UI/HUD/plugin parameter wiring (`p3`, `p4`).
  - Guitar tab / fretboard mapping (explicitly out of scope).

## Capabilities

### New Capabilities
- `poly-dsp-types`: Fixed-size, real-time-safe polyphonic pitch frame types (`PitchVoice`, `PitchFrame`, `MAX_VOICES`) and monophonic interop helpers in `notefy-dsp`.

### Modified Capabilities
- None.

## Impact

- Purely additive changes in `crates/notefy-dsp/src/types.rs` and `crates/notefy-dsp/src/lib.rs`.
- `notefy-dsp` remains pure Rust (`std` + `realfft` only), with no `nih_plug`, `egui`, or `baseview` dependencies.
