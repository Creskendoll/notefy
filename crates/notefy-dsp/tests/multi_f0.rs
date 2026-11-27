//! Polyphonic multi-F0 detection tests.

use notefy_dsp::pitch::PitchDetector;
use notefy_dsp::PitchFrame;
use std::f64::consts::PI;

const RATES: [f32; 2] = [44_100.0, 48_000.0];
const C4: f64 = 261.63;
const E4: f64 = 329.63;
const G4: f64 = 392.00;
const C5: f64 = 523.25;

fn harmonic_note(freq: f64, dur: f64, rate: f32, amp: f64) -> Vec<f32> {
    let weights = [1.0, 0.6, 0.4, 0.25, 0.15, 0.1, 0.08, 0.06];
    let sum: f64 = weights.iter().sum();
    let n = (dur * rate as f64).round() as usize;
    (0..n)
        .map(|i| {
            let phase = 2.0 * PI * freq / rate as f64 * i as f64;
            let s: f64 = weights
                .iter()
                .enumerate()
                .map(|(k, &w)| w * (phase * (k + 1) as f64).sin())
                .sum();
            (amp * s / sum) as f32
        })
        .collect()
}

fn chord(freqs: &[f64], dur: f64, rate: f32) -> Vec<f32> {
    let amp = 0.7 / freqs.len() as f64;
    let mut out = vec![0.0f32; (dur * rate as f64).round() as usize];
    for &f in freqs {
        for (dst, s) in out.iter_mut().zip(harmonic_note(f, dur, rate, amp)) {
            *dst = (*dst + s).clamp(-1.0, 1.0);
        }
    }
    out
}

fn run_poly(rate: f32, max_voices: u8, samples: &[f32]) -> Vec<PitchFrame> {
    let mut det = PitchDetector::new();
    det.prepare(rate);
    det.set_max_voices(max_voices);
    let mut frames = Vec::new();
    det.push_samples_poly(samples, |f| frames.push(f));
    frames
}

fn cents_error(measured: f32, expected: f64) -> f64 {
    (1200.0 * (measured as f64 / expected).log2()).abs()
}

fn has_note(frame: &PitchFrame, expected: f64) -> bool {
    frame
        .voices()
        .iter()
        .any(|v| cents_error(v.frequency_hz, expected) <= 25.0)
}

#[test]
fn mono_mode_preserves_mpm_accuracy() {
    for &rate in &RATES {
        let mut det = PitchDetector::new();
        det.prepare(rate);
        assert_eq!(det.max_voices(), 1);

        let sig = harmonic_note(440.0, 0.5, rate, 0.5);
        let mut frames = Vec::new();
        det.push_samples_poly(&sig, |f| frames.push(f));

        let tail_start = (0.25 * rate as f64) as u64;
        let voiced: Vec<&PitchFrame> = frames
            .iter()
            .filter(|f| f.timestamp_samples >= tail_start && f.voice_count > 0)
            .collect();
        assert!(
            !voiced.is_empty(),
            "440 Hz @ {rate} Hz produced no voiced frames"
        );
        for f in voiced {
            assert_eq!(f.voice_count, 1);
            assert!(
                (f.voices()[0].frequency_hz - 440.0).abs() <= 1.5,
                "440 Hz @ {rate} Hz: got {:.2} Hz",
                f.voices()[0].frequency_hz
            );
        }
    }
}

#[test]
fn detects_c_major_triad_c4_e4_g4() {
    let notes = [C4, E4, G4];
    for &rate in &RATES {
        let frames = run_poly(rate, 4, &chord(&notes, 0.5, rate));
        let tail_start = (0.25 * rate as f64) as u64;
        let mut checked = 0usize;
        for f in frames
            .iter()
            .filter(|f| f.timestamp_samples >= tail_start && f.voice_count > 0)
        {
            assert_eq!(
                f.voice_count, 3,
                "triad @ {rate} Hz: got {} voices at {}",
                f.voice_count, f.timestamp_samples
            );
            for &expected in &notes {
                let v = f
                    .voices()
                    .iter()
                    .find(|v| cents_error(v.frequency_hz, expected) <= 25.0)
                    .unwrap_or_else(|| {
                        panic!(
                            "triad @ {rate} Hz: missing {expected:.2} Hz in {:?}",
                            f.voices()
                        )
                    });
                assert!(
                    v.confidence >= 0.60,
                    "triad @ {rate} Hz: {expected:.2} Hz confidence {:.3} < 0.60",
                    v.confidence
                );
            }
            checked += 1;
        }
        assert!(
            checked > 0,
            "triad @ {rate} Hz produced no stabilized frames"
        );
    }
}

#[test]
fn detects_octave_and_fifth_dyads() {
    for &rate in &RATES {
        for dyad in [[C4, C5], [C4, G4]] {
            let frames = run_poly(rate, 4, &chord(&dyad, 0.5, rate));
            let tail_start = (0.25 * rate as f64) as u64;
            let stabilized: Vec<&PitchFrame> = frames
                .iter()
                .filter(|f| f.timestamp_samples >= tail_start && f.voice_count > 0)
                .collect();
            assert!(
                !stabilized.is_empty(),
                "dyad {dyad:?} @ {rate} Hz produced no stabilized frames"
            );
            let both = stabilized
                .iter()
                .filter(|f| dyad.iter().all(|&e| has_note(f, e)))
                .count();
            assert!(
                both * 10 >= stabilized.len() * 9,
                "dyad {dyad:?} @ {rate} Hz: both notes in {both}/{} stabilized frames",
                stabilized.len()
            );
        }
    }
}

#[test]
fn enforces_max_voices_cap() {
    for &rate in &RATES {
        let frames = run_poly(rate, 2, &chord(&[C4, E4, G4], 0.5, rate));
        assert!(frames.iter().any(|f| f.voice_count > 0));
        assert!(frames.iter().all(|f| f.voice_count <= 2));
    }
}

#[test]
fn silence_and_empty_slices_emit_no_voices() {
    let rate = 48_000.0;
    let mut det = PitchDetector::new();
    det.prepare(rate);
    det.set_max_voices(4);

    let mut calls = 0usize;
    det.push_samples_poly(&[], |_| calls += 1);
    det.push_stereo_poly(&[], &[], |_| calls += 1);
    assert_eq!(calls, 0);

    let silence = vec![0.0f32; (0.5 * rate as f64) as usize];
    let mut frames = Vec::new();
    det.push_samples_poly(&silence, |f| frames.push(f));
    assert!(!frames.is_empty());
    for f in &frames {
        assert_eq!(f.voice_count, 0);
        assert!(f.voices().is_empty());
        assert!(f.rms_db.is_finite());
    }

    let mut stereo_frames = Vec::new();
    det.push_stereo_poly(&silence, &silence, |f| stereo_frames.push(f));
    assert!(!stereo_frames.is_empty());
    assert!(stereo_frames.iter().all(|f| f.voice_count == 0));
}
