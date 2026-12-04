use super::*;
use notefy_dsp::{midi_to_hz, AccidentalStyle, NoteEvent};
use notefy_ui::NoteEditAction;

const SR: f32 = 48_000.0;
const HOP: u64 = 256;

fn voiced(midi: u8, frame_idx: u64) -> PitchFrame {
    PitchFrame::from_mono(PitchEstimate {
        frequency_hz: midi_to_hz(midi as f32, 440.0),
        confidence: 0.95,
        rms_db: -18.0,
        is_voiced: true,
        timestamp_samples: frame_idx * HOP,
    })
}

fn unvoiced(frame_idx: u64) -> PitchFrame {
    PitchFrame::from_mono(PitchEstimate {
        frequency_hz: 0.0,
        confidence: 0.0,
        rms_db: -120.0,
        is_voiced: false,
        timestamp_samples: frame_idx * HOP,
    })
}

fn chord(midis: &[u8], frame_idx: u64) -> PitchFrame {
    let mut frame = PitchFrame {
        rms_db: -18.0,
        timestamp_samples: frame_idx * HOP,
        ..PitchFrame::default()
    };
    for (voice, &midi) in frame.voices.iter_mut().zip(midis) {
        *voice = notefy_dsp::PitchVoice {
            frequency_hz: midi_to_hz(midi as f32, 440.0),
            confidence: 0.95,
        };
        frame.voice_count += 1;
    }
    frame
}

fn make_pipeline() -> (rtrb::Producer<PitchFrame>, AudioShared, UiPipeline) {
    let (prod, cons) = rtrb::RingBuffer::new(RING_CAPACITY);
    let shared = AudioShared::new(SR);
    let pipe = UiPipeline::new(cons, &shared);
    (prod, shared, pipe)
}

fn push_note(prod: &mut rtrb::Producer<PitchFrame>, midi: u8, start_frame: u64, count: u64) {
    for i in 0..count {
        prod.push(voiced(midi, start_frame + i)).unwrap();
    }
}

/// Push in ring-sized chunks so long takes fit through the ring.
fn pump_frames(
    pipe: &mut UiPipeline,
    prod: &mut rtrb::Producer<PitchFrame>,
    shared: &AudioShared,
    frames: Vec<PitchFrame>,
) {
    for chunk in frames.chunks(RING_CAPACITY / 2) {
        for frame in chunk {
            prod.push(*frame).unwrap();
        }
        pipe.pump_at(shared, Instant::now());
    }
}

fn frames_of(midi: Option<u8>, start_frame: u64, count: u64) -> Vec<PitchFrame> {
    (0..count)
        .map(|i| match midi {
            Some(midi) => voiced(midi, start_frame + i),
            None => unvoiced(start_frame + i),
        })
        .collect()
}

fn frame_count(sec: f64) -> u64 {
    (sec * SR as f64 / HOP as f64).round() as u64
}

#[test]
fn record_armed_pre_note_silence_does_not_advance_playhead() {
    let (mut prod, shared, mut pipe) = make_pipeline();
    assert!(pipe.record_armed());
    assert_eq!(pipe.silence_stop_sec(), DEFAULT_SILENCE_STOP_SEC);

    let frames = frames_of(None, 0, frame_count(10.0));
    pump_frames(&mut pipe, &mut prod, &shared, frames);

    let snap = pipe.snapshot();
    assert_eq!(snap.now_sec, 0.0, "idle silence must not move the playhead");
    assert!(snap.events.is_empty());
}

#[test]
fn record_armed_auto_starts_on_note_and_auto_stops_after_silence_trimming_tail() {
    let (mut prod, shared, mut pipe) = make_pipeline();

    let lead = frame_count(1.0);
    let note = frame_count(0.5);
    let mut frames = frames_of(None, 0, lead);
    frames.extend(frames_of(Some(69), lead, note));
    frames.extend(frames_of(None, lead + note, frame_count(3.2)));
    pump_frames(&mut pipe, &mut prod, &shared, frames);

    let snap = pipe.snapshot();
    assert_eq!(snap.events.len(), 1);
    let a4 = snap.events[0];
    assert_eq!(a4.midi, 69);
    assert!(a4.start_sec < 0.1, "A4 started at {}", a4.start_sec);
    assert!(
        (0.4..=0.6).contains(&a4.end_sec),
        "A4 ended at {}",
        a4.end_sec
    );
    assert!(!a4.is_active);
    assert!(
        (snap.now_sec - a4.end_sec).abs() <= 0.1,
        "playhead {} not trimmed to note end {}",
        snap.now_sec,
        a4.end_sec
    );
}

#[test]
fn record_armed_silence_stop_is_configurable() {
    let (mut prod, shared, mut pipe) = make_pipeline();

    let note = frame_count(0.5);
    let mut frames = frames_of(Some(69), 0, note);
    frames.extend(frames_of(None, note, frame_count(1.2)));
    pump_frames(&mut pipe, &mut prod, &shared, frames);
    assert!(
        pipe.snapshot().now_sec > 1.0,
        "1.2 s silence is under the 2 s default"
    );

    // A 1 s threshold stops the same take; the playhead trims back to the note end.
    let (mut prod, shared, mut pipe) = make_pipeline();
    pipe.set_silence_stop_sec(1.0);
    let mut frames = frames_of(Some(69), 0, note);
    frames.extend(frames_of(None, note, frame_count(1.2)));
    pump_frames(&mut pipe, &mut prod, &shared, frames);

    let snap = pipe.snapshot();
    let a4 = snap.events[0];
    assert!((snap.now_sec - a4.end_sec).abs() <= 0.1);
}

#[test]
fn record_armed_short_silence_under_limit_keeps_recording() {
    let (mut prod, shared, mut pipe) = make_pipeline();

    let note = frame_count(0.5);
    let mut frames = frames_of(Some(69), 0, note);
    frames.extend(frames_of(None, note, frame_count(1.5)));
    let c5_start = note + frame_count(1.5);
    frames.extend(frames_of(Some(72), c5_start, note));
    pump_frames(&mut pipe, &mut prod, &shared, frames);

    let snap = pipe.snapshot();
    assert_eq!(snap.events.len(), 2, "recording must bridge a short gap");
    let c5 = snap.events[1];
    assert_eq!(c5.midi, 72);
    assert!(
        (1.8..=2.2).contains(&c5.start_sec),
        "C5 started at {}",
        c5.start_sec
    );
}

