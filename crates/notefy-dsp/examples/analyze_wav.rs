//! CLI that runs `PitchDetector` over a WAV file and prints CSV estimates (default)
//! or stabilized note events (`--notes`).
//!
//! Usage:
//!   analyze_wav <file.wav> [--gate-db -50] [--max-voices 1] [--notes]

use notefy_dsp::history::NoteHistory;
use notefy_dsp::pitch::PitchDetector;
use notefy_dsp::tracker::{NoteTracker, TrackerConfig};
use notefy_dsp::{midi_to_label, PitchFrame, MAX_VOICES};
use std::io::{self, BufWriter, Write};
use std::process;

fn fail(msg: &str) -> ! {
    eprintln!("error: {msg}");
    process::exit(2);
}

fn read_wav_interleaved(path: &str) -> Result<(hound::WavSpec, Vec<f32>), String> {
    let mut reader =
        hound::WavReader::open(path).map_err(|e| format!("cannot open '{path}': {e}"))?;
    let spec = reader.spec();
    if spec.channels == 0 || spec.sample_rate == 0 {
        return Err(format!(
            "invalid WAV header: channels={}, sample_rate={}",
            spec.channels, spec.sample_rate
        ));
    }

    let samples: Vec<f32> = match (spec.sample_format, spec.bits_per_sample) {
        (hound::SampleFormat::Int, 16) => reader
            .samples::<i16>()
            .map(|r| r.map(|s| s as f32 / 32768.0))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("WAV decode error: {e}"))?,
        (hound::SampleFormat::Int, 24) => reader
            .samples::<i32>()
            .map(|r| r.map(|s| s as f32 / 8_388_608.0))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("WAV decode error: {e}"))?,
        (hound::SampleFormat::Float, 32) => reader
            .samples::<f32>()
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("WAV decode error: {e}"))?,
        (fmt, bits) => {
            return Err(format!(
                "unsupported WAV format: {fmt:?} {bits}-bit (supported: 16/24-bit int, 32-bit float)"
            ));
        }
    };
    Ok((spec, samples))
}

