//! Shared data types and pure music helpers.

/// One pitch-analysis frame, emitted every hop. `Copy`, 24 bytes → cheap to send through rtrb.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PitchEstimate {
    pub frequency_hz: f32, // 0.0 when !is_voiced
    pub confidence: f32,   // 0.0..=1.0 (MPM clarity)
    pub rms_db: f32,       // dBFS, [-120, 0]
    pub is_voiced: bool,
    pub timestamp_samples: u64, // end of analysis window, see conventions
}

/// Maximum simultaneous voices supported by polyphonic detection and tracking.
pub const MAX_VOICES: usize = 8;

/// A single detected pitch within a `PitchFrame`. `Copy`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PitchVoice {
    pub frequency_hz: f32,
    pub confidence: f32, // 0.0..=1.0
}

/// One polyphonic pitch-analysis frame, emitted every hop. `Copy`, fixed-size for rtrb.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PitchFrame {
    pub voices: [PitchVoice; MAX_VOICES],
    pub voice_count: u8,
    pub rms_db: f32,            // dBFS, [-120, 0]
    pub timestamp_samples: u64, // end of analysis window
}

impl Default for PitchFrame {
    fn default() -> Self {
        Self {
            voices: [PitchVoice::default(); MAX_VOICES],
            voice_count: 0,
            rms_db: 0.0,
            timestamp_samples: 0,
        }
    }
}

impl PitchFrame {
    /// Active voices only; a `voice_count` above `MAX_VOICES` is clamped instead of panicking.
    pub fn voices(&self) -> &[PitchVoice] {
        &self.voices[..usize::from(self.voice_count).min(MAX_VOICES)]
    }

    /// Wraps a monophonic estimate; unvoiced or non-finite input yields an empty frame.
    pub fn from_mono(est: PitchEstimate) -> Self {
        let mut frame = Self {
            rms_db: if est.rms_db.is_finite() {
                est.rms_db
            } else {
                -120.0
            },
            timestamp_samples: est.timestamp_samples,
            ..Self::default()
        };
        if est.is_voiced
            && est.frequency_hz.is_finite()
            && est.frequency_hz > 0.0
            && est.confidence.is_finite()
        {
            frame.voices[0] = PitchVoice {
                frequency_hz: est.frequency_hz,
                confidence: est.confidence.clamp(0.0, 1.0),
            };
            frame.voice_count = 1;
        }
        frame
    }

    /// First voice as a monophonic estimate, sanitizing non-finite values.
    pub fn primary_estimate(&self) -> PitchEstimate {
        let rms_db = if self.rms_db.is_finite() {
            self.rms_db
        } else {
            -120.0
        };
        let (frequency_hz, confidence, is_voiced) = match self.voices().first() {
            Some(v) if v.frequency_hz.is_finite() && v.frequency_hz > 0.0 => (
                v.frequency_hz,
                if v.confidence.is_finite() {
                    v.confidence.clamp(0.0, 1.0)
                } else {
                    0.0
                },
                true,
            ),
            _ => (0.0, 0.0, false),
        };
        PitchEstimate {
            frequency_hz,
            confidence,
            rms_db,
            is_voiced,
            timestamp_samples: self.timestamp_samples,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AccidentalStyle {
    #[default]
    Sharps,
    Flats,
}

/// Quantized note + deviation. `Copy`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoteInfo {
    pub midi: u8,
    pub name: &'static str, // pitch class only: "C#" / "Db" / "A"
    pub octave: i8,
    pub cents: f32, // [-50, +50]
}

/// A (possibly still running) note on the timeline. `Copy`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoteEvent {
    pub id: u64, // unique, strictly increasing per tracker (never reused, survives clear)
    pub midi: u8,
    pub start_sec: f64,  // timestamp of the FIRST frame of the note (backdated)
    pub end_sec: f64,    // timestamp of the LAST voiced frame so far; == now for the active note
    pub avg_cents: f32,  // mean cents deviation over the note
    pub confidence: f32, // mean confidence over the note
    pub is_active: bool, // true while the note is still sounding
}

const SHARP_NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];
const FLAT_NAMES: [&str; 12] = [
    "C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B",
];

/// `midi/12 - 1` (MIDI 60 = C4).
pub fn midi_octave(midi: u8) -> i8 {
    (midi / 12) as i8 - 1
}

/// Pitch class only (`"C#"` or `"Db"`).
pub fn midi_to_name(midi: u8, style: AccidentalStyle) -> &'static str {
    let idx = (midi % 12) as usize;
    match style {
        AccidentalStyle::Sharps => SHARP_NAMES[idx],
        AccidentalStyle::Flats => FLAT_NAMES[idx],
    }
}