#[test]
fn record_armed_next_note_after_auto_stop_appends_at_last_note_end() {
    let (mut prod, shared, mut pipe) = make_pipeline();

    let note = frame_count(0.5);
    let mut frames = frames_of(Some(69), 0, note);
    frames.extend(frames_of(None, note, frame_count(3.2)));
    let idle_start = note + frame_count(3.2);
    frames.extend(frames_of(None, idle_start, frame_count(3.0)));
    let c5_start = idle_start + frame_count(3.0);
    frames.extend(frames_of(Some(72), c5_start, note));
    pump_frames(&mut pipe, &mut prod, &shared, frames);

    let snap = pipe.snapshot();
    assert_eq!(snap.events.len(), 2);
    let (a4, c5) = (snap.events[0], snap.events[1]);
    assert_eq!(a4.midi, 69);
    assert_eq!(c5.midi, 72);
    assert!(
        (c5.start_sec - a4.end_sec).abs() <= 0.15,
        "C5 start {} must append at A4 end {}",
        c5.start_sec,
        a4.end_sec
    );
}

#[test]
fn epoch_change_clears_state_and_updates_sample_rate() {
    let (mut prod, shared, mut pipe) = make_pipeline();
    let t0 = Instant::now();

    // Feed 20 frames (~107 ms) of A4 -> active note in history.
    push_note(&mut prod, 69, 1, 20);
    pipe.pump_at(&shared, t0);
    assert!(pipe.snapshot().active_note.is_some());
    assert_eq!(pipe.snapshot().events.len(), 1);
    let playhead = pipe.snapshot().now_sec;

    // Simulate host re-init at 96 kHz + epoch bump, with a leftover stale frame in the ring.
    prod.push(voiced(69, 21)).unwrap();
    shared.set_sample_rate(96_000.0);
    shared.bump_epoch();

    pipe.pump_at(&shared, t0 + Duration::from_millis(16));
    assert_eq!(pipe.sample_rate, 96_000.0);
    let snap = pipe.snapshot();
    assert!(snap.active_note.is_none());
    assert!(snap.current_pitch.is_none());
    // The active note is closed, the recorded notes and playhead survive.
    assert_eq!(snap.events.len(), 1);
    assert!(!snap.events[0].is_active);
    assert_eq!(snap.now_sec, playhead);

    // New epoch frames (timestamps restart at 0) continue from the playhead.
    for i in 1..=30 {
        prod.push(PitchFrame::from_mono(PitchEstimate {
            frequency_hz: 440.0,
            confidence: 0.95,
            rms_db: -18.0,
            is_voiced: true,
            timestamp_samples: i * 512,
        }))
        .unwrap();
    }
    pipe.pump_at(&shared, t0 + Duration::from_millis(32));
    let snap = pipe.snapshot();
    assert_eq!(snap.active_note.map(|n| n.midi), Some(69));
    assert_eq!(snap.events.len(), 2);
    assert!(snap.events[1].start_sec >= playhead);
    assert!(snap.now_sec > playhead);
}

#[test]
fn mute_reset_and_reopen_preserve_recorded_notes() {
    let (mut prod, shared, mut pipe) = make_pipeline();
    let t0 = Instant::now();

    push_note(&mut prod, 60, 1, 20);
    pipe.pump_at(&shared, t0);
    assert_eq!(pipe.snapshot().events.len(), 1);
    let playhead = pipe.snapshot().now_sec;

    // Editor closes and reopens (`build` calls `mark_opened`), with stale items queued.
    push_note(&mut prod, 64, 21, 15);
    pipe.mark_opened();
    pipe.pump_at(&shared, t0 + Duration::from_millis(50));

    let snap = pipe.snapshot();
    assert_eq!(snap.events.len(), 1, "reopen must not wipe recorded notes");
    assert_eq!(snap.events[0].midi, 60);
    assert!(snap.active_note.is_none());
    assert!(snap.current_pitch.is_none());
    assert_eq!(snap.now_sec, playhead);

    // Playback after reopening records from the playhead, not the stale frames.
    push_note(&mut prod, 64, 100, 20);
    pipe.pump_at(&shared, t0 + Duration::from_millis(66));
    let snap = pipe.snapshot();
    assert_eq!(snap.events.len(), 2);
    assert_eq!(snap.events[1].midi, 64);
    assert!(snap.events[1].start_sec >= playhead);
}

#[test]
fn recording_starts_at_zero_even_after_idle_or_reset() {
    let (mut prod, shared, mut pipe) = make_pipeline();
    let t0 = Instant::now();

    // Detector timestamps already advanced 5 s into silence before playback starts.
    let idle_frames = (SR as u64 * 5) / HOP;
    push_note(&mut prod, 69, idle_frames, 20);
    pipe.pump_at(&shared, t0);

    let snap = pipe.snapshot();
    assert_eq!(snap.events.len(), 1);
    assert!(
        snap.events[0].start_sec < 0.15,
        "note started at {}",
        snap.events[0].start_sec
    );
    assert!(snap.now_sec > 0.0 && snap.now_sec < 1.0);

    // Clear + reset to 0 s, then playback after an epoch bump starts at 0 s again.
    pipe.apply_actions(
        UiActions {
            clear_history: true,
            ..Default::default()
        },
        &shared,
    );
    shared.bump_epoch();
    pipe.pump_at(&shared, t0 + Duration::from_millis(10));
    push_note(&mut prod, 69, 21, 20);
    pipe.pump_at(&shared, t0 + Duration::from_millis(16));
    let snap = pipe.snapshot();
    assert_eq!(snap.events.len(), 1);
    assert!(
        snap.events[0].start_sec < 0.15,
        "post-reset note started at {}",
        snap.events[0].start_sec
    );
}

