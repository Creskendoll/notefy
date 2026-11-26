//! OWNER: p1b — replace the body, do not change the signature.
//!
//! Inert p0 stub; see `openspec/CONTRACTS.md` §5.2.

use crate::types::{AccidentalStyle, NoteInfo};

pub use crate::types::{midi_octave, midi_to_hz, midi_to_label, midi_to_name};

/// Returns `f32::NAN` only for non-finite or non-positive inputs; callers use
/// [`freq_to_note`].
pub fn hz_to_midi(freq_hz: f32, a4_hz: f32) -> f32 {
    if !freq_hz.is_finite() || freq_hz <= 0.0 || !a4_hz.is_finite() || a4_hz <= 0.0 {
        return f32::NAN;
    }

    69.0 + 12.0 * (freq_hz / a4_hz).log2()
}

pub fn freq_to_note(_freq_hz: f32, _a4_hz: f32, _style: AccidentalStyle) -> Option<NoteInfo> {
    None
}
