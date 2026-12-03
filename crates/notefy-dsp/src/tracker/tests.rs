use super::*;
use crate::note::midi_to_hz;

const SR: f32 = 48_000.0;
const HOP: u64 = 256;

fn frame_count(ms: f64, sr: f32, hop: u64) -> usize {
    ((ms / 1000.0) * sr as f64 / hop as f64).round().max(1.0) as usize
}

/// Generate synthetic `PitchEstimate` frames at 256 samples / 48 kHz.
fn frames(ms: f64, hz: f32, confidence: f32, start_ts: u64) -> Vec<PitchEstimate> {
    frames_at(ms, hz, confidence, start_ts, SR, HOP)
}

fn frames_at(
    ms: f64,
    hz: f32,
    confidence: f32,
    start_ts: u64,
    sr: f32,
    hop: u64,
) -> Vec<PitchEstimate> {
    let n = frame_count(ms, sr, hop);
    let is_voiced = hz > 0.0 && confidence > 0.0;
    (0..n)
        .map(|i| PitchEstimate {
            frequency_hz: if is_voiced { hz } else { 0.0 },
            confidence: if is_voiced { confidence } else { 0.0 },
            rms_db: if is_voiced { -20.0 } else { -120.0 },
            is_voiced,
            timestamp_samples: start_ts + (i as u64) * hop,
        })
        .collect()
}

/// Generate frames with ±25 cent 5.5 Hz vibrato around `hz` at 256 samples / 48 kHz.
fn vibrato(ms: f64, hz: f32, confidence: f32, start_ts: u64) -> Vec<PitchEstimate> {
    let n = frame_count(ms, SR, HOP);
    (0..n)
        .map(|i| {
            let ts = start_ts + (i as u64) * HOP;
            let t = ts as f64 / SR as f64;
            let cents = 25.0 * (2.0 * std::f64::consts::PI * 5.5 * t).sin();
            let f = (hz as f64 * 2.0_f64.powf(cents / 1200.0)) as f32;
            PitchEstimate {
                frequency_hz: f,
                confidence,
                rms_db: -20.0,
                is_voiced: true,
                timestamp_samples: ts,
            }
        })
        .collect()
}

fn next_ts(seq: &[PitchEstimate]) -> u64 {
    seq.last().map_or(0, |e| e.timestamp_samples + HOP)
}

fn feed(tracker: &mut NoteTracker, history: &mut NoteHistory, seq: &[PitchEstimate]) {
    for est in seq {
        tracker.process(est, history);
    }
}

#[test]
fn pluck_vibrato_legato_release() {
    let mut tracker = NoteTracker::new(SR, TrackerConfig::default());
    let mut history = NoteHistory::new(512, 60.0);

    let transient = frames(15.0, 311.0, 0.4, 0);
    let g3 = vibrato(300.0, 196.0, 0.9, next_ts(&transient));
    let a3 = frames(300.0, 220.0, 0.9, next_ts(&g3));
    let tail = frames(200.0, 0.0, 0.0, next_ts(&a3));

    feed(&mut tracker, &mut history, &transient);
    feed(&mut tracker, &mut history, &g3);
    feed(&mut tracker, &mut history, &a3);
    feed(&mut tracker, &mut history, &tail);

    let evs = history.events();
    assert_eq!(evs.len(), 2, "expected G3 and A3, got {evs:?}");
    assert_eq!(evs[0].midi, 55); // G3
    assert_eq!(evs[1].midi, 57); // A3

    let frame_sec = HOP as f64 / SR as f64;
    assert!(
        (evs[0].start_sec - 0.015).abs() <= frame_sec,
        "G3 start_sec {} not within 1 frame of 0.015",
        evs[0].start_sec
    );
    assert!(
        (evs[1].start_sec - evs[0].end_sec).abs() <= frame_sec + 1e-9,
        "G3 end {} and A3 start {} differ by more than 1 frame",
        evs[0].end_sec,
        evs[1].start_sec
    );
    assert!(evs[0].end_sec <= evs[1].start_sec);
    assert!(!evs[0].is_active);
    assert!(!evs[1].is_active);
    assert!(
        evs[0].avg_cents.abs() <= 3.0,
        "G3 avg_cents {} exceeded ±3c",
        evs[0].avg_cents
    );
}