fn recorded_notes_pipe() -> (rtrb::Producer<PitchFrame>, AudioShared, UiPipeline) {
    let (prod, shared, mut pipe) = make_pipeline();

    // C4 [0.0, 2.0], E4 [3.0, 5.0] as if recorded earlier; playhead at 5.0.
    for ev in [
        NoteEvent {
            id: 1,
            midi: 60,
            start_sec: 0.0,
            end_sec: 2.0,
            avg_cents: 0.0,
            confidence: 0.9,
            is_active: true,
        },
        NoteEvent {
            id: 2,
            midi: 64,
            start_sec: 3.0,
            end_sec: 5.0,
            avg_cents: 0.0,
            confidence: 0.9,
            is_active: true,
        },
    ] {
        pipe.history.begin_event(ev);
        let end = ev.end_sec;
        pipe.history.close_active(end);
    }
    pipe.playhead_sec = 5.0;
    (prod, shared, pipe)
}

#[test]
fn seek_to_moves_playhead_without_erasing_until_playback() {
    let (_prod, shared, mut pipe) = recorded_notes_pipe();

    pipe.seek_to(1.5, &shared);

    let snap = pipe.snapshot();
    assert_eq!(snap.now_sec, 1.5);
    assert_eq!(snap.events.len(), 2, "seek alone must not erase notes");
    assert_eq!(snap.events[0].midi, 60);
    assert_eq!(snap.events[1].midi, 64);
}

#[test]
fn seek_to_and_record_punches_in_at_target_time() {
    let (mut prod, shared, mut pipe) = recorded_notes_pipe();
    let t0 = Instant::now();
    pipe.seek_to(1.5, &shared);

    push_note(&mut prod, 69, 1000, 20);
    pipe.pump_at(&shared, t0);

    let snap = pipe.snapshot();
    assert_eq!(
        snap.events.len(),
        2,
        "C4 remains trimmed, E4 is gone, A4 added"
    );
    assert_eq!(snap.events[0].midi, 60);
    assert!((snap.events[0].end_sec - 1.5).abs() < 1e-9);
    assert_eq!(snap.events[1].midi, 69);
    assert!((snap.events[1].start_sec - 1.5).abs() < 0.05);
    assert!(snap.now_sec > 1.5);
}

#[test]
fn pipeline_retains_notes_past_60_seconds() {
    let (mut prod, shared, mut pipe) = make_pipeline();
    let t0 = Instant::now();

    // C4 at 0 s, silence gap, E4 at ~180 s (three times the old 60 s pruning age).
    push_note(&mut prod, 60, 1, 20);
    for i in 21..=40 {
        prod.push(unvoiced(i)).unwrap();
    }
    let far_frame = (SR as u64 * 180) / HOP;
    push_note(&mut prod, 64, far_frame, 20);

    pipe.pump_at(&shared, t0);

    let snap = pipe.snapshot();
    assert!(snap.now_sec > 60.0, "expected playhead past 60 s");
    assert_eq!(snap.events.len(), 2);
    assert_eq!(snap.events[0].midi, 60, "oldest note must be retained");
    assert_eq!(snap.events[1].midi, 64);
}

#[test]
fn standalone_defaults_false_and_roundtrips() {
    let shared = AudioShared::new(SR);
    assert!(!shared.is_standalone());
    shared.set_standalone(true);
    assert!(shared.is_standalone());
    shared.set_standalone(false);
    assert!(!shared.is_standalone());
}

#[test]
fn stall_closes_active_note_after_250ms() {
    let (mut prod, shared, mut pipe) = make_pipeline();
    let t0 = Instant::now();

    push_note(&mut prod, 69, 1, 20);
    pipe.pump_at(&shared, t0);
    let expected_now = pipe.snapshot().now_sec;
    assert!(pipe.snapshot().active_note.is_some());

    // Before 250 ms: still active.
    pipe.pump_at(&shared, t0 + Duration::from_millis(200));
    assert!(pipe.snapshot().active_note.is_some());
    assert!(pipe.snapshot().events[0].is_active);

    // Past 250 ms without frames: note closes, HUD clears, playhead preserves audio time.
    pipe.pump_at(&shared, t0 + Duration::from_millis(260));
    let snap = pipe.snapshot();
    assert!(snap.active_note.is_none());
    assert!(snap.current_pitch.is_none());
    assert_eq!(snap.events.len(), 1);
    assert!(!snap.events[0].is_active);
    assert_eq!(snap.now_sec, expected_now);
}

#[test]
fn full_ring_drops_and_counts() {
    let (mut prod, shared, mut pipe) = make_pipeline();
    let extra = 50usize;
    for i in 0..(RING_CAPACITY + extra) {
        if prod.push(voiced(69, (i + 1) as u64)).is_err() {
            shared.record_drop();
        }
    }
    assert_eq!(shared.dropped_frames(), extra as u32);

    // Consumer receives the oldest RING_CAPACITY frames (1..=256).
    let mut count = 0usize;
    let mut last_ts = 0u64;
    while let Ok(frame) = pipe.consumer.pop() {
        count += 1;
        assert_eq!(frame.timestamp_samples, count as u64 * HOP);
        last_ts = frame.timestamp_samples;
    }
    assert_eq!(count, RING_CAPACITY);
    assert_eq!(last_ts, RING_CAPACITY as u64 * HOP);
}

#[test]
fn clear_history_resets_board_and_playhead() {
    let (mut prod, shared, mut pipe) = make_pipeline();
    let t0 = Instant::now();

    // Note 1 (C4), silence gap (> 60 ms = 15 hops), Note 2 (E4, still active).
    push_note(&mut prod, 60, 1, 20);
    for i in 21..=40 {
        prod.push(unvoiced(i)).unwrap();
    }
    push_note(&mut prod, 64, 41, 20);

    pipe.pump_at(&shared, t0);
    assert_eq!(pipe.snapshot().events.len(), 2);

    pipe.apply_actions(
        UiActions {
            clear_history: true,
            ..Default::default()
        },
        &shared,
    );

    let snap = pipe.snapshot();
    assert!(snap.events.is_empty());
    assert!(snap.active_note.is_none());
    assert_eq!(snap.now_sec, 0.0, "next take starts at 0 s");
}

