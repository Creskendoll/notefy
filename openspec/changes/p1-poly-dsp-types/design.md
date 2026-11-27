# Design: p1 — Polyphonic DSP Types & Contracts

## Architectural Context for Implementing Agent

- **Workspace layout:** `crates/notefy-dsp` (pure Rust: `std` + `realfft` only; **NO** `nih_plug`, `egui`, `baseview`), `crates/notefy-ui` (`egui 0.31` + `notefy-dsp`), `crates/notefy-plugin` (`nih_plug` + `notefy-dsp` + `notefy-ui`).
- **Hard invariant:** Types sent over `rtrb` from the audio thread MUST be `Copy`, fixed-size, and never allocate or contain `NaN`/`inf` in public outputs.

## Pinned Types & Signatures (`crates/notefy-dsp/src/types.rs`)

```rust
/// Maximum simultaneous voices supported by polyphonic detection and tracking.
pub const MAX_VOICES: usize = 8;

/// A single detected pitch within a `PitchFrame`. `Copy`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PitchVoice {
    pub frequency_hz: f32,
    pub confidence: f32, // 0.0..=1.0
}

/// One polyphonic pitch-analysis frame, emitted every hop. `Copy`, fixed-size for `rtrb`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PitchFrame {
    pub voices: [PitchVoice; MAX_VOICES],
    pub voice_count: u8,
    pub rms_db: f32,            // dBFS, [-120.0, 0.0]
    pub timestamp_samples: u64, // end of analysis window
}
```

### Pinned `Default` and Methods on `PitchFrame`

- `impl Default for PitchFrame`:
  - `voices: [PitchVoice::default(); MAX_VOICES]`
  - `voice_count: 0`
  - `rms_db: 0.0`
  - `timestamp_samples: 0`
- `pub fn voices(&self) -> &[PitchVoice]`:
  - Returns `&self.voices[..usize::from(self.voice_count).min(MAX_VOICES)]`.
- `pub fn from_mono(est: PitchEstimate) -> Self`:
  - Sanitizes `rms_db` (if finite, keep; else `-120.0`).
  - If `est.is_voiced && est.frequency_hz.is_finite() && est.frequency_hz > 0.0 && est.confidence.is_finite()`:
    - `voices[0] = PitchVoice { frequency_hz: est.frequency_hz, confidence: est.confidence.clamp(0.0, 1.0) }`
    - `voice_count = 1`
  - Else `voice_count = 0`.
- `pub fn primary_estimate(&self) -> PitchEstimate`:
  - Sanitizes `rms_db`: `let rms_db = if self.rms_db.is_finite() { self.rms_db } else { -120.0 };`.
  - If `let Some(v) = self.voices().first()` and `v.frequency_hz.is_finite() && v.frequency_hz > 0.0`:
    - `let confidence = if v.confidence.is_finite() { v.confidence.clamp(0.0, 1.0) } else { 0.0 };`
    - `PitchEstimate { frequency_hz: v.frequency_hz, confidence, rms_db, is_voiced: true, timestamp_samples: self.timestamp_samples }`
  - Else:
    - `PitchEstimate { frequency_hz: 0.0, confidence: 0.0, rms_db, is_voiced: false, timestamp_samples: self.timestamp_samples }`

### Re-exports (`crates/notefy-dsp/src/lib.rs`)

`pub use types::*;` is already present in `crates/notefy-dsp/src/lib.rs`, so `MAX_VOICES`, `PitchVoice`, and `PitchFrame` will be exported automatically at crate root `notefy_dsp::*`.

## Technical Decisions

1. **`MAX_VOICES = 8` fixed array vs. `Vec`:** Fixed `[PitchVoice; 8]` makes `PitchFrame` `Copy` (80 bytes) so `rtrb::RingBuffer<PitchFrame>` works with zero heap allocations on the audio thread.
2. **Keep `PitchEstimate` intact:** Preserving `PitchEstimate` prevents breaking `p2-a` and `p2-b` while they are developed in parallel.
