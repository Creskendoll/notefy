//! Public-API pitch detector tests.

mod common;

use common::{cents_error, partials, pluck, saw, sine, white_noise};
use notefy_dsp::pitch::PitchDetector;
use notefy_dsp::PitchEstimate;

fn median(vals: &mut [f32]) -> f32 {
    assert!(!vals.is_empty());
    vals.sort_by(|a, b| a.total_cmp(b));
    let mid = vals.len() / 2;
    if vals.len() % 2 == 1 {
        vals[mid]
    } else {
        0.5 * (vals[mid - 1] + vals[mid])
    }
}

fn run_mono(sr: f32, samples: &[f32]) -> Vec<PitchEstimate> {
    let mut det = PitchDetector::new();
    det.prepare(sr);
    let mut out = Vec::new();
    det.push_samples(samples, |e| out.push(e));
    out
}

#[test]
fn range_sines_and_saws_44k1_48k_96k() {
    let freqs = [27.5, 82.41, 110.0, 440.0, 1046.5, 2093.0];
    let rates = [44_100.0f32, 48_000.0, 96_000.0];

    for &sr in &rates {
        for &f in &freqs {
            for (name, sig) in [
                ("sine", sine(f, 1.0, sr, 0.5)),
                ("saw", saw(f, 1.0, sr, 0.5)),
            ] {
                let ests = run_mono(sr, &sig);
                let tail_start = (0.5 * sr as f64) as u64;
                let mut tail_freqs: Vec<f32> = ests
                    .iter()
                    .filter(|e| e.timestamp_samples >= tail_start && e.is_voiced)
                    .map(|e| e.frequency_hz)
                    .collect();
                let mut tail_confs: Vec<f32> = ests
                    .iter()
                    .filter(|e| e.timestamp_samples >= tail_start && e.is_voiced)
                    .map(|e| e.confidence)
                    .collect();

                assert!(
                    !tail_freqs.is_empty(),
                    "{name} {f} Hz @ {sr} Hz produced no voiced tail frames"
                );
                let med_f = median(&mut tail_freqs);
                let med_c = median(&mut tail_confs);
                let err = cents_error(med_f, f);
                assert!(
                    err <= 5.0,
                    "{name} {f} Hz @ {sr} Hz: got {med_f:.2} Hz ({err:.2} cents)"
                );
                assert!(
                    med_c >= 0.7,
                    "{name} {f} Hz @ {sr} Hz: median confidence {med_c:.3} < 0.7"
                );
            }
        }

        // Stretch: C8 (4186.01 Hz) maps to the correct semitone (<= 50 cents).
        let c8 = 4186.01;
        let ests = run_mono(sr, &sine(c8, 0.5, sr, 0.5));
        let mut tail_freqs: Vec<f32> = ests
            .iter()
            .filter(|e| e.timestamp_samples >= (0.25 * sr as f64) as u64 && e.is_voiced)
            .map(|e| e.frequency_hz)
            .collect();
        assert!(!tail_freqs.is_empty(), "C8 @ {sr} Hz unvoiced");
        let med_f = median(&mut tail_freqs);
        let err = cents_error(med_f, c8);
        assert!(
            err < 50.0,
            "C8 @ {sr} Hz: got {med_f:.2} Hz ({err:.2} cents)"
        );
    }
}

#[test]
fn weak_fundamental_a1() {
    let sr = 48_000.0;
    let sig = partials(55.0, 1.0, sr, 0.6, &[0.2, 1.0, 0.8, 0.6, 0.4]);
    let ests = run_mono(sr, &sig);
    let mut tail_freqs: Vec<f32> = ests
        .iter()
        .filter(|e| e.timestamp_samples >= 24_000 && e.is_voiced)
        .map(|e| e.frequency_hz)
        .collect();
    assert!(!tail_freqs.is_empty());
    let med_f = median(&mut tail_freqs);
    let err = cents_error(med_f, 55.0);
    assert!(err <= 5.0, "weak A1 got {med_f:.2} Hz ({err:.2} cents)");
}

