//! Integration tests for the multi-variant tab solver.

use std::time::Instant;

use notefy_dsp::tab::{generate_tab_variants, InstrumentProfile, TabArrangement};
use notefy_dsp::NoteEvent;

fn event(id: u64, midi: u8, start_sec: f64, confidence: f32) -> NoteEvent {
    NoteEvent {
        id,
        midi,
        start_sec,
        end_sec: start_sec,
        avg_cents: 0.0,
        confidence,
        is_active: false,
    }
}

fn active_event(id: u64, midi: u8, start_sec: f64, end_sec: f64, confidence: f32) -> NoteEvent {
    NoteEvent {
        id,
        midi,
        start_sec,
        end_sec,
        avg_cents: 0.0,
        confidence,
        is_active: true,
    }
}

fn all_notes(arrangement: &TabArrangement) -> impl Iterator<Item = &notefy_dsp::tab::TabNote> {
    arrangement.variants.iter().flat_map(|v| v.notes.iter())
}

fn assert_valid_placement(arrangement: &TabArrangement, profile: &InstrumentProfile) {
    for note in all_notes(arrangement) {
        assert!(
            note.string_idx < profile.strings.len(),
            "string {} out of {} strings",
            note.string_idx,
            profile.strings.len()
        );
        assert!(
            note.fret <= profile.max_fret,
            "fret {} above {}",
            note.fret,
            profile.max_fret
        );
        assert_eq!(
            profile.strings[note.string_idx] as u16 + note.fret as u16,
            note.midi as u16,
            "string/fret does not reproduce midi {}",
            note.midi
        );
        assert!(note.start_sec.is_finite());
    }
}

#[test]
fn empty_and_hostile_inputs_never_panic() {
    let profile = InstrumentProfile::guitar_6_standard();
    assert!(generate_tab_variants(&[], &profile).variants.is_empty());

    let hostile = vec![
        event(1, 64, f64::NAN, 1.0),
        event(2, 64, f64::INFINITY, 1.0),
        event(3, 64, f64::NEG_INFINITY, 1.0),
        NoteEvent {
            end_sec: -5.0,
            ..event(4, 60, 0.0, 1.0)
        },
        NoteEvent {
            end_sec: f64::NAN,
            ..event(5, 62, 0.0, 1.0)
        },
        event(6, 57, 0.0, f32::NAN),
    ];
    let arrangement = generate_tab_variants(&hostile, &profile);
    for note in all_notes(&arrangement) {
        assert!(note.start_sec.is_finite());
    }

    let out_of_range = vec![event(1, 21, 0.0, 1.0), event(2, 108, 0.0, 1.0)];
    let arrangement = generate_tab_variants(&out_of_range, &profile);
    assert!(arrangement.variants.is_empty());
    assert_eq!(arrangement.omitted_count, 2);

    let empty_profile = InstrumentProfile {
        name: "none".to_owned(),
        strings: Vec::new(),
        string_labels: Vec::new(),
        max_fret: 24,
    };
    assert!(generate_tab_variants(&hostile, &empty_profile)
        .variants
        .is_empty());
}

#[test]
fn empty_strings_profile_counts_all_finite_events_omitted() {
    let profile = InstrumentProfile {
        name: "none".to_owned(),
        strings: Vec::new(),
        string_labels: Vec::new(),
        max_fret: 24,
    };
    let events = vec![
        event(1, 60, 0.0, 1.0),
        event(2, 64, 0.5, 1.0),
        event(3, 67, 1.0, 1.0),
        event(4, 72, f64::NAN, 1.0),
    ];
    let arrangement = generate_tab_variants(&events, &profile);
    assert!(arrangement.variants.is_empty());
    assert_eq!(arrangement.omitted_count, 3);
}

