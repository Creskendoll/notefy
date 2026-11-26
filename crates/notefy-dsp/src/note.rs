//! Equal-temperament frequency-to-note quantization.
//!
//! See `openspec/CONTRACTS.md` §5.2.

use crate::types::{AccidentalStyle, NoteInfo};

pub use crate::types::{midi_octave, midi_to_hz, midi_to_label, midi_to_name};

/// Internal `f64` conversion for ±0.01 cent precision; `None` if inputs are non-finite or ≤ 0.
pub(crate) fn hz_to_midi_f64(freq_hz: f32, a4_hz: f32) -> Option<f64> {
    if !freq_hz.is_finite() || freq_hz <= 0.0 || !a4_hz.is_finite() || a4_hz <= 0.0 {
        return None;
    }

    let midi = 69.0 + 12.0 * (freq_hz as f64 / a4_hz as f64).log2();
    midi.is_finite().then_some(midi)
}

/// Returns `f32::NAN` only for non-finite or non-positive inputs; callers use
/// [`freq_to_note`].
pub fn hz_to_midi(freq_hz: f32, a4_hz: f32) -> f32 {
    hz_to_midi_f64(freq_hz, a4_hz).map_or(f32::NAN, |m| m as f32)
}

/// Quantize `freq_hz` to the nearest MIDI note (`0..=127`) and cents in `[-50.0, +50.0]`.
///
/// Ties halfway between semitones round away from zero (`f64::round`).
pub fn freq_to_note(freq_hz: f32, a4_hz: f32, style: AccidentalStyle) -> Option<NoteInfo> {
    let midi_f = hz_to_midi_f64(freq_hz, a4_hz)?;
    let rounded = midi_f.round();
    if !(0.0..=127.0).contains(&rounded) {
        return None;
    }

    let midi = rounded as u8;
    let cents = ((midi_f - rounded) * 100.0).clamp(-50.0, 50.0) as f32;
    let cents = if cents == 0.0 { 0.0 } else { cents };

    Some(NoteInfo {
        midi,
        name: midi_to_name(midi, style),
        octave: midi_octave(midi),
        cents,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a440() {
        let info = freq_to_note(440.0, 440.0, AccidentalStyle::Sharps).unwrap();
        assert_eq!(info.midi, 69);
        assert_eq!(info.name, "A");
        assert_eq!(info.octave, 4);
        assert!(info.cents.abs() < 1e-6);
        assert_eq!(midi_to_label(info.midi, AccidentalStyle::Sharps), "A4");
        assert!((hz_to_midi(440.0, 440.0) - 69.0).abs() < 1e-6);
    }

    #[test]
    fn e2_83_5hz_plus_22_8c() {
        let info = freq_to_note(83.5, 440.0, AccidentalStyle::Sharps).unwrap();
        assert_eq!(info.midi, 40);
        assert_eq!(info.name, "E");
        assert_eq!(info.octave, 2);
        assert!((info.cents - 22.8).abs() < 0.1, "got {}", info.cents);
        assert_eq!(midi_to_label(info.midi, AccidentalStyle::Sharps), "E2");
    }

    #[test]
    fn a432_reference() {
        let info = freq_to_note(432.0, 432.0, AccidentalStyle::Sharps).unwrap();
        assert_eq!(info.midi, 69);
        assert_eq!(info.name, "A");
        assert_eq!(info.octave, 4);
        assert!(info.cents.abs() < 0.01, "got {}", info.cents);
    }

    #[test]
    fn hz_440_with_a432_is_plus_31_8c() {
        let info = freq_to_note(440.0, 432.0, AccidentalStyle::Sharps).unwrap();
        assert_eq!(info.midi, 69);
        assert!((info.cents - 31.8).abs() < 0.1, "got {}", info.cents);
    }

    #[test]
    fn sharps_vs_flats_all_12_classes() {
        let expected_sharps = [
            "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
        ];
        let expected_flats = [
            "C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B",
        ];

        for i in 0u8..12 {
            let midi = 60 + i;
            let hz = midi_to_hz(midi as f32, 440.0);
            let sharp = freq_to_note(hz, 440.0, AccidentalStyle::Sharps).unwrap();
            let flat = freq_to_note(hz, 440.0, AccidentalStyle::Flats).unwrap();
            assert_eq!(sharp.midi, midi);
            assert_eq!(sharp.name, expected_sharps[i as usize]);
            assert_eq!(flat.name, expected_flats[i as usize]);
        }

        assert_eq!(midi_to_label(61, AccidentalStyle::Sharps), "C#4");
        assert_eq!(midi_to_label(61, AccidentalStyle::Flats), "Db4");
    }

    #[test]
    fn cents_always_within_50() {
        // Sweep 20 Hz to 5000 Hz in 1-cent steps.
        let mut step = 0i32;
        loop {
            let freq = (20.0_f64 * 2.0_f64.powf(step as f64 / 1200.0)) as f32;
            if freq > 5000.0 {
                break;
            }
            let info = freq_to_note(freq, 440.0, AccidentalStyle::Sharps).unwrap();
            assert!(
                info.cents.is_finite() && (-50.0..=50.0).contains(&info.cents),
                "freq {freq} produced out-of-range cents {}",
                info.cents
            );
            step += 1;
        }

        // Exact midpoint between A4 (69) and A#4 (70) rounds consistently away from zero.
        let mid_hz = (440.0_f64 * 2.0_f64.powf(0.5 / 12.0)) as f32;
        let mid = freq_to_note(mid_hz, 440.0, AccidentalStyle::Sharps).unwrap();
        assert!((-50.0..=50.0).contains(&mid.cents));
        assert!(mid.midi == 69 || mid.midi == 70);
        // Deterministic across calls.
        assert_eq!(
            freq_to_note(mid_hz, 440.0, AccidentalStyle::Sharps),
            Some(mid)
        );
    }

    #[test]
    fn invalid_inputs_none() {
        for bad_freq in [
            0.0,
            -5.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            20000.0,
        ] {
            assert!(
                freq_to_note(bad_freq, 440.0, AccidentalStyle::Sharps).is_none(),
                "expected None for freq {bad_freq}"
            );
        }
        for bad_a4 in [0.0, -440.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(
                freq_to_note(440.0, bad_a4, AccidentalStyle::Sharps).is_none(),
                "expected None for a4 {bad_a4}"
            );
            assert!(hz_to_midi(440.0, bad_a4).is_nan());
        }
        assert!(hz_to_midi(0.0, 440.0).is_nan());
        assert!(hz_to_midi(-10.0, 440.0).is_nan());
        assert!(hz_to_midi(f32::NAN, 440.0).is_nan());
        assert!(hz_to_midi(f32::INFINITY, 440.0).is_nan());
    }

    #[test]
    fn range_extremes_a0_c8() {
        let a0 = freq_to_note(27.5, 440.0, AccidentalStyle::Sharps).unwrap();
        assert_eq!(a0.midi, 21);
        assert_eq!(a0.name, "A");
        assert_eq!(a0.octave, 0);
        assert!(a0.cents.abs() < 1.0, "got {}", a0.cents);

        let c8 = freq_to_note(4186.0, 440.0, AccidentalStyle::Sharps).unwrap();
        assert_eq!(c8.midi, 108);
        assert_eq!(c8.name, "C");
        assert_eq!(c8.octave, 8);
        assert!(c8.cents.abs() < 1.0, "got {}", c8.cents);
    }
}
