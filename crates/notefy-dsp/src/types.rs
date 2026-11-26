//! Shared, frozen data types and pure music helpers.
//!
//! Owner: p0. Phase 1 agents must not change this file; see
//! `openspec/CONTRACTS.md` §4 and the Contract Bump Protocol.

/// One pitch-analysis frame, emitted every hop. `Copy`, 24 bytes → cheap to send through rtrb.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PitchEstimate {
    pub frequency_hz: f32, // 0.0 when !is_voiced
    pub confidence: f32,   // 0.0..=1.0 (MPM clarity)
    pub rms_db: f32,       // dBFS, [-120, 0]
    pub is_voiced: bool,
    pub timestamp_samples: u64, // end of analysis window, see conventions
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
    pub start_sec: f64, // timestamp of the FIRST frame of the note (backdated, see p1b)
    pub end_sec: f64,   // timestamp of the LAST voiced frame so far; == now for the active note
    pub avg_cents: f32, // mean cents deviation over the note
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
}