#[test]
fn short_blip_rejected() {
    let mut tracker = NoteTracker::new(SR, TrackerConfig::default());
    let mut history = NoteHistory::new(512, 60.0);

    let c4_hz = midi_to_hz(60.0, 440.0);
    let blip = frames(25.0, c4_hz, 0.95, 0);
    let silence = frames(150.0, 0.0, 0.0, next_ts(&blip));

    feed(&mut tracker, &mut history, &blip);
    feed(&mut tracker, &mut history, &silence);

    assert!(history.is_empty());
    assert!(tracker.active_note().is_none());
}

#[test]
fn short_gap_bridged() {
    let mut tracker = NoteTracker::new(SR, TrackerConfig::default());
    let mut history = NoteHistory::new(512, 60.0);

    let c4_hz = midi_to_hz(60.0, 440.0);
    let part1 = frames(130.0, c4_hz, 0.9, 0);
    let gap = frames(40.0, 0.0, 0.0, next_ts(&part1));
    let part2 = frames(130.0, c4_hz, 0.9, next_ts(&gap));
    let tail = frames(150.0, 0.0, 0.0, next_ts(&part2));

    feed(&mut tracker, &mut history, &part1);
    feed(&mut tracker, &mut history, &gap);
    feed(&mut tracker, &mut history, &part2);
    feed(&mut tracker, &mut history, &tail);

    let evs = history.events();
    assert_eq!(evs.len(), 1);
    assert_eq!(evs[0].midi, 60);
    assert!(!evs[0].is_active);
    assert!(evs[0].end_sec - evs[0].start_sec > 0.25);
}

#[test]
fn boundary_hysteresis_no_flicker() {
    let mut tracker = NoteTracker::new(SR, TrackerConfig::default());
    let mut history = NoteHistory::new(512, 60.0);

    // Establish held A4 sitting at +48 cents, then wobble between +40 and +60 cents for 500 ms.
    let hold_hz = (440.0_f64 * 2.0_f64.powf(48.0 / 1200.0)) as f32;
    let hold = frames(60.0, hold_hz, 0.95, 0);
    let wobble_start = next_ts(&hold);
    let n = frame_count(500.0, SR, HOP);
    let wobble: Vec<PitchEstimate> = (0..n)
        .map(|i| {
            let ts = wobble_start + (i as u64) * HOP;
            let t = ts as f64 / SR as f64;
            let cents = 50.0 + 10.0 * (2.0 * std::f64::consts::PI * 3.0 * t).sin();
            PitchEstimate {
                frequency_hz: (440.0_f64 * 2.0_f64.powf(cents / 1200.0)) as f32,
                confidence: 0.95,
                rms_db: -20.0,
                is_voiced: true,
                timestamp_samples: ts,
            }
        })
        .collect();
    let tail = frames(150.0, 0.0, 0.0, next_ts(&wobble));

    feed(&mut tracker, &mut history, &hold);
    feed(&mut tracker, &mut history, &wobble);
    feed(&mut tracker, &mut history, &tail);

    let evs = history.events();
    assert_eq!(
        evs.len(),
        1,
        "expected 1 event without flicker, got {evs:?}"
    );
    assert_eq!(evs[0].midi, 69);
}

#[test]
fn low_confidence_frames_ignored() {
    let mut tracker = NoteTracker::new(SR, TrackerConfig::default());
    let mut history = NoteHistory::new(512, 60.0);

    let low = frames(300.0, 440.0, 0.55, 0);
    feed(&mut tracker, &mut history, &low);

    assert!(history.is_empty());
    assert!(tracker.active_note().is_none());
}