#[test]
fn pluck_e2_a4_no_octave_jump() {
    let sr = 48_000.0;
    for f in [82.41, 440.0] {
        let sig = pluck(f, 2.0, sr, 0.7);
        let ests = run_mono(sr, &sig);
        let t0 = (0.1 * sr as f64) as u64;
        let t1 = (1.1 * sr as f64) as u64;
        let sustained: Vec<&PitchEstimate> = ests
            .iter()
            .filter(|e| e.timestamp_samples >= t0 && e.timestamp_samples <= t1 && e.is_voiced)
            .collect();
        assert!(!sustained.is_empty(), "pluck {f} Hz had no voiced frames");
        for e in sustained {
            let err = cents_error(e.frequency_hz, f);
            assert!(
                err <= 100.0,
                "pluck {f} Hz at sample {}: got {:.2} Hz ({err:.1} cents)",
                e.timestamp_samples,
                e.frequency_hz
            );
        }
    }
}

#[test]
fn silence_then_tone_then_silence() {
    let sr = 48_000.0;
    // -20 dBFS RMS sine has peak amplitude = 10^(-20/20) * sqrt(2).
    let amp = 10.0_f64.powf(-20.0 / 20.0) * 2.0_f64.sqrt();
    let mut sig = vec![0.0f32; 48_000];
    sig.extend(sine(220.0, 1.0, sr, amp));
    sig.extend(vec![0.0f32; 48_000]);

    let ests = run_mono(sr, &sig);

    // First 1 s of pure silence.
    let lead_silence: Vec<_> = ests
        .iter()
        .filter(|e| e.timestamp_samples <= 48_000)
        .collect();
    assert!(!lead_silence.is_empty());
    for e in &lead_silence {
        assert!(!e.is_voiced);
        assert_eq!(e.rms_db, -120.0);
        assert_eq!(e.frequency_hz, 0.0);
        assert_eq!(e.confidence, 0.0);
    }

    // First voiced frame must appear <= 60 ms after tone starts at sample 48_000.
    let first_voiced = ests
        .iter()
        .find(|e| e.is_voiced)
        .expect("tone should produce voiced frames");
    let lag_ms = (first_voiced.timestamp_samples as f64 - 48_000.0) * 1000.0 / sr as f64;
    assert!(
        lag_ms <= 60.0,
        "first voiced frame took {lag_ms:.1} ms (> 60 ms)"
    );

    // Trailing silence after short window flushes (> 2.1 s).
    let tail_silence: Vec<_> = ests
        .iter()
        .filter(|e| e.timestamp_samples >= 100_800)
        .collect();
    assert!(!tail_silence.is_empty());
    for e in &tail_silence {
        assert!(!e.is_voiced);
        assert_eq!(e.rms_db, -120.0);
    }
}

#[test]
fn below_gate_then_lower_gate() {
    let sr = 48_000.0;
    let amp = 10.0_f64.powf(-60.0 / 20.0) * 2.0_f64.sqrt();
    let sig = sine(220.0, 1.0, sr, amp);

    let mut det = PitchDetector::new();
    det.prepare(sr);
    let mut ests = Vec::new();
    det.push_samples(&sig, |e| ests.push(e));
    assert!(!ests.is_empty());
    assert!(ests.iter().all(|e| !e.is_voiced));

    det.reset();
    det.set_noise_gate_db(-70.0);
    ests.clear();
    det.push_samples(&sig, |e| ests.push(e));
    assert!(ests.iter().any(|e| e.is_voiced));
}

#[test]
fn white_noise_mostly_unvoiced() {
    let sr = 48_000.0;
    let noise = white_noise(2.0, sr, -20.0);
    let ests = run_mono(sr, &noise);
    assert!(!ests.is_empty());
    let high_conf = ests
        .iter()
        .filter(|e| e.is_voiced && e.confidence >= 0.7)
        .count();
    let ratio = high_conf as f64 / ests.len() as f64;
    assert!(
        ratio < 0.05,
        "white noise false-voiced ratio {ratio:.4} >= 0.05"
    );
}

