//! OWNER: p1a — replace the body, do not change the signature.
//!
//! Inert p0 stub; see `openspec/CONTRACTS.md` §5.1.

use crate::types::PitchEstimate;

pub struct PitchDetector {
    samples_processed: u64,
}

impl PitchDetector {
    /// May allocate (not on the audio thread).
    pub fn new() -> Self {
        Self {
            samples_processed: 0,
        }
    }

    /// Allocates all buffers/FFT plans; implies `reset()`.
    pub fn prepare(&mut self, _sample_rate: f32) {
        self.reset();
    }

    /// Zero state, timestamp := 0, no allocation.
    pub fn reset(&mut self) {
        self.samples_processed = 0;
    }

    /// Default -50.0 dBFS, clamped to [-100, -10].
    pub fn set_noise_gate_db(&mut self, _db: f32) {}

    pub fn push_samples(&mut self, mono: &[f32], on_estimate: impl FnMut(PitchEstimate)) {
        let _ = (mono, on_estimate);
    }

    pub fn push_stereo(
        &mut self,
        left: &[f32],
        right: &[f32],
        on_estimate: impl FnMut(PitchEstimate),
    ) {
        let _ = (left, right, on_estimate);
    }

    pub fn samples_processed(&self) -> u64 {
        self.samples_processed
    }
}

impl Default for PitchDetector {
    fn default() -> Self {
        Self::new()
    }
}
