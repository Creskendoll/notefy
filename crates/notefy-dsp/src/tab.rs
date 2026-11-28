//! Guitar tablature data types and generation entry point.

pub mod library;
mod solver;

pub use library::{
    ActiveInstrumentSnapshot, InstrumentAction, InstrumentEntry, InstrumentError, InstrumentLibrary,
};

pub const MAX_TAB_VARIANTS: usize = 3;
pub const MAX_CLUSTER_FRETS: u8 = 5;
pub const CHORD_WINDOW_SEC: f64 = 0.030;
pub const OVERLAP_TOLERANCE_SEC: f64 = 0.015;
/// Candidate voicings kept per chord group per zone before the Viterbi pass.
pub const MAX_ZONE_CANDIDATES: usize = 12;
/// Minimum `mean_fret` distance between two returned variants.
pub const MIN_VARIANT_MEAN_GAP: f32 = 2.0;

pub const MIN_STRINGS: usize = 1;
pub const MAX_STRINGS: usize = 12;
pub const MIN_STRING_MIDI: u8 = 21;
pub const MAX_STRING_MIDI: u8 = 108;
pub const MIN_MAX_FRET: u8 = 1;
pub const MAX_MAX_FRET: u8 = 36;
pub const MAX_INSTRUMENT_NAME_LEN: usize = 64;
pub const MAX_ENUMERATED_VOICINGS: usize = 2048;

pub const BUILTIN_GUITAR_6_ID: &str = "builtin:guitar-6";
pub const BUILTIN_GUITAR_7_ID: &str = "builtin:guitar-7";
pub const BUILTIN_GUITAR_8_ID: &str = "builtin:guitar-8";
pub const BUILTIN_BASS_4_ID: &str = "builtin:bass-4";
pub const BUILTIN_BASS_5_ID: &str = "builtin:bass-5";
pub const BUILTIN_UKULELE_4_ID: &str = "builtin:ukulele-4";
pub const BUILTIN_MANDOLIN_4_ID: &str = "builtin:mandolin-4";

/// Extensible fretted instrument description.
/// Strings are ordered top-to-bottom in tab display order (index 0 = top staff line).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstrumentProfile {
    pub name: String,
    /// Open-string MIDI notes, top-to-bottom.
    pub strings: Vec<u8>,
    /// Short display label per string, in the same order as `strings`.
    pub string_labels: Vec<String>,
    /// Highest playable fret inclusive.
    pub max_fret: u8,
}

impl InstrumentProfile {
    /// Traditional 6-string guitar in Standard E tuning, with 24 frets.
    pub fn guitar_6_standard() -> Self {
        Self {
            name: "Guitar (6-String Standard)".to_owned(),
            strings: vec![64, 59, 55, 50, 45, 40],
            string_labels: vec![
                "e".to_owned(),
                "B".to_owned(),
                "G".to_owned(),
                "D".to_owned(),
                "A".to_owned(),
                "E".to_owned(),
            ],
            max_fret: 24,
        }
    }

    pub fn guitar_7_standard() -> Self {
        Self {
            name: "Guitar (7-String Standard)".to_owned(),
            strings: vec![64, 59, 55, 50, 45, 40, 35],
            string_labels: ["e", "B", "G", "D", "A", "E", "B"]
                .iter()
                .map(|label| (*label).to_owned())
                .collect(),
            max_fret: 24,
        }
    }

    pub fn guitar_8_standard() -> Self {
        Self {
            name: "Guitar (8-String Standard)".to_owned(),
            strings: vec![64, 59, 55, 50, 45, 40, 35, 30],
            string_labels: ["e", "B", "G", "D", "A", "E", "B", "F#"]
                .iter()
                .map(|label| (*label).to_owned())
                .collect(),
            max_fret: 24,
        }
    }

    pub fn bass_4_standard() -> Self {
        Self {
            name: "Bass (4-String Standard)".to_owned(),
            strings: vec![43, 38, 33, 28],
            string_labels: ["G", "D", "A", "E"]
                .iter()
                .map(|label| (*label).to_owned())
                .collect(),
            max_fret: 24,
        }
    }

    pub fn bass_5_standard() -> Self {
        Self {
            name: "Bass (5-String Standard)".to_owned(),
            strings: vec![43, 38, 33, 28, 23],
            string_labels: ["G", "D", "A", "E", "B"]
                .iter()
                .map(|label| (*label).to_owned())
                .collect(),
            max_fret: 24,
        }
    }

    pub fn ukulele_4_standard() -> Self {
        Self {
            name: "Ukulele (4-String Standard)".to_owned(),
            strings: vec![69, 64, 60, 67],
            string_labels: ["A", "E", "C", "G"]
                .iter()
                .map(|label| (*label).to_owned())
                .collect(),
            max_fret: 18,
        }
    }

    pub fn mandolin_4_standard() -> Self {
        Self {
            name: "Mandolin (4-Course Standard)".to_owned(),
            strings: vec![76, 69, 62, 55],
            string_labels: ["E", "A", "D", "G"]
                .iter()
                .map(|label| (*label).to_owned())
                .collect(),
            max_fret: 20,
        }
    }

    pub fn default_string_label(midi: u8, style: crate::AccidentalStyle) -> String {
        if midi <= 127 {
            crate::midi_to_label(midi, style)
        } else {
            "?".to_owned()
        }
    }

    pub fn from_strings(name: String, strings: Vec<u8>, max_fret: u8) -> Self {
        let string_labels = strings
            .iter()
            .map(|&midi| Self::default_string_label(midi, crate::AccidentalStyle::Sharps))
            .collect();
        Self {
            name,
            strings,
            string_labels,
            max_fret,
        }
    }