#[test]
fn pipeline_poly_chord_updates_active_notes() {
    let (mut prod, shared, mut pipe) = make_pipeline();
    let t0 = Instant::now();
    pipe.set_config(TrackerConfig {
        max_voices: 4,
        ..TrackerConfig::default()
    });

    for i in 1..=20 {
        prod.push(chord(&[60, 64, 67], i)).unwrap();
    }
    pipe.pump_at(&shared, t0);

    let snap = pipe.snapshot();
    let active: Vec<u8> = snap.active_notes.iter().map(|n| n.midi).collect();
    assert_eq!(active, vec![60, 64, 67], "active_notes");
    assert_eq!(snap.active_note.map(|n| n.midi), Some(60));
    let events: Vec<u8> = snap.events.iter().map(|e| e.midi).collect();
    assert_eq!(events, vec![60, 64, 67], "events");
}

#[test]
fn delete_note_removes_target_from_events() {
    let (mut prod, shared, mut pipe) = make_pipeline();
    let t0 = Instant::now();

    // C4 completed, E4 active.
    push_note(&mut prod, 60, 1, 20);
    for i in 21..=40 {
        prod.push(unvoiced(i)).unwrap();
    }
    push_note(&mut prod, 64, 41, 20);
    pipe.pump_at(&shared, t0);

    let (completed, active) = {
        let snap = pipe.snapshot();
        assert_eq!(snap.events.len(), 2);
        (snap.events[0].id, snap.events[1].id)
    };

    pipe.apply_actions(
        UiActions {
            delete_note_id: Some(completed),
            ..Default::default()
        },
        &shared,
    );
    assert_eq!(pipe.snapshot().events.len(), 1);
    assert_eq!(pipe.snapshot().events[0].id, active);

    // Deleting the active note also resets the tracker.
    pipe.apply_actions(
        UiActions {
            delete_note_id: Some(active),
            ..Default::default()
        },
        &shared,
    );
    let snap = pipe.snapshot();
    assert!(snap.events.is_empty());
    assert!(snap.active_note.is_none());

    // Unknown id is a no-op.
    pipe.apply_actions(
        UiActions {
            delete_note_id: Some(999),
            ..Default::default()
        },
        &shared,
    );
    assert!(pipe.snapshot().events.is_empty());
}

fn analyzed_a4_clip() -> AnalyzedClip {
    AnalyzedClip {
        clip: Arc::new(LoadedClip {
            name: "clip.wav".to_owned(),
            sample_rate: SR,
            samples: vec![0.0; 8],
        }),
        events: vec![NoteEvent {
            id: 1,
            midi: 69,
            start_sec: 0.1,
            end_sec: 0.9,
            avg_cents: 2.0,
            confidence: 0.9,
            is_active: false,
        }],
        duration_sec: 1.0,
    }
}

#[test]
fn load_analyzed_clip_clears_previous_notes() {
    let (mut prod, shared, mut pipe) = make_pipeline();
    let t0 = Instant::now();

    push_note(&mut prod, 60, 1, 20);
    pipe.pump_at(&shared, t0);
    assert_eq!(pipe.snapshot().events.len(), 1);

    pipe.load_analyzed_clip(analyzed_a4_clip());
    let snap = pipe.snapshot();
    assert_eq!(snap.events.len(), 1, "previous C4 must be cleared");
    assert_eq!(snap.events[0].midi, 69);
    assert!(!snap.events[0].is_active);
    assert_eq!(snap.now_sec, 0.0, "playhead starts at the clip's beginning");
    assert_eq!(
        pipe.loaded_clip().map(|c| c.name.as_str()),
        Some("clip.wav")
    );

    // Audio loads disarm `Record`, so live playback must not append to the clip's board.
    pipe.set_record_armed(false, &shared);
    push_note(&mut prod, 57, 21, 20);
    pipe.pump_at(&shared, t0 + Duration::from_millis(16));
    let snap = pipe.snapshot();
    assert_eq!(snap.events.len(), 1);
    assert_eq!(snap.events[0].midi, 69);
    assert!(snap.current_pitch.is_none());
    assert_eq!(snap.now_sec, 0.0);
    assert!(
        pipe.loaded_clip().is_some(),
        "disarmed live audio keeps the clip"
    );

    // Clear drops the clip and live notes appear again.
    pipe.apply_actions(
        UiActions {
            clear_history: true,
            ..Default::default()
        },
        &shared,
    );
    assert!(pipe.loaded_clip().is_none());
    assert!(pipe.snapshot().events.is_empty());
}

#[test]
fn rearmed_record_overwrites_loaded_clip_from_playhead() {
    let (mut prod, shared, mut pipe) = make_pipeline();
    pipe.finish_clip_load(analyzed_a4_clip());
    assert_eq!(pipe.snapshot().events.len(), 1);
    assert!(pipe.pending_punch_in, "finish must arm punch-in");

    // Audio loads disarm Record; the user re-arms it and seeks first.
    pipe.set_record_armed(false, &shared);
    pipe.set_record_armed(true, &shared);
    pipe.seek_to(0.5, &shared);

    push_note(&mut prod, 72, 1, 20);
    pipe.pump_at(&shared, Instant::now());

    assert!(
        pipe.loaded_clip().is_none(),
        "live recording must replace the clip"
    );
    let snap = pipe.snapshot();
    assert_eq!(snap.events.len(), 2, "{:?}", snap.events);
    let (a4, c5) = (snap.events[0], snap.events[1]);
    assert_eq!(a4.midi, 69);
    assert!((a4.end_sec - 0.5).abs() < 1e-9, "clip trimmed at seek");
    assert_eq!(c5.midi, 72);
    assert!(
        (c5.start_sec - 0.5).abs() < 0.05,
        "recording started at {}",
        c5.start_sec
    );
}

