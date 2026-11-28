//! End-to-end DSP pipeline test: synthetic melody → `PitchDetector` → `NoteTracker` → `NoteHistory`.

mod common;

use common::chord;
use notefy_dsp::history::NoteHistory;
use notefy_dsp::midi_to_hz;
use notefy_dsp::pitch::PitchDetector;
use notefy_dsp::tracker::{NoteTracker, TrackerConfig};
use notefy_dsp::{PitchFrame, PitchVoice};
use std::f64::consts::TAU;

struct Segment {
    midi: Option<u8>,
    dur_sec: f64,
}

const SCRIPT: &[Segment] = &[
    Segment {
        midi: Some(40), // E2
        dur_sec: 0.5,
    },
    Segment {
        midi: Some(43), // G2
        dur_sec: 0.5,
    },
    Segment {
        midi: Some(45), // A2
        dur_sec: 0.5,
    },
    Segment {
        midi: None, // silence
        dur_sec: 0.3,
    },
    Segment {
        midi: Some(21), // A0
        dur_sec: 0.8,
    },
    Segment {
        midi: Some(69), // A4
        dur_sec: 0.5,
    },
    Segment {
        midi: Some(84), // C6
        dur_sec: 0.4,
    },
];

fn gen_saw(freq: f64, n: usize, rate: f64) -> Vec<f32> {
    let max_h = (((rate * 0.45) / freq).floor() as usize).clamp(1, 32);
    let attack = (0.005 * rate).max(1.0);
    let release = (0.005 * rate).max(1.0);
    let scale = 0.7 * 2.0 / std::f64::consts::PI;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f64 / rate;
        let env = (i as f64 / attack)
            .min(((n - 1 - i) as f64 / release).max(0.0))
            .min(1.0);
        let mut s = 0.0;
        for h in 1..=max_h {
            s += (TAU * freq * h as f64 * t).sin() / h as f64;
        }
        out.push((env * scale * s).clamp(-1.0, 1.0) as f32);
    }
    out
}

fn build_script_audio(sample_rate: f32) -> (Vec<f32>, Vec<(u8, f64, f64)>) {
    let rate = sample_rate as f64;
    let mut samples = Vec::new();
    let mut expected = Vec::new();
    let mut cursor_sec = 0.0;

    for seg in SCRIPT {
        let n = (seg.dur_sec * rate).round() as usize;
        let actual_dur = n as f64 / rate;
        match seg.midi {
            Some(midi) => {
                let freq = midi_to_hz(midi as f32, 440.0) as f64;
                samples.extend_from_slice(&gen_saw(freq, n, rate));
                expected.push((midi, cursor_sec, cursor_sec + actual_dur));
            }
            None => samples.resize(samples.len() + n, 0.0),
        }
        cursor_sec += actual_dur;
    }
    // Trailing silence so the last note closes naturally through the release hang.
    samples.resize(samples.len() + (0.15 * rate).round() as usize, 0.0);
    (samples, expected)
}

fn run_pipeline_case(sample_rate: f32, block_size: usize) {
    let (audio, expected) = build_script_audio(sample_rate);
    let mut detector = PitchDetector::new();
    detector.prepare(sample_rate);
    let mut tracker = NoteTracker::new(sample_rate, TrackerConfig::default());
    let mut history = NoteHistory::new(512, 60.0);

    for chunk in audio.chunks(block_size) {
        detector.push_samples(chunk, |est| {
            tracker.process(&est, &mut history);
        });
    }
    tracker.finish(&mut history);

    let events = history.events();
    assert_eq!(
        events.len(),
        expected.len(),
        "rate={sample_rate} block={block_size}: expected {} events, got {}: {events:#?}",
        expected.len(),
        events.len()
    );

    let mut errs = Vec::new();
    for (idx, (ev, &(exp_midi, exp_start, exp_end))) in events.iter().zip(&expected).enumerate() {
        let start_tol = if midi_to_hz(exp_midi as f32, 440.0) < 75.0 {
            0.100
        } else {
            0.060
        };
        let start_err = ev.start_sec - exp_start;
        let end_err = ev.end_sec - exp_end;
        if ev.midi != exp_midi
            || start_err.abs() > start_tol
            || end_err.abs() > 0.100
            || ev.is_active
        {
            errs.push(format!(
                "note #{idx} midi={} (exp {exp_midi}) start={:.4} (exp {exp_start:.4}, err={:+.4}s, tol={start_tol:.3}s) end={:.4} (exp {exp_end:.4}, err={:+.4}s) active={}",
                ev.midi, ev.start_sec, start_err, ev.end_sec, end_err, ev.is_active
            ));
        }
    }
    assert!(
        errs.is_empty(),
        "rate={sample_rate} block={block_size} mismatches:\n{}",
        errs.join("\n")
    );
}