#[test]
fn out_of_range_and_gapped_tuning_notes_omitted_and_counted() {
    let profile = InstrumentProfile::guitar_6_standard();
    let events = vec![
        event(1, 36, 0.0, 1.0),
        event(2, 64, 0.0, 1.0),
        event(3, 90, 0.0, 1.0),
    ];
    let arrangement = generate_tab_variants(&events, &profile);
    assert_eq!(arrangement.omitted_count, 2);
    assert!(!arrangement.variants.is_empty());
    for note in all_notes(&arrangement) {
        assert_eq!(note.midi, 64);
    }

    let gapped = InstrumentProfile {
        name: "Gapped".to_owned(),
        strings: vec![60, 40],
        string_labels: vec!["a".to_owned(), "b".to_owned()],
        max_fret: 5,
    };
    assert_eq!(gapped.playable_midi_range(), Some((40, 65)));
    let arrangement = generate_tab_variants(&[event(1, 55, 0.0, 1.0)], &gapped);
    assert!(arrangement.variants.is_empty());
    assert_eq!(arrangement.omitted_count, 1);
}

#[test]
fn every_placed_note_matches_open_plus_fret() {
    let profile = InstrumentProfile::guitar_6_standard();
    let events: Vec<NoteEvent> = [40u8, 45, 50, 55, 59, 64, 71, 88, 60, 62]
        .iter()
        .enumerate()
        .map(|(i, &midi)| event(i as u64 + 1, midi, i as f64 * 0.4, 0.8))
        .collect();
    let arrangement = generate_tab_variants(&events, &profile);
    assert!(!arrangement.variants.is_empty());
    assert_eq!(arrangement.omitted_count, 0);
    assert_valid_placement(&arrangement, &profile);
}

#[test]
fn simultaneous_chord_uses_distinct_strings() {
    let profile = InstrumentProfile::guitar_6_standard();
    let events: Vec<NoteEvent> = [48u8, 52, 55, 60, 64]
        .iter()
        .enumerate()
        .map(|(i, &midi)| event(i as u64 + 1, midi, 1.0, 0.9))
        .collect();
    let arrangement = generate_tab_variants(&events, &profile);
    assert!(!arrangement.variants.is_empty());
    for variant in &arrangement.variants {
        assert_eq!(variant.notes.len(), 5);
        let mut strings: Vec<usize> = variant.notes.iter().map(|n| n.string_idx).collect();
        strings.sort_unstable();
        strings.dedup();
        assert_eq!(strings.len(), 5, "chord strings must be distinct");
    }
}

#[test]
fn more_than_six_simultaneous_notes_truncates_and_counts_omitted() {
    let profile = InstrumentProfile::guitar_6_standard();
    let events: Vec<NoteEvent> = [40u8, 45, 50, 55, 59, 64, 67, 72]
        .iter()
        .enumerate()
        .map(|(i, &midi)| event(i as u64 + 1, midi, 0.5, 0.9))
        .collect();
    let arrangement = generate_tab_variants(&events, &profile);
    assert!(!arrangement.variants.is_empty());
    assert!(arrangement.omitted_count >= 2);
    for variant in &arrangement.variants {
        assert!(variant.notes.len() <= 6);
        let mut strings: Vec<usize> = variant.notes.iter().map(|n| n.string_idx).collect();
        strings.sort_unstable();
        strings.dedup();
        assert_eq!(strings.len(), variant.notes.len());
    }
}

#[test]
fn same_string_conflict_omits_lower_confidence_note() {
    let profile = InstrumentProfile::guitar_6_standard();
    let events = vec![event(1, 40, 0.0, 0.9), event(2, 41, 0.0, 0.5)];
    let arrangement = generate_tab_variants(&events, &profile);
    assert_eq!(arrangement.omitted_count, 1);
    assert!(!arrangement.variants.is_empty());
    for variant in &arrangement.variants {
        assert!(variant.notes.iter().all(|n| n.midi != 41));
        let kept = variant
            .notes
            .iter()
            .find(|n| n.midi == 40)
            .expect("midi 40 must be placed");
        assert_eq!((kept.string_idx, kept.fret), (5, 0));
    }
}