#[test]
fn active_note_live_cents() {
    let mut tracker = NoteTracker::new(SR, TrackerConfig::default());
    let mut history = NoteHistory::new(512, 60.0);

    let a4_sharp = (440.0_f64 * 2.0_f64.powf(20.0 / 1200.0)) as f32;
    let a4_flat = (440.0_f64 * 2.0_f64.powf(-15.0 / 1200.0)) as f32;

    let s1 = frames(80.0, a4_sharp, 0.9, 0);
    feed(&mut tracker, &mut history, &s1);
    let note1 = tracker.active_note().expect("note should be active");
    assert_eq!(note1.midi, 69);
    assert!((note1.cents - 20.0).abs() < 0.2, "got {}", note1.cents);

    let s2 = frames(20.0, a4_flat, 0.9, next_ts(&s1));
    feed(&mut tracker, &mut history, &s2);
    let note2 = tracker.active_note().expect("note still active");
    assert_eq!(note2.midi, 69);
    assert!((note2.cents - (-15.0)).abs() < 0.2, "got {}", note2.cents);

    let tail = frames(120.0, 0.0, 0.0, next_ts(&s2));
    feed(&mut tracker, &mut history, &tail);
    assert!(tracker.active_note().is_none());
}

#[test]
fn finish_idempotent() {
    let mut tracker = NoteTracker::new(SR, TrackerConfig::default());
    let mut history = NoteHistory::new(512, 60.0);

    let s = frames(100.0, 440.0, 0.9, 0);
    feed(&mut tracker, &mut history, &s);
    assert!(tracker.active_note().is_some());

    tracker.finish(&mut history);
    assert!(tracker.active_note().is_none());
    let snap1 = history.events().to_vec();
    assert_eq!(snap1.len(), 1);
    assert!(!snap1[0].is_active);
    let now_after = tracker.now_sec();

    tracker.finish(&mut history);
    assert!(tracker.active_note().is_none());
    assert_eq!(history.events(), snap1.as_slice());
    assert_eq!(tracker.now_sec(), now_after);
}

#[test]
fn config_change_midnote_style_only() {
    let mut tracker = NoteTracker::new(SR, TrackerConfig::default());
    let mut history = NoteHistory::new(512, 60.0);

    let cs4_hz = midi_to_hz(61.0, 440.0);
    let p1 = frames(80.0, cs4_hz, 0.9, 0);
    feed(&mut tracker, &mut history, &p1);
    assert_eq!(tracker.active_note().unwrap().name, "C#");

    let cfg = TrackerConfig {
        accidental_style: AccidentalStyle::Flats,
        ..TrackerConfig::default()
    };
    tracker.set_config(cfg);
    assert_eq!(tracker.active_note().unwrap().name, "Db");

    let p2 = frames(80.0, cs4_hz, 0.9, next_ts(&p1));
    feed(&mut tracker, &mut history, &p2);
    assert_eq!(history.len(), 1, "style change must not split active note");
    assert_eq!(tracker.active_note().unwrap().name, "Db");
}

#[test]
fn a4_432_changes_quantization() {
    // 452 Hz is A4 (+46.6c) at A4=440, but A#4 (-21.7c) at A4=432.
    let mut t440 = NoteTracker::new(SR, TrackerConfig::default());
    let mut h440 = NoteHistory::new(512, 60.0);
    let seq = frames(120.0, 452.0, 0.9, 0);
    feed(&mut t440, &mut h440, &seq);
    assert_eq!(h440.events()[0].midi, 69);

    let cfg432 = TrackerConfig {
        a4_hz: 432.0,
        ..TrackerConfig::default()
    };
    let mut t432 = NoteTracker::new(SR, cfg432);
    let mut h432 = NoteHistory::new(512, 60.0);
    feed(&mut t432, &mut h432, &seq);
    assert_eq!(h432.events()[0].midi, 70);
}