/// Name plus octave (`"C#4"`). Allocates; UI thread only.
pub fn midi_to_label(midi: u8, style: AccidentalStyle) -> String {
    format!("{}{}", midi_to_name(midi, style), midi_octave(midi))
}

/// `a4_hz * 2^((midi - 69) / 12)`.
pub fn midi_to_hz(midi: f32, a4_hz: f32) -> f32 {
    a4_hz * 2.0_f32.powf((midi - 69.0) / 12.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn octave_convention() {
        assert_eq!(midi_octave(60), 4);
        assert_eq!(midi_octave(21), 0);
        assert_eq!(midi_octave(0), -1);
        assert_eq!(midi_octave(127), 9);
    }

    #[test]
    fn all_midi_names_both_styles() {
        for midi in 0u8..=127 {
            let sharp = midi_to_name(midi, AccidentalStyle::Sharps);
            let flat = midi_to_name(midi, AccidentalStyle::Flats);
            assert!(SHARP_NAMES.contains(&sharp), "midi {midi} sharp {sharp}");
            assert!(FLAT_NAMES.contains(&flat), "midi {midi} flat {flat}");
            assert_eq!(
                midi_to_label(midi, AccidentalStyle::Sharps),
                format!("{sharp}{}", midi_octave(midi))
            );
            assert_eq!(
                midi_to_label(midi, AccidentalStyle::Flats),
                format!("{flat}{}", midi_octave(midi))
            );
        }
    }

    #[test]
    fn labels_use_the_expected_spelling() {
        assert_eq!(midi_to_label(61, AccidentalStyle::Sharps), "C#4");
        assert_eq!(midi_to_label(61, AccidentalStyle::Flats), "Db4");
        assert_eq!(midi_to_label(21, AccidentalStyle::Sharps), "A0");
        assert_eq!(midi_to_label(60, AccidentalStyle::Sharps), "C4");
    }

    #[test]
    fn midi_69_is_a4() {
        assert_eq!(midi_to_hz(69.0, 440.0), 440.0);
        assert_eq!(midi_to_hz(69.0, 432.0), 432.0);
        assert!((midi_to_hz(57.0, 440.0) - 220.0).abs() < 1e-3);
        assert!((midi_to_hz(21.0, 440.0) - 27.5).abs() < 1e-3);
    }

    #[test]
    fn pitch_frame_default_is_empty() {
        let frame = PitchFrame::default();
        assert_eq!(frame.voice_count, 0);
        assert!(frame.voices().is_empty());
        assert_eq!(frame.rms_db, 0.0);
        assert_eq!(frame.timestamp_samples, 0);
        assert!(!frame.primary_estimate().is_voiced);
    }

    #[test]
    fn pitch_frame_voices_clamps_to_max_voices() {
        let frame = PitchFrame {
            voice_count: 12,
            ..PitchFrame::default()
        };
        assert_eq!(frame.voices().len(), MAX_VOICES);
    }

    #[test]
    fn pitch_frame_mono_roundtrip_voiced_and_unvoiced() {
        let voiced = PitchEstimate {
            frequency_hz: 440.0,
            confidence: 0.92,
            rms_db: -18.0,
            is_voiced: true,
            timestamp_samples: 1024,
        };
        let frame = PitchFrame::from_mono(voiced);
        assert_eq!(frame.voice_count, 1);
        assert_eq!(frame.voices()[0].frequency_hz, 440.0);
        assert_eq!(frame.voices()[0].confidence, 0.92);
        assert_eq!(frame.primary_estimate(), voiced);

        let unvoiced = PitchEstimate {
            is_voiced: false,
            ..voiced
        };
        let frame = PitchFrame::from_mono(unvoiced);
        assert_eq!(frame.voice_count, 0);
        assert!(frame.voices().is_empty());
        assert!(!frame.primary_estimate().is_voiced);
    }

    #[test]
    fn pitch_frame_rejects_nan_frequency() {
        let est = PitchEstimate {
            frequency_hz: f32::NAN,
            is_voiced: true,
            ..PitchEstimate::default()
        };
        let frame = PitchFrame::from_mono(est);
        assert_eq!(frame.voice_count, 0);
        assert!(frame.voices().is_empty());
        assert!(!frame.primary_estimate().is_voiced);
    }

    #[test]
    fn pitch_frame_primary_estimate_sanitizes_non_finite() {
        let frame = PitchFrame {
            voices: [PitchVoice {
                frequency_hz: 440.0,
                confidence: f32::NAN,
            }; MAX_VOICES],
            voice_count: 1,
            rms_db: f32::NAN,
            timestamp_samples: 0,
        };
        let est = frame.primary_estimate();
        assert!(est.is_voiced);
        assert_eq!(est.confidence, 0.0);
        assert_eq!(est.rms_db, -120.0);
    }
}
