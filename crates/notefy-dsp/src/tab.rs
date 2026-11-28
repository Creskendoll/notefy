//! Guitar tablature data types and generation entry point.

mod solver;

pub const MAX_TAB_VARIANTS: usize = 3;
pub const MAX_CLUSTER_FRETS: u8 = 5;
pub const CHORD_WINDOW_SEC: f64 = 0.030;
pub const OVERLAP_TOLERANCE_SEC: f64 = 0.015;
/// Candidate voicings kept per chord group per zone before the Viterbi pass.
pub const MAX_ZONE_CANDIDATES: usize = 12;
/// Minimum `mean_fret` distance between two returned variants.
pub const MIN_VARIANT_MEAN_GAP: f32 = 2.0;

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
}