#[test]
fn sample_rate_44k1_vs_48k_same_events() {
    let run = |sr: f32, hop: u64| {
        let mut tracker = NoteTracker::new(sr, TrackerConfig::default());
        let mut history = NoteHistory::new(512, 60.0);
        let n1 = frames_at(200.0, 220.0, 0.9, 0, sr, hop);
        let t2 = n1.last().unwrap().timestamp_samples + hop;
        let n2 = frames_at(200.0, 440.0, 0.9, t2, sr, hop);
        let t3 = n2.last().unwrap().timestamp_samples + hop;
        let tail = frames_at(150.0, 0.0, 0.0, t3, sr, hop);
        feed(&mut tracker, &mut history, &n1);
        feed(&mut tracker, &mut history, &n2);
        feed(&mut tracker, &mut history, &tail);
        history.events().to_vec()
    };

    let ev48 = run(48_000.0, 256);
    let ev44 = run(44_100.0, 256);

    assert_eq!(ev48.len(), 2);
    assert_eq!(ev44.len(), 2);
    for (a, b) in ev48.iter().zip(ev44.iter()) {
        assert_eq!(a.midi, b.midi);
        assert!((a.start_sec - b.start_sec).abs() < 0.015);
        assert!((a.end_sec - b.end_sec).abs() < 0.015);
    }
}

#[test]
fn nan_negative_backwards_timestamps_no_panic() {
    let mut tracker = NoteTracker::new(SR, TrackerConfig::default());
    let mut history = NoteHistory::new(512, 60.0);

    let good = frames(100.0, 440.0, 0.9, 48_000);
    feed(&mut tracker, &mut history, &good);
    assert_eq!(history.len(), 1);

    let hostile = [
        PitchEstimate {
            frequency_hz: f32::NAN,
            confidence: 0.9,
            rms_db: -10.0,
            is_voiced: true,
            timestamp_samples: 60_000,
        },
        PitchEstimate {
            frequency_hz: -100.0,
            confidence: f32::NAN,
            rms_db: f32::NEG_INFINITY,
            is_voiced: true,
            timestamp_samples: 60_256,
        },
        PitchEstimate {
            frequency_hz: f32::INFINITY,
            confidence: f32::INFINITY,
            rms_db: 0.0,
            is_voiced: true,
            timestamp_samples: 60_512,
        },
        // Backwards timestamp triggers finish-like reset.
        PitchEstimate {
            frequency_hz: 220.0,
            confidence: 0.95,
            rms_db: -20.0,
            is_voiced: true,
            timestamp_samples: 1000,
        },
    ];
    feed(&mut tracker, &mut history, &hostile);

    // Continue cleanly after backwards jump.
    let after = frames(100.0, 220.0, 0.95, 1000 + HOP);
    feed(&mut tracker, &mut history, &after);

    let evs = history.events();
    assert_eq!(evs.len(), 2);
    let active: Vec<&NoteEvent> = evs.iter().filter(|ev| ev.is_active).collect();
    let closed: Vec<&NoteEvent> = evs.iter().filter(|ev| !ev.is_active).collect();
    assert_eq!(active.len(), 1);
    assert_eq!(closed.len(), 1);
    assert_ne!(active[0].id, closed[0].id);
    for ev in evs {
        assert!(ev.start_sec.is_finite() && ev.end_sec.is_finite());
        assert!(ev.end_sec >= ev.start_sec);
        assert!(ev.avg_cents.is_finite());
        assert!(ev.confidence.is_finite() && (0.0..=1.0).contains(&ev.confidence));
    }
    // The backwards jump starts an earlier note, so begin_event sorts it first.
    assert!(evs.windows(2).all(|w| w[0].start_sec <= w[1].start_sec));
}