#[test]
fn block_size_independence() {
    let sr = 48_000.0;
    let mut sig = sine(82.41, 1.0, sr, 0.5);
    sig.extend(saw(440.0, 1.0, sr, 0.5));

    let reference = run_mono(sr, &sig);
    assert!(!reference.is_empty());

    for &block in &[0usize, 1, 64, 128, 256, 512, 1024, 4096] {
        let mut det = PitchDetector::new();
        det.prepare(sr);
        let mut got = Vec::new();
        if block == 0 {
            det.push_samples(&[], |e| got.push(e));
            assert!(got.is_empty());
            det.push_samples(&sig, |e| got.push(e));
        } else {
            for chunk in sig.chunks(block) {
                det.push_samples(chunk, |e| got.push(e));
            }
        }
        assert_eq!(got, reference, "mismatch for block size {block}");
    }
}

#[test]
fn timestamps_hop_aligned() {
    let sr = 48_000.0;
    let sig = sine(440.0, 1.0, sr, 0.5);
    assert_eq!(sig.len(), 48_000);
    let ests = run_mono(sr, &sig);
    assert!(!ests.is_empty());
    for (i, e) in ests.iter().enumerate() {
        assert_eq!(e.timestamp_samples % 256, 0);
        if i > 0 {
            assert_eq!(e.timestamp_samples - ests[i - 1].timestamp_samples, 256);
        }
    }
    let expected_last = (48_000 / 256) * 256;
    assert_eq!(ests.last().unwrap().timestamp_samples, expected_last);
}

#[test]
fn nan_and_empty_input_safe() {
    let mut det = PitchDetector::new();
    det.prepare(48_000.0);
    det.set_noise_gate_db(f32::NAN);

    let mut ests = Vec::new();
    det.push_samples(&[], |e| ests.push(e));
    assert!(ests.is_empty());

    let dirty = vec![f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.5, -0.5]
        .into_iter()
        .cycle()
        .take(10_000)
        .collect::<Vec<_>>();
    det.push_samples(&dirty, |e| ests.push(e));
    assert!(!ests.is_empty());
    for e in &ests {
        assert!(e.frequency_hz.is_finite());
        assert!(e.confidence.is_finite());
        assert!(e.rms_db.is_finite());
    }
}

#[test]
fn prepare_rejects_extreme_and_invalid_sample_rates() {
    let samples = vec![0.0f32; 16_384];

    for &sr in &[
        f32::MAX,
        1e9,
        500.0,
        0.0,
        -48_000.0,
        f32::NAN,
        f32::INFINITY,
    ] {
        let mut det = PitchDetector::new();
        det.prepare(sr);
        let mut frames = 0usize;
        det.push_samples_poly(&samples, |_| frames += 1);
        det.push_stereo_poly(&samples, &samples, |_| frames += 1);
        assert_eq!(frames, 0, "sample_rate {sr} must leave detector unprepared");
    }

    for &sr in &[44_100.0f32, 48_000.0, 96_000.0, 192_000.0] {
        let mut det = PitchDetector::new();
        det.prepare(sr);
        let mut frames = 0usize;
        det.push_samples_poly(&samples, |_| frames += 1);
        assert!(frames > 0, "sample_rate {sr} must be accepted");
    }
}

#[test]
fn push_before_prepare_is_noop() {
    let mut det = PitchDetector::new();
    let sig = sine(440.0, 0.2, 48_000.0, 0.5);
    let mut count = 0usize;
    det.push_samples(&sig, |_| count += 1);
    det.push_stereo(&sig, &sig, |_| count += 1);
    assert_eq!(count, 0);
    assert_eq!(det.samples_processed(), 0);
}

#[test]
fn stereo_downmix_matches_mono() {
    let sr = 48_000.0;
    let left = sine(330.0, 0.5, sr, 0.6);
    let right = sine(330.0, 0.5, sr, 0.2);
    let mono: Vec<f32> = left
        .iter()
        .zip(&right)
        .map(|(&l, &r)| (l + r) * 0.5)
        .collect();

    let ref_ests = run_mono(sr, &mono);

    let mut det = PitchDetector::new();
    det.prepare(sr);
    let mut stereo_ests = Vec::new();
    // Also pass a longer right slice to confirm min-length handling.
    let mut right_longer = right.clone();
    right_longer.extend_from_slice(&[0.1; 100]);
    det.push_stereo(&left, &right_longer, |e| stereo_ests.push(e));

    assert_eq!(stereo_ests, ref_ests);
    assert_eq!(det.samples_processed(), left.len() as u64);
}