#[test]
fn scripted_melody_e2e_44k1_and_48k_block_64_and_512() {
    for &rate in &[44_100.0f32, 48_000.0f32] {
        for &block in &[64usize, 512usize] {
            run_pipeline_case(rate, block);
        }
    }
}

const POLY_SR: f32 = 48_000.0;
const POLY_HOP: u64 = 256;

fn poly_frame(ts: u64, midis: &[u8]) -> PitchFrame {
    poly_frame_with(ts, &midis.iter().map(|&m| (m, 0.9)).collect::<Vec<_>>())
}

fn poly_frame_with(ts: u64, voices: &[(u8, f32)]) -> PitchFrame {
    let mut frame = PitchFrame {
        timestamp_samples: ts,
        rms_db: -20.0,
        voice_count: voices.len() as u8,
        ..PitchFrame::default()
    };
    for (i, &(midi, confidence)) in voices.iter().enumerate() {
        frame.voices[i] = PitchVoice {
            frequency_hz: midi_to_hz(midi as f32, 440.0),
            confidence,
        };
    }
    frame
}

fn poly_config(max_voices: u8) -> TrackerConfig {
    TrackerConfig {
        max_voices,
        ..TrackerConfig::default()
    }
}

/// Feeds `ms` of frames carrying `midis`; returns the next timestamp.
fn feed_poly(
    tracker: &mut NoteTracker,
    history: &mut NoteHistory,
    midis: &[u8],
    ms: f64,
    start_ts: u64,
) -> u64 {
    let n = ((ms / 1000.0) * POLY_SR as f64 / POLY_HOP as f64)
        .round()
        .max(1.0) as usize;
    let mut ts = start_ts;
    for _ in 0..n {
        tracker.process_frame(&poly_frame(ts, midis), history);
        ts += POLY_HOP;
    }
    ts
}

fn active_midis(tracker: &NoteTracker) -> Vec<u8> {
    tracker.active_notes().iter().map(|n| n.midi).collect()
}

#[test]
fn poly_tracker_simultaneous_triad() {
    let mut tracker = NoteTracker::new(POLY_SR, poly_config(4));
    let mut history = NoteHistory::new(512, 60.0);

    let ts = feed_poly(&mut tracker, &mut history, &[60, 64, 67], 100.0, 0);
    assert_eq!(active_midis(&tracker), vec![60, 64, 67]);
    let ids_before: Vec<(u8, u64)> = history.events().iter().map(|e| (e.midi, e.id)).collect();

    feed_poly(&mut tracker, &mut history, &[60, 67], 100.0, ts);

    assert_eq!(active_midis(&tracker), vec![60, 67]);
    let evs = history.events();
    assert_eq!(evs.len(), 3, "C4/G4 must not re-trigger");
    assert!(!evs.iter().find(|e| e.midi == 64).unwrap().is_active);
    for (midi, id) in ids_before.into_iter().filter(|(m, _)| *m != 64) {
        let ev = evs.iter().find(|e| e.midi == midi).unwrap();
        assert_eq!(ev.id, id, "midi {midi} changed id");
        assert!(ev.is_active, "midi {midi} closed with the triad");
    }
}

#[test]
fn poly_tracker_independent_release_hang() {
    let mut tracker = NoteTracker::new(POLY_SR, poly_config(4));
    let mut history = NoteHistory::new(512, 60.0);

    let ts = feed_poly(&mut tracker, &mut history, &[60, 67], 100.0, 0);
    let c4_id = history.events().iter().find(|e| e.midi == 60).unwrap().id;

    let ts = feed_poly(&mut tracker, &mut history, &[60], 50.0, ts);
    assert_eq!(
        active_midis(&tracker),
        vec![60, 67],
        "G4 must survive its 60 ms release hang"
    );

    feed_poly(&mut tracker, &mut history, &[60], 20.0, ts);
    assert_eq!(active_midis(&tracker), vec![60]);
    let evs = history.events();
    assert_eq!(evs.len(), 2);
    let c4 = evs.iter().find(|e| e.midi == 60).unwrap();
    assert_eq!(c4.id, c4_id);
    assert!(c4.is_active);
    assert!(!evs.iter().find(|e| e.midi == 67).unwrap().is_active);
}