#[test]
fn pentatonic_run_clusters_within_five_frets() {
    let profile = InstrumentProfile::guitar_6_standard();
    let events: Vec<NoteEvent> = [57u8, 60, 62, 64, 67, 69]
        .iter()
        .enumerate()
        .map(|(i, &midi)| event(i as u64 + 1, midi, i as f64 * 0.15, 0.9))
        .collect();
    let arrangement = generate_tab_variants(&events, &profile);
    assert!(!arrangement.variants.is_empty());
    let variant = &arrangement.variants[0];
    let fretted: Vec<u8> = variant
        .notes
        .iter()
        .map(|n| n.fret)
        .filter(|&f| f > 0)
        .collect();
    assert!(fretted.len() >= 2);
    let span = fretted.iter().max().unwrap() - fretted.iter().min().unwrap();
    assert!(span <= 5, "fretted span {span} exceeds 5");
}

#[test]
fn wide_range_jump_e2_to_e6_places_both_notes() {
    let profile = InstrumentProfile::guitar_6_standard();
    let events = vec![event(1, 40, 0.0, 1.0), event(2, 88, 0.5, 1.0)];
    let arrangement = generate_tab_variants(&events, &profile);
    assert_eq!(arrangement.omitted_count, 0);
    assert!(!arrangement.variants.is_empty());
    for variant in &arrangement.variants {
        assert_eq!(variant.notes.len(), 2);
        let low = variant.notes.iter().find(|n| n.midi == 40).unwrap();
        let high = variant.notes.iter().find(|n| n.midi == 88).unwrap();
        assert_eq!((low.string_idx, low.fret), (5, 0));
        assert_eq!((high.string_idx, high.fret), (0, 24));
    }
}

#[test]
fn sustaining_live_note_produces_invariant_output() {
    let profile = InstrumentProfile::guitar_6_standard();
    let first = vec![event(1, 57, 0.0, 0.8), active_event(2, 64, 0.2, 0.3, 0.4)];
    let second = vec![event(1, 57, 0.0, 0.8), active_event(2, 64, 0.2, 1.7, 0.05)];
    let a = generate_tab_variants(&first, &profile);
    let b = generate_tab_variants(&second, &profile);
    assert_eq!(a, b);
}