#[test]
fn rearmed_record_without_seek_overwrites_from_current_playhead() {
    let (mut prod, shared, mut pipe) = make_pipeline();
    pipe.finish_clip_load(analyzed_a4_clip());
    assert_eq!(pipe.snapshot().now_sec, 0.0);

    pipe.set_record_armed(false, &shared);
    pipe.set_record_armed(true, &shared);
    push_note(&mut prod, 72, 1, 20);
    pipe.pump_at(&shared, Instant::now());

    assert!(pipe.loaded_clip().is_none());
    let snap = pipe.snapshot();
    assert_eq!(snap.events.len(), 1, "{:?}", snap.events);
    assert_eq!(snap.events[0].midi, 72);
    assert!(snap.events[0].start_sec < 0.1);
}

#[test]
fn load_midi_events_replaces_board_and_clears_clip() {
    let (mut prod, shared, mut pipe) = make_pipeline();
    pipe.load_analyzed_clip(analyzed_a4_clip());
    assert!(pipe.loaded_clip().is_some());
    push_note(&mut prod, 57, 21, 20);

    let ev = |id, midi, start_sec, end_sec| NoteEvent {
        id,
        midi,
        start_sec,
        end_sec,
        avg_cents: 0.0,
        confidence: 1.0,
        is_active: false,
    };
    pipe.load_midi_events(vec![ev(1, 60, 0.0, 0.5), ev(2, 64, 1.0, 2.5)]);

    assert!(pipe.loaded_clip().is_none());
    let snap = pipe.snapshot();
    assert_eq!(snap.events.len(), 2);
    assert_eq!(snap.events[0].midi, 60);
    assert_eq!(snap.events[1].midi, 64);
    assert!(snap.events.iter().all(|event| !event.is_active));
    assert_eq!(snap.now_sec, 2.5);

    pipe.pump_at(&shared, Instant::now());
    let snap = pipe.snapshot();
    assert_eq!(snap.events.len(), 2);
    assert_eq!(snap.now_sec, 2.5);

    pipe.load_midi_events(Vec::new());
    let snap = pipe.snapshot();
    assert!(snap.events.is_empty());
    assert_eq!(snap.now_sec, 0.0);
    assert!(pipe.loaded_clip().is_none());
}

#[test]
fn progressive_clip_load_updates_events_and_ignores_live_frames() {
    let (mut prod, shared, mut pipe) = make_pipeline();
    let t0 = Instant::now();

    pipe.begin_clip_load("test.wav".to_owned());
    assert_eq!(pipe.snapshot().loading.unwrap().label, "test.wav");

    // Live frames are drained, not recorded, while the clip loads.
    push_note(&mut prod, 60, 1, 20);
    pipe.pump_at(&shared, t0);
    {
        let snap = pipe.snapshot();
        assert!(snap.events.is_empty());
        assert!(snap.current_pitch.is_none());
        assert_eq!(snap.loading.unwrap().progress, None);
    }

    let ev = |id, midi, start_sec, end_sec| NoteEvent {
        id,
        midi,
        start_sec,
        end_sec,
        avg_cents: 0.0,
        confidence: 0.9,
        is_active: false,
    };
    let ev1 = ev(1, 60, 0.0, 0.5);
    let ev2 = ev(2, 64, 1.0, 1.5);

    pipe.apply_clip_progress(0.25, vec![ev1], 0.5);
    {
        let snap = pipe.snapshot();
        assert_eq!(snap.events.len(), 1);
        assert_eq!(snap.events[0].midi, 60);
        assert_eq!(snap.loading.as_ref().unwrap().progress, Some(0.25));
        assert_eq!(snap.now_sec, 0.5);
    }

    pipe.apply_clip_progress(0.75, vec![ev1, ev2], 1.5);
    {
        let snap = pipe.snapshot();
        assert_eq!(snap.events.len(), 2);
        assert_eq!(snap.events[1].midi, 64);
        assert_eq!(snap.loading.as_ref().unwrap().progress, Some(0.75));
        assert_eq!(snap.now_sec, 1.5);
    }

    pipe.apply_clip_progress(f32::NAN, vec![ev1], 0.5);
    assert_eq!(pipe.snapshot().loading.unwrap().progress, Some(0.0));

    pipe.finish_clip_load(analyzed_a4_clip());
    {
        let snap = pipe.snapshot();
        assert!(snap.loading.is_none());
        assert_eq!(snap.events.len(), 1);
        assert_eq!(snap.events[0].midi, 69);
        assert_eq!(snap.now_sec, 0.0, "finished clip restarts at 0 s");
    }
    assert_eq!(
        pipe.loaded_clip().map(|c| c.name.as_str()),
        Some("clip.wav")
    );
}

#[test]
fn clear_history_cancels_loading_state() {
    let (_prod, _shared, mut pipe) = make_pipeline();

    pipe.begin_clip_load("test.wav".to_owned());
    pipe.apply_clip_progress(
        0.5,
        vec![NoteEvent {
            id: 1,
            midi: 60,
            start_sec: 0.0,
            end_sec: 0.5,
            avg_cents: 0.0,
            confidence: 0.9,
            is_active: false,
        }],
        0.5,
    );
    assert!(pipe.snapshot().loading.is_some());
    assert_eq!(pipe.snapshot().events.len(), 1);

    pipe.apply_actions(
        UiActions {
            clear_history: true,
            ..Default::default()
        },
        &_shared,
    );

    let snap = pipe.snapshot();
    assert!(snap.loading.is_none());
    assert!(snap.events.is_empty());
    assert_eq!(snap.now_sec, 0.0);
}

