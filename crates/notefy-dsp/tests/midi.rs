//! SMF Format 0 export tests.

use notefy_dsp::midi::{events_to_midi_bytes, PPQN};
use notefy_dsp::NoteEvent;

fn note(midi: u8, start_sec: f64, end_sec: f64) -> NoteEvent {
    NoteEvent {
        id: 1,
        midi,
        start_sec,
        end_sec,
        avg_cents: 0.0,
        confidence: 0.8,
        is_active: false,
    }
}

/// Minimal SMF reader: validates the chunk layout, returns (tick, status, key) per channel message.
fn parse(bytes: &[u8]) -> (Vec<(u64, u8, u8)>, u32) {
    assert_eq!(&bytes[0..4], b"MThd", "missing MThd");
    assert_eq!(u32::from_be_bytes(bytes[4..8].try_into().unwrap()), 6);
    assert_eq!(
        u16::from_be_bytes(bytes[8..10].try_into().unwrap()),
        0,
        "format"
    );
    assert_eq!(
        u16::from_be_bytes(bytes[10..12].try_into().unwrap()),
        1,
        "ntrks"
    );
    assert_eq!(
        u16::from_be_bytes(bytes[12..14].try_into().unwrap()),
        PPQN,
        "division"
    );
    assert_eq!(&bytes[14..18], b"MTrk", "missing MTrk");
    let len = u32::from_be_bytes(bytes[18..22].try_into().unwrap()) as usize;
    assert_eq!(22 + len, bytes.len(), "MTrk length field mismatch");

    let body = &bytes[22..];
    let (mut i, mut tick, mut mpqn) = (0, 0u64, 0u32);
    let mut msgs = Vec::new();
    loop {
        let (delta, used) = read_vlq(&body[i..]);
        i += used;
        tick += delta as u64;
        let status = body[i];
        assert_eq!(status & 0x80, 0x80, "running status is not written");
        match status {
            0xFF if body[i + 1] == 0x51 => {
                assert_eq!(body[i + 2], 3);
                mpqn = u32::from_be_bytes([0, body[i + 3], body[i + 4], body[i + 5]]);
                i += 6;
            }
            0xFF if body[i + 1] == 0x2F => {
                assert_eq!(body[i + 2], 0);
                assert_eq!(i + 3, body.len(), "EndOfTrack must end the chunk");
                break;
            }
            _ => {
                msgs.push((tick, status, body[i + 1]));
                i += 3;
            }
        }
    }
    (msgs, mpqn)
}

fn read_vlq(bytes: &[u8]) -> (u32, usize) {
    let (mut value, mut i) = (0u32, 0);
    loop {
        let b = bytes[i];
        value = (value << 7) | u32::from(b & 0x7F);
        i += 1;
        if b & 0x80 == 0 {
            return (value, i);
        }
        assert!(i <= 4, "VLQ longer than 4 bytes");
    }
}

#[test]
fn empty_events_produces_valid_smf_format_0() {
    let bytes = events_to_midi_bytes(&[], 120.0);
    assert!(bytes.starts_with(b"MThd\x00\x00\x00\x06\x00\x00\x00\x01\x01\xe0"));
    let (msgs, mpqn) = parse(&bytes);
    assert!(msgs.is_empty());
    assert_eq!(mpqn, 500_000, "120 BPM = 500000 µs per quarter note");
}

#[test]
fn quarter_note_at_120_bpm_is_480_ticks() {
    let bytes = events_to_midi_bytes(&[note(60, 0.0, 0.5)], 120.0);
    let (msgs, _) = parse(&bytes);
    assert_eq!(msgs, vec![(0, 0x90, 60), (480, 0x80, 60)]);
}

#[test]
fn consecutive_notes_emit_note_off_before_note_on_on_same_tick() {
    let bytes = events_to_midi_bytes(&[note(60, 0.0, 0.5), note(62, 0.5, 1.0)], 120.0);
    let (msgs, _) = parse(&bytes);
    assert_eq!(
        msgs,
        vec![
            (0, 0x90, 60),
            (480, 0x80, 60),
            (480, 0x90, 62),
            (960, 0x80, 62),
        ]
    );
}

#[test]
fn simultaneous_chord_exports_all_three_pairs() {
    let bytes = events_to_midi_bytes(
        &[note(60, 0.0, 1.0), note(64, 0.0, 1.0), note(67, 0.0, 1.0)],
        120.0,
    );
    let (mut msgs, _) = parse(&bytes);
    msgs.sort_unstable(); // equal ticks have no guaranteed order
    assert_eq!(
        msgs,
        vec![
            (0, 0x90, 60),
            (0, 0x90, 64),
            (0, 0x90, 67),
            (960, 0x80, 60),
            (960, 0x80, 64),
            (960, 0x80, 67),
        ]
    );
}

#[test]
fn overlapping_same_pitch_notes_pair_cleanly() {
    let bytes = events_to_midi_bytes(&[note(60, 0.0, 1.0), note(60, 0.5, 1.5)], 120.0);
    let (msgs, _) = parse(&bytes);
    assert_eq!(msgs, vec![(0, 0x90, 60), (1440, 0x80, 60)]);
}

#[test]
fn non_finite_and_out_of_range_inputs_are_sanitized() {
    let bytes = events_to_midi_bytes(
        &[
            note(60, f64::NAN, 1.0),
            note(200, 3.0, 3.1),
            note(60, 0.0, -1.0),
            note(72, f64::INFINITY, 2.0),
        ],
        -10.0,
    );
    let (msgs, mpqn) = parse(&bytes);
    assert_eq!(mpqn, 3_000_000, "tempo clamps to 20 BPM");
    assert_eq!(msgs.len(), 4, "non-finite events are skipped");
    assert!(
        msgs.iter().all(|&(_, _, key)| key <= 127),
        "midi clamps to 127"
    );
    assert!(msgs.contains(&(480, 0x90, 127)), "midi 200 clamps to 127");
    assert_eq!(msgs[0], (0, 0x90, 60));
    assert_eq!(
        msgs[1],
        (1, 0x80, 60),
        "end_sec < start_sec still lasts a tick"
    );
}

#[test]
fn vlq_delta_boundaries_round_trip() {
    // 120 BPM, 480 PPQN => 960 ticks/s. Deltas: 0, 127, 0, 128, 16383, 16384.
    let ticks = |t: u64| t as f64 / 960.0;
    let bytes = events_to_midi_bytes(
        &[
            note(60, ticks(0), ticks(127)),
            note(62, ticks(127), ticks(255)),
            note(64, ticks(16_638), ticks(33_022)),
        ],
        120.0,
    );
    let (msgs, _) = parse(&bytes);
    assert_eq!(
        msgs,
        vec![
            (0, 0x90, 60),
            (127, 0x80, 60),
            (127, 0x90, 62),
            (255, 0x80, 62),
            (16_638, 0x90, 64),
            (33_022, 0x80, 64),
        ]
    );
}

#[test]
fn active_event_gets_a_quarter_second_length() {
    let mut ev = note(72, 1.0, 1.0);
    ev.is_active = true;
    let (msgs, _) = parse(&events_to_midi_bytes(&[ev], 120.0));
    assert_eq!(msgs, vec![(960, 0x90, 72), (1200, 0x80, 72)]);
}
