//! SMF Format 0 export tests and Format 0/1 import tests.

use notefy_dsp::midi::{events_to_midi_bytes, midi_bytes_to_events, PPQN};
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

/// Wrap raw track bodies in an SMF header, the way a sequencer writes them.
fn smf(format: u16, division: u16, tracks: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"MThd");
    out.extend_from_slice(&6u32.to_be_bytes());
    out.extend_from_slice(&format.to_be_bytes());
    out.extend_from_slice(&(tracks.len() as u16).to_be_bytes());
    out.extend_from_slice(&division.to_be_bytes());
    for track in tracks {
        out.extend_from_slice(b"MTrk");
        out.extend_from_slice(&(track.len() as u32).to_be_bytes());
        out.extend_from_slice(track);
    }
    out
}

#[test]
fn format0_export_round_trips_through_import() {
    let wanted = [note(60, 0.0, 0.5), note(64, 0.25, 0.75), note(67, 1.0, 1.5)];
    let parsed = midi_bytes_to_events(&events_to_midi_bytes(&wanted, 120.0)).unwrap();
    assert_eq!(parsed.len(), wanted.len());
    for (want, got) in wanted.iter().zip(&parsed) {
        assert_eq!(got.midi, want.midi);
        assert!(
            (got.start_sec - want.start_sec).abs() <= 0.002,
            "start {} vs {}",
            got.start_sec,
            want.start_sec
        );
        assert!(
            (got.end_sec - want.end_sec).abs() <= 0.002,
            "end {} vs {}",
            got.end_sec,
            want.end_sec
        );
        assert_eq!(got.avg_cents, 0.0);
        assert_eq!(got.confidence, 1.0);
        assert!(!got.is_active);
    }
    assert_eq!(parsed.iter().map(|e| e.id).collect::<Vec<_>>(), [1, 2, 3]);
}

#[test]
fn format1_multi_track_honours_mid_song_tempo_change() {
    // Track 0 (conductor): 120 BPM at tick 0, 240 BPM at tick 480.
    let conductor = [
        0x00, 0xFF, 0x51, 0x03, 0x07, 0xA1, 0x20, // 500_000 µs
        0x83, 0x60, 0xFF, 0x51, 0x03, 0x03, 0xD0, 0x90, // 250_000 µs
        0x00, 0xFF, 0x2F, 0x00,
    ];
    // Track 1: note 60 covers ticks 0-480 (0.5 s), note 62 covers 480-960 (0.25 s).
    let notes = [
        0x00, 0x90, 60, 100, // tick 0: on
        0x83, 0x60, 0x80, 60, 0, // tick 480: off
        0x00, 0x90, 62, 100, // tick 480: on
        0x83, 0x60, 0x80, 62, 0, // tick 960: off
        0x00, 0xFF, 0x2F, 0x00,
    ];
    let parsed = midi_bytes_to_events(&smf(1, 480, &[&conductor, &notes])).unwrap();
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].midi, 60);
    assert!((parsed[0].start_sec - 0.0).abs() < 1e-9);
    assert!((parsed[0].end_sec - 0.5).abs() < 1e-9);
    assert_eq!(parsed[1].midi, 62);
    assert!((parsed[1].start_sec - 0.5).abs() < 1e-9);
    assert!(
        (parsed[1].end_sec - 0.75).abs() < 1e-9,
        "240 BPM halves the second quarter note, got {}",
        parsed[1].end_sec
    );
}

