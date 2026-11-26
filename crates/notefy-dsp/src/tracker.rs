//! OWNER: p1b — replace the body, do not change the signature.
//!
//! Inert p0 stub; see `openspec/CONTRACTS.md` §5.3.

use crate::history::NoteHistory;
use crate::types::{AccidentalStyle, NoteInfo, PitchEstimate};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackerConfig {
    pub min_confidence: f32,
    pub min_note_duration_ms: f32,
    pub release_hang_ms: f32,
    pub hysteresis_cents: f32,
    pub a4_hz: f32,
    pub accidental_style: AccidentalStyle,
}

impl Default for TrackerConfig {
    fn default() -> Self {
        Self {
            min_confidence: 0.6,
            min_note_duration_ms: 40.0,
            release_hang_ms: 60.0,
            hysteresis_cents: 15.0,
            a4_hz: 440.0,
            accidental_style: AccidentalStyle::Sharps,
        }
    }
}

pub struct NoteTracker {
    config: TrackerConfig,
    sample_rate: f32,
    now_sec: f64,
}

impl NoteTracker {
    pub fn new(sample_rate: f32, config: TrackerConfig) -> Self {
        Self {
            config,
            sample_rate,
            now_sec: 0.0,
        }
    }

    /// Takes effect on the next frame; never splits the active note.
    pub fn set_config(&mut self, config: TrackerConfig) {
        self.config = config;
    }

    /// Also performs `reset()`.
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.reset();
    }

    /// Feed one frame. Creates / updates / closes events inside `history`.
    pub fn process(&mut self, est: &PitchEstimate, history: &mut NoteHistory) {
        let _ = (est, self.config, self.sample_rate, history);
    }

    /// Close the active note now. Idempotent.
    pub fn finish(&mut self, _history: &mut NoteHistory) {}

    /// Forget all tracking state (not the history). The id counter keeps counting.
    pub fn reset(&mut self) {
        self.now_sec = 0.0;
    }

    /// Stabilized note currently sounding, if any.
    pub fn active_note(&self) -> Option<NoteInfo> {
        None
    }

    /// Timestamp (seconds) of the most recently processed frame.
    pub fn now_sec(&self) -> f64 {
        self.now_sec
    }
}