#[test]
fn mid_register_melody_produces_ordered_deduped_distinct_variants_head_to_body() {
    let profile = InstrumentProfile::guitar_6_standard();
    let events: Vec<NoteEvent> = [64u8, 67, 69, 71, 72]
        .iter()
        .enumerate()
        .map(|(i, &midi)| event(i as u64 + 1, midi, i as f64 * 0.25, 0.9))
        .collect();
    let arrangement = generate_tab_variants(&events, &profile);
    assert!(
        (2..=3).contains(&arrangement.variants.len()),
        "expected 2..=3 variants, got {}",
        arrangement.variants.len()
    );
    for pair in arrangement.variants.windows(2) {
        assert!(
            pair[1].mean_fret - pair[0].mean_fret >= 2.0,
            "variants are not at least 2 frets apart"
        );
        assert_ne!(
            pair[0]
                .notes
                .iter()
                .map(|n| (n.event_id, n.string_idx, n.fret))
                .collect::<Vec<_>>(),
            pair[1]
                .notes
                .iter()
                .map(|n| (n.event_id, n.string_idx, n.fret))
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn single_position_low_e2_deduplicates_to_one_variant() {
    let profile = InstrumentProfile::guitar_6_standard();
    let arrangement = generate_tab_variants(&[event(1, 40, 0.0, 1.0)], &profile);
    assert_eq!(arrangement.variants.len(), 1);
    assert_eq!(arrangement.omitted_count, 0);
    assert_eq!(arrangement.variants[0].notes.len(), 1);
    assert_eq!(arrangement.variants[0].notes[0].string_idx, 5);
    assert_eq!(arrangement.variants[0].notes[0].fret, 0);
}

#[test]
fn deterministic_output_across_calls() {
    let profile = InstrumentProfile::guitar_6_standard();
    let events: Vec<NoteEvent> = [40u8, 48, 52, 55, 60, 64, 67, 72, 76, 88]
        .iter()
        .enumerate()
        .map(|(i, &midi)| event(i as u64 + 1, midi, i as f64 * 0.2, 0.85))
        .collect();
    let a = generate_tab_variants(&events, &profile);
    let b = generate_tab_variants(&events, &profile);
    assert_eq!(a, b);
}

#[test]
fn custom_four_string_bass_and_seven_string_guitar_profiles() {
    let bass = InstrumentProfile {
        name: "Bass".to_owned(),
        strings: vec![43, 38, 33, 28],
        string_labels: vec![
            "G".to_owned(),
            "D".to_owned(),
            "A".to_owned(),
            "E".to_owned(),
        ],
        max_fret: 20,
    };
    let bass_events: Vec<NoteEvent> = [28u8, 33, 40, 43, 45]
        .iter()
        .enumerate()
        .map(|(i, &midi)| event(i as u64 + 1, midi, i as f64 * 0.3, 0.9))
        .collect();
    let bass_tab = generate_tab_variants(&bass_events, &bass);
    assert!(!bass_tab.variants.is_empty());
    assert_valid_placement(&bass_tab, &bass);

    let seven = InstrumentProfile {
        name: "7-string".to_owned(),
        strings: vec![64, 59, 55, 50, 45, 40, 35],
        string_labels: (0..7).map(|i| i.to_string()).collect(),
        max_fret: 24,
    };
    let seven_events: Vec<NoteEvent> = [35u8, 40, 59, 64, 71, 83]
        .iter()
        .enumerate()
        .map(|(i, &midi)| event(i as u64 + 1, midi, i as f64 * 0.3, 0.9))
        .collect();
    let seven_tab = generate_tab_variants(&seven_events, &seven);
    assert!(!seven_tab.variants.is_empty());
    assert_valid_placement(&seven_tab, &seven);
}

#[test]
fn golden_open_c_g_riff_matches_expected_frets() {
    let profile = InstrumentProfile::guitar_6_standard();
    let mut events = Vec::new();
    let mut id = 1u64;
    for &midi in &[48u8, 52, 55, 60, 64] {
        events.push(event(id, midi, 0.0, 0.9));
        id += 1;
    }
    for &midi in &[43u8, 47, 50, 55, 59, 67] {
        events.push(event(id, midi, 1.0, 0.9));
        id += 1;
    }

    let arrangement = generate_tab_variants(&events, &profile);
    assert!(!arrangement.variants.is_empty());
    let variant = &arrangement.variants[0];

    let expected = [
        (1u64, 4usize, 3u8), // C3 on the A string
        (2, 3, 2),           // E3 on the D string
        (3, 2, 0),           // G3 open
        (4, 1, 1),           // C4 on the B string
        (5, 0, 0),           // E4 open
        (6, 5, 3),           // G2 on the low E string
        (7, 4, 2),           // B2 on the A string
        (8, 3, 0),           // D3 open
        (9, 2, 0),           // G3 open
        (10, 1, 0),          // B3 open
        (11, 0, 3),          // G4 on the high e string
    ];
    for (event_id, string_idx, fret) in expected {
        let note = variant
            .notes
            .iter()
            .find(|n| n.event_id == event_id)
            .unwrap_or_else(|| panic!("event {event_id} not placed"));
        assert_eq!(
            (note.string_idx, note.fret),
            (string_idx, fret),
            "event {event_id} (midi {})",
            note.midi
        );
    }
}

#[test]
fn ten_thousand_poly_events_solve_under_budget() {
    let profile = InstrumentProfile::guitar_6_standard();
    let mut events = Vec::with_capacity(10_000);
    let mut id = 1u64;
    let mut state = 0x1234_5678u32;
    for onset in 0..2500 {
        let start = onset as f64 * 0.05;
        for voice in 0..4u8 {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let base = 40 + (state % 40) as u8;
            let midi = (base + voice * 4).min(88);
            events.push(event(id, midi, start, 0.9));
            id += 1;
        }
    }
    assert_eq!(events.len(), 10_000);

    let started = Instant::now();
    let arrangement = generate_tab_variants(&events, &profile);
    let elapsed = started.elapsed();

    assert!(arrangement.variants.len() <= 3);
    let budget_ms = if cfg!(debug_assertions) { 5_000 } else { 50 };
    println!("10k poly solve: {:?}", elapsed);
    assert!(
        elapsed.as_millis() < budget_ms,
        "10k poly solve took {elapsed:?}, budget {budget_ms} ms"
    );
}

#[test]
fn ukulele_reentrant_tuning_places_open_g4_and_omits_bass() {
    let profile = InstrumentProfile::ukulele_4_standard();
    let events: Vec<NoteEvent> = [60u8, 64, 67, 69, 40]
        .iter()
        .enumerate()
        .map(|(i, &midi)| event(i as u64 + 1, midi, 0.0, 0.9))
        .collect();
    let arrangement = generate_tab_variants(&events, &profile);
    assert_eq!(arrangement.omitted_count, 1);
    assert_valid_placement(&arrangement, &profile);
    let variant = arrangement
        .variants
        .first()
        .expect("ukulele notes should place");
    assert_eq!(variant.notes.len(), 4);
    let g4 = variant.notes.iter().find(|note| note.midi == 67).unwrap();
    assert_eq!((g4.string_idx, g4.fret), (3, 0));
    assert!(variant.mean_fret <= 3.0);
}

#[test]
fn bass_4_string_caps_chord_and_places_low_e1() {
    let profile = InstrumentProfile::bass_4_standard();
    let events: Vec<NoteEvent> = [28u8, 33, 38, 43, 47]
        .iter()
        .enumerate()
        .map(|(i, &midi)| event(i as u64 + 1, midi, 0.0, 0.9))
        .collect();
    let arrangement = generate_tab_variants(&events, &profile);
    assert!(arrangement.omitted_count >= 1);
    assert_valid_placement(&arrangement, &profile);
    for variant in &arrangement.variants {
        assert!(variant.notes.len() <= 4);
        let low_e = variant
            .notes
            .iter()
            .find(|note| note.midi == 28)
            .expect("low E1 should be retained");
        assert_eq!((low_e.string_idx, low_e.fret), (3, 0));
    }
}

#[test]
fn guitar_8_string_dense_chord_places_low_fsharp1_within_cap() {
    let profile = InstrumentProfile::from_strings(
        "8-String Custom".to_owned(),
        vec![64, 59, 55, 50, 45, 40, 35, 30],
        24,
    );
    let events: Vec<NoteEvent> = [30u8, 35, 40, 45, 50, 55, 59, 64]
        .iter()
        .enumerate()
        .map(|(i, &midi)| event(i as u64 + 1, midi, 0.0, 0.9))
        .collect();
    let started = Instant::now();
    let arrangement = generate_tab_variants(&events, &profile);
    assert!(
        started.elapsed().as_millis() < 50,
        "dense 8-string chord exceeded 50 ms"
    );
    assert_eq!(arrangement.omitted_count, 0);
    assert_valid_placement(&arrangement, &profile);
    for variant in &arrangement.variants {
        assert_eq!(variant.notes.len(), 8);
        let mut string_indices: Vec<_> = variant.notes.iter().map(|note| note.string_idx).collect();
        string_indices.sort_unstable();
        string_indices.dedup();
        assert_eq!(string_indices.len(), 8);
        let low_f_sharp = variant
            .notes
            .iter()
            .find(|note| note.midi == 30)
            .expect("low F#1 should be retained");
        assert_eq!((low_f_sharp.string_idx, low_f_sharp.fret), (7, 0));
    }
    assert_eq!(
        generate_tab_variants(&events, &profile),
        arrangement,
        "bounded enumeration must remain deterministic"
    );
}