#[test]
fn set_config_updates_snapshot_and_style() {
    let (mut prod, shared, mut pipe) = make_pipeline();
    let t0 = Instant::now();

    // C#4 / Db4 (MIDI 61).
    push_note(&mut prod, 61, 1, 20);
    pipe.pump_at(&shared, t0);
    assert_eq!(pipe.snapshot().events.len(), 1);
    assert_eq!(pipe.snapshot().active_note.unwrap().name, "C#");

    let mut config = pipe.config();
    config.accidental_style = AccidentalStyle::Flats;
    pipe.set_config(config);

    // Must flip labels without splitting the active note.
    let snap = pipe.snapshot();
    assert_eq!(snap.accidental_style, AccidentalStyle::Flats);
    assert_eq!(snap.active_note.unwrap().name, "Db");
    assert_eq!(snap.events.len(), 1);
    assert!(snap.events[0].is_active);
    assert_eq!(pipe.config().accidental_style, AccidentalStyle::Flats);
}

#[test]
fn seek_to_sanitizes_nan_and_negative() {
    let (_prod, _shared, mut pipe) = recorded_notes_pipe();
    assert_eq!(pipe.snapshot().now_sec, 5.0);

    pipe.seek_to(f64::NAN, &_shared);
    assert_eq!(pipe.snapshot().now_sec, 5.0, "NaN must be a no-op");

    pipe.seek_to(-2.0, &_shared);
    assert_eq!(pipe.snapshot().now_sec, 0.0, "negative targets clamp to 0");
}

#[test]
fn fail_clip_load_resumes_live_capture() {
    let (mut prod, shared, mut pipe) = make_pipeline();
    // Stale auto-stop anchor from a previous take at 10 s.
    pipe.playhead_sec = 10.0;
    pipe.last_active_playhead_sec = 10.0;

    pipe.begin_clip_load("missing.wav".to_owned());
    assert_eq!(pipe.playhead_sec, 0.0);
    assert_eq!(pipe.last_active_playhead_sec, 0.0);

    // Frames during the failed load are dropped.
    push_note(&mut prod, 60, 1, 20);
    pipe.pump_at(&shared, Instant::now());
    assert!(pipe.snapshot().events.is_empty());

    pipe.fail_clip_load();

    // Live capture resumes; the later auto-stop trims to the new note, not the stale 10 s.
    let note = frame_count(0.5);
    let mut frames = frames_of(Some(69), 0, note);
    frames.extend(frames_of(None, note, frame_count(3.2)));
    pump_frames(&mut pipe, &mut prod, &shared, frames);

    let snap = pipe.snapshot();
    assert_eq!(snap.events.len(), 1, "{:?}", snap.events);
    assert_eq!(snap.events[0].midi, 69);
    assert!(!snap.events[0].is_active);
    assert!(snap.now_sec < 1.0, "auto-stop rewound to {}", snap.now_sec);
}

#[test]
fn audio_shared_flush_epoch_increments() {
    let shared = AudioShared::new(SR);
    assert_eq!(shared.audition_flush_epoch(), 0);

    shared.bump_audition_flush();
    assert_eq!(shared.audition_flush_epoch(), 1);

    shared.bump_audition_flush();
    assert_eq!(shared.audition_flush_epoch(), 2);
    assert_eq!(shared.audition_flush_ack_epoch(), 0);
    shared.acknowledge_audition_flush(2);
    assert_eq!(shared.audition_flush_ack_epoch(), 2);
}

#[test]
fn pipeline_live_audio_respects_cap_and_resets() {
    let (_prod, cons) = rtrb::RingBuffer::new(RING_CAPACITY);
    let (mut audio_tx, audio_rx) = rtrb::RingBuffer::new(AUDIO_CAPTURE_RING_CAPACITY);
    let shared = AudioShared::new(SR);
    let mut pipe = UiPipeline::new(cons, &shared);
    pipe.set_audio_capture_rx(audio_rx);

    shared.set_sample_rate(10.0);
    shared.bump_epoch();
    pipe.pump(&shared);
    for i in 0..AUDIO_CAPTURE_RING_CAPACITY {
        audio_tx.push(i as f32).unwrap();
    }
    pipe.auto_recording = true;
    pipe.pump(&shared);
    assert_eq!(pipe.live_audio.len(), 10 * MAX_LIVE_AUDIO_SEC as usize);

    pipe.apply_actions(
        UiActions {
            clear_history: true,
            ..Default::default()
        },
        &shared,
    );
    assert!(pipe.live_audio.is_empty());
    assert!(!pipe.has_reanalysis_audio());

    for sample in [0.1, 0.2, 0.3] {
        audio_tx.push(sample).unwrap();
    }
    pipe.auto_recording = true;
    pipe.pump(&shared);
    assert_eq!(pipe.live_audio, [0.1, 0.2, 0.3]);

    shared.set_sample_rate(20.0);
    shared.bump_epoch();
    pipe.pump(&shared);
    assert!(pipe.live_audio.is_empty());
    assert_eq!(pipe.live_audio_sample_rate, 20.0);

    pipe.load_midi_events(Vec::new());
    assert!(pipe.live_audio.is_empty());
    pipe.live_audio.extend([0.4, 0.5]);
    pipe.begin_clip_load("loading.wav".to_owned());
    assert!(pipe.live_audio.is_empty());
}

#[test]
fn auto_stop_trims_live_audio_to_last_active_playhead() {
    let (mut prod, shared, mut pipe) = make_pipeline();
    pipe.live_audio = vec![0.25; 120_000]; // 2.5 s of trailing silence at 48 kHz

    let note = frame_count(0.5);
    let mut frames = frames_of(Some(69), 0, note);
    frames.extend(frames_of(None, note, frame_count(3.2)));
    pump_frames(&mut pipe, &mut prod, &shared, frames);

    assert!(!pipe.auto_recording, "silence must auto-stop the take");
    let expected = (pipe.last_active_playhead_sec * f64::from(SR)).round() as usize;
    assert_eq!(pipe.live_audio.len(), expected);
    assert!(
        pipe.live_audio.len() < 120_000,
        "trailing silence must be gone"
    );
}

#[test]
fn punch_in_truncates_live_audio_at_seek_position() {
    let (mut prod, shared, mut pipe) = make_pipeline();
    pipe.live_audio = vec![0.5; 96_000]; // 2.0 s of previous audio

    pipe.seek_to(0.5, &shared);
    push_note(&mut prod, 72, 1, 20);
    pipe.pump_at(&shared, Instant::now());

    assert_eq!(pipe.live_audio.len(), 24_000);
}