    pub fn suggested_next_string_midi(strings: &[u8]) -> u8 {
        strings.last().map_or(40, |&last| {
            last.saturating_sub(5)
                .clamp(MIN_STRING_MIDI, MAX_STRING_MIDI)
        })
    }

    /// Inclusive `(min_midi, max_midi)` envelope, or `None` when `strings` is empty.
    ///
    /// This range is informational: gaps in custom tunings can still make an in-range pitch
    /// unplayable.
    pub fn playable_midi_range(&self) -> Option<(u8, u8)> {
        let min = *self.strings.iter().min()?;
        let max = self
            .strings
            .iter()
            .max()?
            .saturating_add(self.max_fret)
            .min(127);
        Some((min, max))
    }

    /// All `(string_idx, fret)` positions for `midi`, ascending by `string_idx`.
    pub fn positions_for_midi(&self, midi: u8) -> Vec<(usize, u8)> {
        self.strings
            .iter()
            .enumerate()
            .filter_map(|(idx, &open)| {
                if midi >= open {
                    let fret = midi - open;
                    if fret <= self.max_fret {
                        return Some((idx, fret));
                    }
                }
                None
            })
            .collect()
    }
}

/// One placed note on the tablature staff.
/// Live state is looked up by `event_id` because the arrangement is cached.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TabNote {
    pub event_id: u64,
    pub midi: u8,
    pub string_idx: usize,
    pub fret: u8,
    pub start_sec: f64,
}

/// One complete fingering variation across the fretboard.
#[derive(Debug, Clone, PartialEq)]
pub struct TabVariant {
    /// Placed notes, ordered by `(start_sec, string_idx, event_id)`.
    pub notes: Vec<TabNote>,
    /// Mean fret across placed notes, with open strings counted as `0`.
    pub mean_fret: f32,
    /// Median fret across placed notes.
    pub median_fret: f32,
}

/// Result of tab generation for a slice of `NoteEvent`s.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TabArrangement {
    /// Up to `MAX_TAB_VARIANTS` variants, ordered ascending by `mean_fret`.
    pub variants: Vec<TabVariant>,
    /// Number of finite-onset input notes that were not placed.
    pub omitted_count: usize,
}

/// Generate up to three fretboard-positioned variations for detected notes.
pub fn generate_tab_variants(
    events: &[crate::NoteEvent],
    profile: &InstrumentProfile,
) -> TabArrangement {
    solver::solve(events, profile)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guitar_6_standard_bounds() {
        let guitar = InstrumentProfile::guitar_6_standard();

        assert_eq!(guitar.strings.len(), 6);
        assert_eq!(guitar.strings, [64, 59, 55, 50, 45, 40]);
        assert_eq!(guitar.string_labels, ["e", "B", "G", "D", "A", "E"]);
        assert_eq!(guitar.max_fret, 24);
        assert_eq!(guitar.playable_midi_range(), Some((40, 88)));
    }

    #[test]
    fn positions_for_midi_all_strings() {
        let guitar = InstrumentProfile::guitar_6_standard();

        assert_eq!(
            guitar.positions_for_midi(64),
            vec![(0, 0), (1, 5), (2, 9), (3, 14), (4, 19), (5, 24)]
        );
        assert!(guitar.positions_for_midi(39).is_empty());
        assert!(guitar.positions_for_midi(89).is_empty());
    }

    #[test]
    fn all_builtin_profiles_match_standard_tunings() {
        let profiles = [
            (
                InstrumentProfile::guitar_6_standard(),
                vec![64, 59, 55, 50, 45, 40],
                vec!["e", "B", "G", "D", "A", "E"],
                24,
            ),
            (
                InstrumentProfile::guitar_7_standard(),
                vec![64, 59, 55, 50, 45, 40, 35],
                vec!["e", "B", "G", "D", "A", "E", "B"],
                24,
            ),
            (
                InstrumentProfile::guitar_8_standard(),
                vec![64, 59, 55, 50, 45, 40, 35, 30],
                vec!["e", "B", "G", "D", "A", "E", "B", "F#"],
                24,
            ),
            (
                InstrumentProfile::bass_4_standard(),
                vec![43, 38, 33, 28],
                vec!["G", "D", "A", "E"],
                24,
            ),
            (
                InstrumentProfile::bass_5_standard(),
                vec![43, 38, 33, 28, 23],
                vec!["G", "D", "A", "E", "B"],
                24,
            ),
            (
                InstrumentProfile::ukulele_4_standard(),
                vec![69, 64, 60, 67],
                vec!["A", "E", "C", "G"],
                18,
            ),
            (
                InstrumentProfile::mandolin_4_standard(),
                vec![76, 69, 62, 55],
                vec!["E", "A", "D", "G"],
                20,
            ),
        ];
        for (profile, strings, labels, max_fret) in profiles {
            assert_eq!(profile.strings, strings);
            assert_eq!(profile.string_labels, labels);
            assert_eq!(profile.max_fret, max_fret);
        }
    }

    #[test]
    fn custom_string_labels_and_suggestions() {
        let profile =
            InstrumentProfile::from_strings("Drop D".to_owned(), vec![64, 59, 55, 50, 45, 38], 24);
        assert_eq!(profile.string_labels, ["E4", "B3", "G3", "D3", "A2", "D2"]);
        assert_eq!(
            InstrumentProfile::default_string_label(30, crate::AccidentalStyle::Flats),
            "Gb1"
        );
        assert_eq!(
            InstrumentProfile::default_string_label(200, crate::AccidentalStyle::Sharps),
            "?"
        );
        assert_eq!(InstrumentProfile::suggested_next_string_midi(&[]), 40);
        assert_eq!(InstrumentProfile::suggested_next_string_midi(&[40]), 35);
        assert_eq!(InstrumentProfile::suggested_next_string_midi(&[21]), 21);
    }
}