#[test]
fn poly_tracker_shrinking_max_voices_closes_excess() {
    let mut tracker = NoteTracker::new(POLY_SR, poly_config(4));
    let mut history = NoteHistory::new(512, 60.0);

    let ts = feed_poly(&mut tracker, &mut history, &[60, 64, 67], 100.0, 0);
    assert_eq!(tracker.active_notes().len(), 3);

    tracker.set_config(poly_config(1));
    tracker.process_frame(&poly_frame(ts, &[60, 64, 67]), &mut history);

    assert_eq!(tracker.active_notes().len(), 1);
    let evs = history.events();
    assert_eq!(evs.iter().filter(|e| e.is_active).count(), 1);
    assert_eq!(evs.iter().filter(|e| !e.is_active).count(), 2);
}

#[test]
fn poly_tracker_duplicate_midi_keeps_higher_confidence() {
    let cfg = TrackerConfig {
        min_note_duration_ms: 0.0,
        max_voices: 2,
        ..TrackerConfig::default()
    };
    let mut tracker = NoteTracker::new(POLY_SR, cfg);
    let mut history = NoteHistory::new(512, 60.0);

    tracker.process_frame(&poly_frame_with(0, &[(60, 0.7), (60, 0.95)]), &mut history);

    let evs = history.events();
    assert_eq!(evs.len(), 1);
    assert_eq!(evs[0].midi, 60);
    assert!(
        (evs[0].confidence - 0.95).abs() < 1e-6,
        "got confidence {}",
        evs[0].confidence
    );
}

#[test]
fn poly_tracker_evicts_least_confident_voice() {
    let mut tracker = NoteTracker::new(POLY_SR, poly_config(3));
    let mut history = NoteHistory::new(512, 60.0);

    let voices = [(60, 0.6), (64, 0.95), (67, 0.8)];
    let mut ts = 0u64;
    for _ in 0..19 {
        tracker.process_frame(&poly_frame_with(ts, &voices), &mut history);
        ts += POLY_HOP;
    }
    assert_eq!(active_midis(&tracker), vec![60, 64, 67]);

    tracker.set_config(poly_config(2));
    tracker.process_frame(&poly_frame(ts, &[]), &mut history);

    assert_eq!(active_midis(&tracker), vec![64, 67]);
    let evs = history.events();
    let c4 = evs.iter().find(|e| e.midi == 60).unwrap();
    assert!(!c4.is_active, "least confident voice must be closed");
    assert!(evs.iter().filter(|e| e.is_active).count() == 2);
}

#[test]
fn poly_tracker_nan_confidence_and_zero_min_duration_do_not_panic() {
    let cfg = TrackerConfig {
        min_note_duration_ms: 0.0,
        max_voices: 2,
        ..TrackerConfig::default()
    };
    let mut tracker = NoteTracker::new(POLY_SR, cfg);
    let mut history = NoteHistory::new(512, 60.0);

    tracker.process_frame(
        &poly_frame_with(0, &[(60, f32::NAN), (64, 0.9)]),
        &mut history,
    );
    tracker.process_frame(
        &poly_frame_with(POLY_HOP, &[(60, f32::NAN), (64, 0.9)]),
        &mut history,
    );

    assert_eq!(active_midis(&tracker), vec![64]);
}

#[test]
fn poly_audio_triad_end_to_end() {
    let audio = chord(&[261.63, 329.63, 392.00], 1.0, POLY_SR);
    let mut detector = PitchDetector::new();
    detector.prepare(POLY_SR);
    detector.set_max_voices(4);
    let cfg = TrackerConfig {
        min_confidence: 0.5,
        max_voices: 4,
        ..TrackerConfig::default()
    };
    let mut tracker = NoteTracker::new(POLY_SR, cfg);
    let mut history = NoteHistory::new(512, 60.0);

    for chunk in audio.chunks(256) {
        detector.push_samples_poly(chunk, |frame| {
            tracker.process_frame(&frame, &mut history);
        });
    }
    tracker.finish(&mut history);

    let mut midis: Vec<u8> = history.events().iter().map(|e| e.midi).collect();
    midis.sort_unstable();
    assert_eq!(midis, vec![60, 64, 67]);
}