#[test]
fn apply_clip_progress_preserves_sibling_active_voice() {
    let (_prod, _shared, mut pipe) = make_pipeline();
    pipe.begin_clip_load("poly.wav".to_owned());

    let ev = |id, midi, start_sec, end_sec, is_active| NoteEvent {
        id,
        midi,
        start_sec,
        end_sec,
        avg_cents: 0.0,
        confidence: 0.9,
        is_active,
    };
    pipe.apply_clip_progress(
        0.5,
        vec![ev(1, 60, 0.0, 0.5, true), ev(2, 64, 1.0, 1.5, false)],
        1.5,
    );

    let snap = pipe.snapshot();
    assert_eq!(snap.events.len(), 2);
    assert!(snap.events[0].is_active, "active sibling must stay open");
    assert!(!snap.events[1].is_active, "closed note stays closed");
}

#[test]
fn delete_active_poly_note_closes_sibling_voices() {
    let (mut prod, shared, mut pipe) = make_pipeline();
    pipe.set_config(TrackerConfig {
        max_voices: 4,
        ..TrackerConfig::default()
    });

    for i in 1..=20 {
        prod.push(chord(&[60, 64], i)).unwrap();
    }
    pipe.pump_at(&shared, Instant::now());

    let (first, sibling) = {
        let snap = pipe.snapshot();
        assert_eq!(snap.events.len(), 2, "{:?}", snap.events);
        (snap.events[0].id, snap.events[1].id)
    };
    pipe.apply_actions(
        UiActions {
            delete_note_id: Some(first),
            ..Default::default()
        },
        &shared,
    );

    let snap = pipe.snapshot();
    assert_eq!(snap.events.len(), 1);
    assert_eq!(snap.events[0].id, sibling);
    assert!(!snap.events[0].is_active, "sibling voice must close");
    assert!(snap.events[0].end_sec.is_finite());
}

#[test]
fn record_armed_allows_playback_toggle() {
    let (_prod, shared, mut pipe) = make_pipeline();
    let (audition_tx, mut audition_rx) =
        rtrb::RingBuffer::new(crate::audition::AUDITION_RING_CAPACITY);
    pipe.set_audition_tx(audition_tx);
    pipe.load_midi_events(vec![NoteEvent {
        id: 1,
        midi: 69,
        start_sec: 0.0,
        end_sec: 2.0,
        avg_cents: 0.0,
        confidence: 1.0,
        is_active: false,
    }]);

    // Playback works while `Record` is armed.
    assert!(pipe.record_armed());
    pipe.toggle_playback(&shared, 440.0);
    assert!(pipe.is_playing());
    assert!(pipe.pump_audition(&shared));
    shared.acknowledge_audition_flush(shared.audition_flush_epoch());
    pipe.pump_audition(&shared);
    assert!(audition_rx.pop().is_ok());

    // Arming/disarming must not stop playback.
    pipe.set_record_armed(false, &shared);
    assert!(pipe.is_playing());
    pipe.set_record_armed(true, &shared);
    assert!(pipe.is_playing());
    pipe.toggle_playback(&shared, 440.0);
    assert!(!pipe.is_playing());

    pipe.toggle_playback(&shared, 440.0);
    let epoch = shared.audition_flush_epoch();
    pipe.seek_to(0.5, &shared);
    assert!(!pipe.is_playing());
    assert!(shared.audition_flush_epoch() > epoch);

    pipe.toggle_playback(&shared, 440.0);
    pipe.apply_actions(
        UiActions {
            clear_history: true,
            ..Default::default()
        },
        &shared,
    );
    assert!(!pipe.is_playing());
    assert!(pipe.snapshot().events.is_empty());

    pipe.load_midi_events(vec![NoteEvent {
        id: 2,
        midi: 60,
        start_sec: 0.0,
        end_sec: 1.0,
        avg_cents: 0.0,
        confidence: 1.0,
        is_active: false,
    }]);
    pipe.toggle_playback(&shared, 440.0);
    pipe.apply_actions(
        UiActions {
            delete_note_id: Some(2),
            ..Default::default()
        },
        &shared,
    );
    assert!(!pipe.is_playing());
    assert!(pipe.snapshot().events.is_empty());
}

#[test]
fn natural_end_resets_playhead_while_pause_preserves_it() {
    let (_prod, shared, mut pipe) = make_pipeline();
    let (audition_tx, mut audition_rx) =
        rtrb::RingBuffer::new(crate::audition::AUDITION_RING_CAPACITY);
    pipe.set_audition_tx(audition_tx);
    pipe.load_midi_events(vec![NoteEvent {
        id: 1,
        midi: 69,
        start_sec: 0.0,
        end_sec: 0.05,
        avg_cents: 0.0,
        confidence: 1.0,
        is_active: false,
    }]);

    pipe.toggle_playback(&shared, 440.0);
    shared.acknowledge_audition_flush(shared.audition_flush_epoch());
    let mut pumped = 0;
    while pipe.is_playing() && pumped < 1_000 {
        pipe.pump_audition(&shared);
        while audition_rx.pop().is_ok() {}
        pumped += 1;
    }
    assert!(
        !pipe.is_playing(),
        "playback must stop after the queued tail"
    );
    assert!(pumped > 1);
    assert_eq!(pipe.snapshot().now_sec, 0.0, "end must rewind the playhead");

    // Pausing mid-playback keeps the current playhead for resume.
    pipe.toggle_playback(&shared, 440.0);
    shared.acknowledge_audition_flush(shared.audition_flush_epoch());
    pipe.pump_audition(&shared);
    for _ in 0..480 {
        assert!(audition_rx.pop().is_ok());
    }
    pipe.pump_audition(&shared);
    let paused = pipe.snapshot().now_sec;
    assert!(paused > 0.0 && paused < 0.05, "paused at {paused}");

    pipe.toggle_playback(&shared, 440.0);
    assert!(!pipe.is_playing());
    shared.acknowledge_audition_flush(shared.audition_flush_epoch());
    pipe.pump_audition(&shared);
    assert_eq!(pipe.snapshot().now_sec, paused);
}