fn feed_detector(
    detector: &mut PitchDetector,
    interleaved: &[f32],
    channels: usize,
    mut on_frame: impl FnMut(PitchFrame),
) {
    const CHUNK_FRAMES: usize = 1024;
    match channels {
        1 => {
            for chunk in interleaved.chunks(CHUNK_FRAMES) {
                detector.push_samples_poly(chunk, &mut on_frame);
            }
        }
        2 => {
            let mut left = Vec::with_capacity(CHUNK_FRAMES);
            let mut right = Vec::with_capacity(CHUNK_FRAMES);
            for chunk in interleaved.chunks(CHUNK_FRAMES * 2) {
                left.clear();
                right.clear();
                for frame in chunk.as_chunks::<2>().0 {
                    left.push(frame[0]);
                    right.push(frame[1]);
                }
                detector.push_stereo_poly(&left, &right, &mut on_frame);
            }
        }
        ch => {
            let mut mono = Vec::with_capacity(CHUNK_FRAMES);
            let inv = 1.0 / ch as f32;
            for chunk in interleaved.chunks(CHUNK_FRAMES * ch) {
                mono.clear();
                for frame in chunk.chunks_exact(ch) {
                    let sum: f32 = frame.iter().copied().sum();
                    mono.push(sum * inv);
                }
                detector.push_samples_poly(&mono, &mut on_frame);
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut file_path: Option<String> = None;
    let mut gate_db = -50.0f32;
    let mut max_voices = 1u8;
    let mut notes_mode = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--gate-db" => {
                i += 1;
                let v = args
                    .get(i)
                    .unwrap_or_else(|| fail("missing value for --gate-db"));
                gate_db = v
                    .parse()
                    .unwrap_or_else(|_| fail(&format!("invalid --gate-db '{v}'")));
                if !gate_db.is_finite() {
                    fail("--gate-db must be finite");
                }
            }
            "--max-voices" => {
                i += 1;
                let v = args
                    .get(i)
                    .unwrap_or_else(|| fail("missing value for --max-voices"));
                let parsed: u8 = v
                    .parse()
                    .unwrap_or_else(|_| fail(&format!("invalid --max-voices '{v}'")));
                max_voices = parsed.clamp(1, MAX_VOICES as u8);
            }
            "--notes" => notes_mode = true,
            arg if arg.starts_with('-') => fail(&format!("unknown option '{arg}'")),
            arg => {
                if file_path.is_some() {
                    fail(&format!("unexpected extra argument '{arg}'"));
                }
                file_path = Some(arg.to_string());
            }
        }
        i += 1;
    }

    let path = file_path.unwrap_or_else(|| {
        fail("usage: analyze_wav <file.wav> [--gate-db -50] [--max-voices 1] [--notes]")
    });
    let (spec, interleaved) = read_wav_interleaved(&path).unwrap_or_else(|e| fail(&e));

    let sample_rate = spec.sample_rate as f32;
    let channels = spec.channels as usize;

    let mut detector = PitchDetector::new();
    detector.prepare(sample_rate);
    detector.set_noise_gate_db(gate_db);
    detector.set_max_voices(max_voices);

    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());

    if notes_mode {
        let config = TrackerConfig {
            max_voices,
            ..TrackerConfig::default()
        };
        let mut tracker = NoteTracker::new(sample_rate, config);
        let mut history = NoteHistory::new(usize::MAX, f64::INFINITY);

        feed_detector(&mut detector, &interleaved, channels, |frame| {
            tracker.process_frame(&frame, &mut history);
        });
        tracker.finish(&mut history);

        let _ = writeln!(out, "start_sec end_sec label cents confidence");
        let events = history.events();
        for ev in events {
            let label = midi_to_label(ev.midi, config.accidental_style);
            let _ = writeln!(
                out,
                "{:.4} {:.4} {} {:+.1} {:.2}",
                ev.start_sec, ev.end_sec, label, ev.avg_cents, ev.confidence
            );
        }
        let _ = writeln!(out, "count={}", events.len());
        let _ = out.flush();
        return;
    }

    if max_voices > 1 {
        let _ = writeln!(out, "time_sec,voice_count,freqs_hz,confidences,rms_db");
        let mut total_frames = 0u64;
        let mut voiced_frames = 0u64;
        feed_detector(&mut detector, &interleaved, channels, |frame| {
            total_frames += 1;
            let voices = frame.voices();
            if !voices.is_empty() {
                voiced_frames += 1;
            }
            let freqs = voices
                .iter()
                .map(|v| format!("{:.2}", v.frequency_hz))
                .collect::<Vec<_>>()
                .join(";");
            let confs = voices
                .iter()
                .map(|v| format!("{:.4}", v.confidence))
                .collect::<Vec<_>>()
                .join(";");
            let time_sec = frame.timestamp_samples as f64 / sample_rate as f64;
            let _ = writeln!(
                out,
                "{time_sec:.4},{},{freqs},{confs},{:.2}",
                frame.voice_count, frame.rms_db
            );
        });
        let _ = writeln!(
            out,
            "voiced_frames={voiced_frames} total_frames={total_frames}"
        );
        let _ = out.flush();
        return;
    }

    let _ = writeln!(out, "time_sec,freq_hz,confidence,rms_db,voiced");

    let mut total_frames = 0u64;
    let mut voiced_freqs: Vec<f32> = Vec::new();
    feed_detector(&mut detector, &interleaved, channels, |frame| {
        let est = frame.primary_estimate();
        total_frames += 1;
        if est.is_voiced {
            voiced_freqs.push(est.frequency_hz);
        }
        let time_sec = est.timestamp_samples as f64 / sample_rate as f64;
        let _ = writeln!(
            out,
            "{time_sec:.4},{:.2},{:.4},{:.2},{}",
            est.frequency_hz, est.confidence, est.rms_db, est.is_voiced
        );
    });

    let voiced_ratio = if total_frames > 0 {
        voiced_freqs.len() as f64 / total_frames as f64
    } else {
        0.0
    };
    let median_freq_hz = if voiced_freqs.is_empty() {
        0.0f32
    } else {
        voiced_freqs.sort_by(|a, b| a.total_cmp(b));
        let mid = voiced_freqs.len() / 2;
        if voiced_freqs.len() % 2 == 1 {
            voiced_freqs[mid]
        } else {
            0.5 * (voiced_freqs[mid - 1] + voiced_freqs[mid])
        }
    };

    let _ = writeln!(
        out,
        "median_freq_hz={median_freq_hz:.2} voiced_ratio={voiced_ratio:.4}"
    );
    let _ = out.flush();
}