#[test]
fn ids_strictly_increasing_across_reset() {
    let mut tracker = NoteTracker::new(SR, TrackerConfig::default());
    let mut history = NoteHistory::new(512, 60.0);

    let n1 = frames(100.0, 440.0, 0.9, 0);
    feed(&mut tracker, &mut history, &n1);
    let id1 = history.events()[0].id;

    tracker.finish(&mut history);
    tracker.reset();
    history.clear();

    let n2 = frames(100.0, 220.0, 0.9, 0);
    feed(&mut tracker, &mut history, &n2);
    let id2 = history.events()[0].id;

    tracker.set_sample_rate(44_100.0);
    history.reset();

    let n3 = frames_at(100.0, 330.0, 0.9, 0, 44_100.0, HOP);
    feed(&mut tracker, &mut history, &n3);
    let id3 = history.events()[0].id;

    assert!(id1 < id2 && id2 < id3);
}

#[test]
fn long_run_property() {
    let mut tracker = NoteTracker::new(SR, TrackerConfig::default());
    let mut history = NoteHistory::new(512, 600.0);

    // Deterministic xorshift64 PRNG.
    let mut seed = 0x1234_5678_9abc_def0u64;
    let mut next_u64 = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };

    let mut ts = 0u64;
    for _ in 0..200 {
        let midi = 21 + (next_u64() % 88) as u8;
        let dur_ms = 20.0 + (next_u64() % 220) as f64;
        let hz = midi_to_hz(midi as f32, 440.0);
        let conf = if next_u64() % 10 == 0 { 0.4 } else { 0.9 };
        let note = frames(dur_ms, hz, conf, ts);
        ts = next_ts(&note);
        feed(&mut tracker, &mut history, &note);

        if next_u64() % 3 == 0 {
            let gap_ms = 15.0 + (next_u64() % 120) as f64;
            let gap = frames(gap_ms, 0.0, 0.0, ts);
            ts = next_ts(&gap);
            feed(&mut tracker, &mut history, &gap);
        }
    }

    let evs = history.events();
    assert!(!evs.is_empty());
    let active_count = evs.iter().filter(|e| e.is_active).count();
    assert!(active_count <= 1);
    if active_count == 1 {
        assert!(evs.last().unwrap().is_active);
    }
    for ev in evs {
        assert!(ev.start_sec.is_finite() && ev.end_sec.is_finite());
        assert!(ev.end_sec >= ev.start_sec);
        assert!(ev.avg_cents.is_finite());
        assert!(ev.confidence.is_finite() && (0.0..=1.0).contains(&ev.confidence));
    }
    for w in evs.windows(2) {
        assert!(w[0].id < w[1].id, "ids not strictly increasing");
        assert!(
            w[0].end_sec <= w[1].start_sec + 1e-9,
            "overlapping events: {} > {}",
            w[0].end_sec,
            w[1].start_sec
        );
    }
}