#[test]
fn running_status_and_velocity_zero_closes_notes() {
    // NoteOff is encoded as running-status NoteOn with velocity 0.
    let track = [
        0x00, 0x90, 60, 100, // tick 0: on, then running status
        0x83, 0x60, 60, 0, // tick 480: note off
        0x00, 62, 100, // tick 480: on
        0x83, 0x60, 62, 0, // tick 960: note off
        0x00, 0xFF, 0x2F, 0x00,
    ];
    let parsed = midi_bytes_to_events(&smf(0, 480, &[&track])).unwrap();
    let got: Vec<(u8, f64, f64)> = parsed
        .iter()
        .map(|e| (e.midi, e.start_sec, e.end_sec))
        .collect();
    assert_eq!(got.len(), 2);
    for (got, (midi, start, end)) in got.iter().zip([(60, 0.0, 0.5), (62, 0.5, 1.0)]) {
        assert_eq!(got.0, midi);
        assert!((got.1 - start).abs() < 1e-9, "start {} vs {start}", got.1);
        assert!((got.2 - end).abs() < 1e-9, "end {} vs {end}", got.2);
    }
}

#[test]
fn unclosed_note_ends_at_its_own_track_end() {
    // Conductor runs to tick 960; the open note's track ends at tick 100.
    let conductor = [
        0x00, 0xFF, 0x51, 0x03, 0x07, 0xA1, 0x20, // 120 BPM
        0x87, 0x40, 0xFF, 0x2F, 0x00, // EndOfTrack @ 960
    ];
    let open = [0x00, 0x90, 60, 100, 0x64, 0xFF, 0x2F, 0x00]; // EndOfTrack @ 100
    let parsed = midi_bytes_to_events(&smf(1, 480, &[&conductor, &open])).unwrap();
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].midi, 60);
    assert_eq!(parsed[0].start_sec, 0.0);
    assert!(
        (parsed[0].end_sec * 960.0 - 100.0).abs() < 1e-6,
        "unclosed note should end at track tick 100, got {}",
        parsed[0].end_sec
    );
}

#[test]
fn rejects_corrupt_smpte_and_format2_files() {
    assert!(midi_bytes_to_events(&[]).is_err(), "empty input");
    assert!(
        midi_bytes_to_events(b"not a midi file").is_err(),
        "bad header"
    );

    let smpte = smf(0, 0xE250, &[]); // high bit set = SMPTE
    let err = midi_bytes_to_events(&smpte).unwrap_err();
    assert!(err.contains("SMPTE"), "unexpected error: {err}");

    assert!(midi_bytes_to_events(&smf(2, 480, &[])).is_err(), "format 2");
    assert!(midi_bytes_to_events(&smf(0, 0, &[])).is_err(), "zero PPQN");

    let mut truncated = smf(0, 480, &[&[0x00, 0x90, 60, 100]]);
    truncated.truncate(truncated.len() - 2);
    assert!(
        midi_bytes_to_events(&truncated).is_err(),
        "short track data"
    );
}

#[test]
fn tick_zero_tempo_override_survives_32_changes() {
    // Track 0 puts 250_000 µs (240 BPM) at tick 0, then 32 changes from tick 480 on.
    let mut conductor = vec![0x00, 0xFF, 0x51, 0x03, 0x03, 0xD0, 0x90];
    for i in 0..32u32 {
        let mpqn = 250_000 + i * 1_000;
        let b = mpqn.to_be_bytes();
        conductor.extend_from_slice(&[0x83, 0x60, 0xFF, 0x51, 0x03, b[1], b[2], b[3]]);
    }
    conductor.extend_from_slice(&[0x00, 0xFF, 0x2F, 0x00]);

    let notes = [
        0x00, 0x90, 60, 100, // on @ tick 0
        0x83, 0x60, 0x80, 60, 0, // off @ tick 480
        0x00, 0xFF, 0x2F, 0x00,
    ];
    let parsed = midi_bytes_to_events(&smf(1, 480, &[&conductor, &notes])).unwrap();
    assert_eq!(parsed.len(), 1);
    let duration = parsed[0].end_sec - parsed[0].start_sec;
    assert!(
        (duration - 0.25).abs() < 1e-6,
        "tick-0 tempo must override the default, got {duration}"
    );
}