#[test]
#[ignore]
fn perf_budget() {
    let sr = 48_000.0;
    let sig = sine(27.5, 10.0, sr, 0.5);
    let mut det = PitchDetector::new();
    det.prepare(sr);

    let start = std::time::Instant::now();
    let mut frames = 0u64;
    for chunk in sig.chunks(256) {
        det.push_samples(chunk, |_| frames += 1);
    }
    let elapsed = start.elapsed();
    let rt_factor = 10.0 / elapsed.as_secs_f64();
    eprintln!(
        "perf_budget: 10s A0 @ 48kHz ({frames} hops) took {:.4}s ({rt_factor:.1}x real-time)",
        elapsed.as_secs_f64()
    );
    assert!(
        elapsed.as_secs_f64() < 0.5,
        "perf_budget exceeded: {:.4}s >= 0.5s ({rt_factor:.1}x real-time)",
        elapsed.as_secs_f64()
    );
}

#[test]
fn wav_cli_round_trip() {
    use std::process::Command;

    let cargo = env!("CARGO");
    let tmp = std::env::temp_dir().join(format!("notefy_p1a_test_{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let wav1 = tmp.join("e2_1.wav");
    let wav2 = tmp.join("e2_2.wav");

    for wav in [&wav1, &wav2] {
        let status = Command::new(cargo)
            .args([
                "run",
                "--quiet",
                "-p",
                "notefy-dsp",
                "--example",
                "gen_test_wav",
                "--",
                "--kind",
                "pluck",
                "--freq",
                "82.41",
                "--dur",
                "2",
                "--rate",
                "48000",
                "--out",
                wav.to_str().unwrap(),
            ])
            .status()
            .expect("failed to run gen_test_wav");
        assert!(status.success(), "gen_test_wav failed");
    }

    // Determinism: generating twice produces byte-identical WAV files.
    let bytes1 = std::fs::read(&wav1).unwrap();
    let bytes2 = std::fs::read(&wav2).unwrap();
    assert_eq!(bytes1, bytes2, "gen_test_wav output is not deterministic");

    // Run analyze_wav and verify summary line.
    let out = Command::new(cargo)
        .args([
            "run",
            "--quiet",
            "-p",
            "notefy-dsp",
            "--example",
            "analyze_wav",
            "--",
            wav1.to_str().unwrap(),
        ])
        .output()
        .expect("failed to run analyze_wav");
    assert!(
        out.status.success(),
        "analyze_wav failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8(out.stdout).unwrap();
    let mut lines = stdout.lines();
    assert_eq!(
        lines.next(),
        Some("time_sec,freq_hz,confidence,rms_db,voiced")
    );
    let summary = stdout.lines().last().unwrap_or("");
    let freq_str = summary
        .split_whitespace()
        .find_map(|tok| tok.strip_prefix("median_freq_hz="))
        .expect("missing median_freq_hz in summary");
    let med_f: f32 = freq_str.parse().unwrap();
    let err = cents_error(med_f, 82.41);
    assert!(
        err <= 5.0,
        "analyze_wav E2 pluck median {med_f:.2} Hz ({err:.2} cents); summary='{summary}'"
    );

    // Unsupported/missing input must exit with code 2.
    let bad = Command::new(cargo)
        .args([
            "run",
            "--quiet",
            "-p",
            "notefy-dsp",
            "--example",
            "analyze_wav",
            "--",
            tmp.join("does_not_exist.wav").to_str().unwrap(),
        ])
        .output()
        .expect("failed to run analyze_wav on missing file");
    assert_eq!(bad.status.code(), Some(2));

    let _ = std::fs::remove_dir_all(&tmp);
}