#[test]
fn record_disarmed_ignores_incoming_frames() {
    let (mut prod, shared, mut pipe) = make_pipeline();
    let (mut audio_tx, audio_rx) = rtrb::RingBuffer::new(AUDIO_CAPTURE_RING_CAPACITY);
    pipe.set_audio_capture_rx(audio_rx);
    pipe.set_record_armed(false, &shared);
    assert!(!pipe.record_armed());

    push_note(&mut prod, 69, 1, 100);
    for sample in [0.1, 0.2, 0.3] {
        audio_tx.push(sample).unwrap();
    }
    pipe.pump_at(&shared, Instant::now());

    let snap = pipe.snapshot();
    assert!(snap.events.is_empty(), "disarmed Record must not record");
    assert!(snap.current_pitch.is_none());
    assert!(snap.active_notes.is_empty());
    assert_eq!(snap.now_sec, 0.0, "disarmed playhead must not move");
    assert!(pipe.live_audio.is_empty(), "disarmed audio must be dropped");
    assert!(!pipe.is_actively_recording(&shared));
}

#[test]
fn voiced_input_stops_playback_and_starts_recording() {
    let (mut prod, shared, mut pipe) = make_pipeline();
    let (audition_tx, _audition_rx) =
        rtrb::RingBuffer::new(crate::audition::AUDITION_RING_CAPACITY);
    pipe.set_audition_tx(audition_tx);
    pipe.load_midi_events(vec![NoteEvent {
        id: 1,
        midi: 60,
        start_sec: 0.0,
        end_sec: 1.0,
        avg_cents: 0.0,
        confidence: 1.0,
        is_active: false,
    }]);
    assert!(pipe.record_armed());

    pipe.toggle_playback(&shared, 440.0);
    assert!(pipe.is_playing());
    let epoch = shared.audition_flush_epoch();

    push_note(&mut prod, 69, 1, 20);
    pipe.pump_at(&shared, Instant::now());

    assert!(!pipe.is_playing(), "voiced input must stop playback");
    assert!(
        shared.audition_flush_epoch() > epoch,
        "playback handoff must flush queued audition audio"
    );
    assert!(pipe.auto_recording, "auto-recording must start");
    assert!(pipe.is_actively_recording(&shared));
    assert_eq!(pipe.snapshot().active_note.map(|n| n.midi), Some(69));
}

#[test]
fn reanalysis_loading_indicator_tracks_progress_and_keeps_board() {
    let (_prod, _shared, mut pipe) = make_pipeline();
    pipe.load_midi_events(vec![NoteEvent {
        id: 1,
        midi: 60,
        start_sec: 0.0,
        end_sec: 1.0,
        avg_cents: 0.0,
        confidence: 1.0,
        is_active: false,
    }]);
    assert!(pipe.snapshot().loading.is_none());

    pipe.begin_reanalysis_load("Recorded Audio".to_owned());
    {
        let snap = pipe.snapshot();
        let loading = snap.loading.clone().expect("loading indicator");
        assert_eq!(loading.label, "Recorded Audio");
        assert_eq!(loading.progress, None);
        assert_eq!(snap.events.len(), 1, "starting reanalysis keeps notes");
        assert_eq!(snap.now_sec, 1.0);
    }

    pipe.set_loading_progress(0.42);
    assert_eq!(pipe.snapshot().loading.unwrap().progress, Some(0.42));
    pipe.set_loading_progress(f32::NAN);
    assert_eq!(pipe.snapshot().loading.unwrap().progress, Some(0.0));

    pipe.finish_reanalysis_clip(analyzed_a4_clip(), true);
    assert!(pipe.snapshot().loading.is_none());

    pipe.begin_reanalysis_load("bad.wav".to_owned());
    pipe.fail_clip_load();
    assert!(pipe.snapshot().loading.is_none());
}

#[test]
fn pipeline_manual_edit_sets_flag_and_updates_history() {
    let (_prod, _shared, mut pipe) = make_pipeline();
    let created = pipe
        .apply_note_edit(NoteEditAction::Create {
            midi: 60,
            start_sec: 1.0,
            end_sec: 1.5,
        })
        .unwrap();
    assert!(pipe.has_manual_edits());
    assert_eq!(created.midi, 60);
    assert!(!created.is_active);

    let updated = pipe
        .apply_note_edit(NoteEditAction::Update {
            id: created.id,
            midi: 64,
            start_sec: 0.5,
            end_sec: 0.7,
        })
        .unwrap();
    assert_eq!(updated.midi, 64);
    assert_eq!(pipe.snapshot().events[0].start_sec, 0.5);
    assert!(pipe.has_manual_edits());
    pipe.clear_manual_edits();
    assert!(!pipe.has_manual_edits());
}

#[test]
fn pipeline_reanalysis_source_prefers_loaded_clip_then_live_audio() {
    let (_prod, _shared, mut pipe) = make_pipeline();
    let clip = LoadedClip {
        name: "source.wav".to_owned(),
        sample_rate: SR,
        samples: vec![0.25; 32],
    };
    pipe.load_analyzed_clip(AnalyzedClip {
        clip: std::sync::Arc::new(clip),
        events: Vec::new(),
        duration_sec: 32.0 / f64::from(SR),
    });
    let source = pipe.reanalysis_source().unwrap();
    assert_eq!(source.name, "source.wav");
    assert!(Arc::ptr_eq(
        &source,
        pipe.loaded_clip.as_ref().expect("loaded clip")
    ));

    pipe.clear_clip();
    pipe.live_audio = vec![0.1, -0.2];
    pipe.live_audio_sample_rate = 44_100.0;
    let source = pipe.reanalysis_source().unwrap();
    assert_eq!(source.name, "Recorded Audio");
    assert_eq!(source.samples, [0.1, -0.2]);
    assert_eq!(source.sample_rate, 44_100.0);
}