#[test]
fn enforce_max_voices_evicts_candidates_before_active() {
    let mut tracker = NoteTracker::new(
        SR,
        TrackerConfig {
            max_voices: 4,
            ..TrackerConfig::default()
        },
    );
    let mut history = NoteHistory::new_permanent();

    let active = |id: u64, midi: u8, start: f64, last: f64| Active {
        id,
        midi,
        start_sec: start,
        last_valid_sec: last,
        stats: NoteStats::new(),
        pending_candidate: None,
        release_since: None,
    };
    let candidate = |midi: u8, start: f64| Candidate {
        midi,
        start_sec: start,
        stats: NoteStats::new(),
    };
    let event = |id: u64, midi: u8, start: f64, end: f64| NoteEvent {
        id,
        midi,
        start_sec: start,
        end_sec: end,
        avg_cents: 0.0,
        confidence: 0.9,
        is_active: true,
    };

    history.begin_event(event(1, 60, 0.0, 0.1));
    history.begin_event(event(2, 64, 0.2, 0.3));
    tracker.slots[0].state = SlotState::Active(active(1, 60, 0.0, 0.1));
    tracker.slots[1].state = SlotState::Active(active(2, 64, 0.2, 0.3));
    tracker.slots[2].state = SlotState::Candidate(candidate(67, 0.4));
    tracker.slots[3].state = SlotState::Candidate(candidate(72, 0.5));

    tracker.config.max_voices = 2;
    tracker.enforce_max_voices(&mut history);

    let active_ids: Vec<u64> = tracker
        .slots
        .iter()
        .filter_map(|s| match &s.state {
            SlotState::Active(a) => Some(a.id),
            _ => None,
        })
        .collect();
    assert_eq!(active_ids.len(), 2);
    assert!(active_ids.contains(&1) && active_ids.contains(&2));
    assert_eq!(
        history.events().iter().filter(|e| e.is_active).count(),
        2,
        "evicting candidates must keep both active notes sounding"
    );

    // Shrinking to one evicts the active note with the earliest start and closes
    // it at its last valid frame, not at the caller's time.
    tracker.config.max_voices = 1;
    tracker.enforce_max_voices(&mut history);

    let closed = history
        .events()
        .iter()
        .find(|e| !e.is_active)
        .expect("one active note must be closed");
    assert_eq!(closed.id, 1);
    assert_eq!(closed.end_sec, 0.1);
    assert_eq!(
        tracker
            .slots
            .iter()
            .filter(|s| matches!(&s.state, SlotState::Active(_)))
            .count(),
        1
    );
}

#[test]
fn sanitized_config_fixes_nan_a4_and_extreme_hysteresis() {
    let config = TrackerConfig {
        a4_hz: f32::NAN,
        hysteresis_cents: 1e38,
        ..TrackerConfig::default()
    };
    let mut tracker = NoteTracker::new(SR, config);
    assert_eq!(tracker.config.a4_hz, 440.0);
    assert_eq!(tracker.config.hysteresis_cents, 100.0);

    let mut history = NoteHistory::new(512, 60.0);
    let a4 = frames(120.0, 440.0, 0.9, 0);
    feed(&mut tracker, &mut history, &a4);

    let ev = history.events().first().expect("A4 must be detected");
    assert_eq!(ev.midi, 69);
    assert!(ev.avg_cents.is_finite());
}

#[test]
fn tracker_ids_never_collide_with_manual_notes() {
    let mut tracker = NoteTracker::new(SR, TrackerConfig::default());
    let mut history = NoteHistory::new_permanent();

    let manual = |start: f64| NoteEvent {
        id: 0,
        midi: 60,
        start_sec: start,
        end_sec: start + 0.05,
        avg_cents: 0.0,
        confidence: 1.0,
        is_active: false,
    };
    assert_eq!(history.insert_manual_note(manual(0.0)), Some(1));
    assert_eq!(history.insert_manual_note(manual(0.1)), Some(2));

    let tone = frames(120.0, 440.0, 0.9, 0);
    feed(&mut tracker, &mut history, &tone);

    let tracker_note = history
        .events()
        .iter()
        .find(|e| e.midi == 69)
        .expect("tracker note must exist");
    assert_eq!(tracker_note.id, 3);
}

#[test]
fn validate_voice_range_bounds_match_freq_to_note() {
    let tracker = NoteTracker::new(SR, TrackerConfig::default());
    let hz_for = |midi_f: f64| (440.0 * 2.0_f64.powf((midi_f - 69.0) / 12.0)) as f32;
    let voice = |freq: f32| PitchVoice {
        frequency_hz: freq,
        confidence: 0.9,
    };

    // `freq_to_note` rejects on the rounded value: 127.4 and -0.4 are valid.
    assert!(tracker.validate_voice(&voice(hz_for(127.4))).is_some());
    assert!(tracker.validate_voice(&voice(hz_for(-0.4))).is_some());
    assert!(tracker.validate_voice(&voice(hz_for(128.0))).is_none());
    assert!(tracker.validate_voice(&voice(f32::NAN)).is_none());
}