#[test]
fn zero_mpqn_tempo_is_ignored() {
    let track = [
        0x00, 0xFF, 0x51, 0x03, 0x00, 0x00, 0x00, // zero tempo: ignored
        0x00, 0x90, 60, 100, // on @ tick 0
        0x83, 0x60, 0x80, 60, 0, // off @ tick 480
        0x00, 0xFF, 0x2F, 0x00,
    ];
    let parsed = midi_bytes_to_events(&smf(0, 480, &[&track])).unwrap();
    assert_eq!(parsed.len(), 1);
    assert!(parsed[0].end_sec > parsed[0].start_sec);
    assert!(
        (parsed[0].end_sec - 0.5).abs() < 1e-9,
        "default 120 BPM must apply, got {}",
        parsed[0].end_sec
    );
}

#[test]
fn rejects_system_realtime_0xf8_and_truncated_sysex() {
    let realtime = [
        0x00, 0x90, 60, 100, // on
        0x00, 0xF8, // Timing Clock between note events
        0x00, 0x80, 60, 0, // off
        0x00, 0xFF, 0x2F, 0x00,
    ];
    let err = midi_bytes_to_events(&smf(0, 480, &[&realtime])).unwrap_err();
    assert!(
        err.contains("unsupported MIDI status byte"),
        "unexpected error: {err}"
    );

    // Sysex declares 16 payload bytes but the track chunk ends first.
    let truncated = [0x00, 0xF0, 0x10];
    assert!(midi_bytes_to_events(&smf(0, 480, &[&truncated])).is_err());
}

#[test]
fn extreme_timestamps_and_max_ticks_do_not_panic() {
    // Export clamps start_tick so NoteOn stays strictly before its NoteOff.
    let bytes = events_to_midi_bytes(&[note(60, 1e18, 1e18 + 1.0)], 120.0);
    let (msgs, _) = parse(&bytes);
    assert_eq!(msgs.len(), 2);
    assert_eq!(msgs[0].1, 0x90);
    assert_eq!(msgs[1].1, 0x80);
    assert!(msgs[0].0 < msgs[1].0, "NoteOn must precede NoteOff");

    // Maximal 28-bit delta ticks accumulate without overflow panic.
    let track = [
        0xFF, 0xFF, 0xFF, 0x7F, 0x90, 60, 100, // on @ max delta
        0xFF, 0xFF, 0xFF, 0x7F, 0x80, 60, 0, // off @ another max delta
        0x00, 0xFF, 0x2F, 0x00,
    ];
    let parsed = midi_bytes_to_events(&smf(0, 480, &[&track])).unwrap();
    assert_eq!(parsed.len(), 1);
    assert!(parsed[0].start_sec.is_finite());
    assert!(parsed[0].end_sec.is_finite());
}

#[test]
fn large_midi_10k_notes_5k_tempos_parses_fast() {
    let mut track = Vec::new();
    for i in 0..5_000u32 {
        let mpqn = 250_000 + (i % 500) * 1_000;
        let b = mpqn.to_be_bytes();
        track.extend_from_slice(&[0x00, 0xFF, 0x51, 0x03, b[1], b[2], b[3]]);
        let key = (i % 128) as u8;
        track.extend_from_slice(&[0x00, 0x90, key, 100]);
        track.extend_from_slice(&[0x01, 0x80, key, 0]);
        let key = ((i + 64) % 128) as u8;
        track.extend_from_slice(&[0x00, 0x90, key, 100]);
        track.extend_from_slice(&[0x01, 0x80, key, 0]);
    }
    track.extend_from_slice(&[0x00, 0xFF, 0x2F, 0x00]);
    let bytes = smf(0, 480, &[&track]);

    let started = std::time::Instant::now();
    let parsed = midi_bytes_to_events(&bytes).unwrap();
    let elapsed = started.elapsed();

    assert_eq!(parsed.len(), 10_000);
    assert!(parsed
        .iter()
        .all(|e| e.start_sec.is_finite() && e.end_sec > e.start_sec));
    assert!(elapsed.as_millis() < 250, "took {elapsed:?}");
}
