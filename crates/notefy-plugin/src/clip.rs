//! Audio clip decoding and offline analysis, plus SMF file writing.
//!
//! Everything here runs on the UI/editor thread; `symphonia`/`rfd` stay out of
//! `notefy-dsp` and `notefy-ui`.

use notefy_dsp::pitch::PitchDetector;
use notefy_dsp::tracker::{NoteTracker, TrackerConfig};
use notefy_dsp::{history::NoteHistory, NoteEvent};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

/// Samples fed to the detector per offline analysis step.
const ANALYSIS_CHUNK: usize = 1024;

#[derive(Debug, Clone)]
pub struct LoadedClip {
    pub name: String,
    pub sample_rate: f32,
    pub samples: Vec<f32>, // mono downmix
}

pub struct AnalyzedClip {
    pub clip: LoadedClip,
    pub events: Vec<NoteEvent>,
    pub duration_sec: f64,
}

/// Decode `path` (or the raw `bytes` of a dropped file) to mono `f32`.
///
/// A path is preferred so dropped files are not copied through memory.
pub fn decode_audio(
    name: String,
    path: Option<&Path>,
    bytes: Option<&[u8]>,
) -> Result<LoadedClip, String> {
    let mut hint = Hint::new();
    if let Some(ext) = path.and_then(Path::extension).and_then(|ext| ext.to_str()) {
        hint.with_extension(ext);
    }

    let source: Box<dyn MediaSource> = match (path, bytes) {
        (Some(path), _) => Box::new(std::fs::File::open(path).map_err(|e| e.to_string())?),
        (None, Some(bytes)) => Box::new(Cursor::new(bytes.to_vec())),
        (None, None) => return Err("no audio data".to_owned()),
    };
    let stream = MediaSourceStream::new(source, Default::default());

    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            stream,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| e.to_string())?;
    let mut format = probed.format;
    let track = format.default_track().ok_or("no audio track")?;
    let track_id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| e.to_string())?;

    let mut sample_rate = 0u32;
    let mut samples = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(SymphoniaError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                break;
            }
            Err(e) => return Err(e.to_string()),
        };
        if packet.track_id() != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(decoded) => {
                let spec = *decoded.spec();
                let channels = spec.channels.count();
                if channels == 0 {
                    return Err("audio track has no channels".to_owned());
                }
                if sample_rate == 0 {
                    sample_rate = spec.rate;
                }
                let mut buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
                buf.copy_interleaved_ref(decoded);
                samples.extend(
                    buf.samples()
                        .chunks_exact(channels)
                        .map(|frame| frame.iter().sum::<f32>() / channels as f32),
                );
            }
            // A single bad packet should not throw away the rest of the clip.
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(e) => return Err(e.to_string()),
        }
    }

    if sample_rate == 0 {
        return Err("unknown sample rate".to_owned());
    }
    if samples.is_empty() {
        return Err("no audio samples decoded".to_owned());
    }
    Ok(LoadedClip {
        name,
        sample_rate: sample_rate as f32,
        samples,
    })
}

/// Run the detector + tracker over the whole clip, then close the last note.
pub fn analyze_clip(clip: LoadedClip, config: TrackerConfig, noise_gate_db: f32) -> AnalyzedClip {
    let mut detector = PitchDetector::new();
    detector.prepare(clip.sample_rate);
    detector.set_noise_gate_db(noise_gate_db);
    detector.set_max_voices(config.max_voices);
    let mut tracker = NoteTracker::new(clip.sample_rate, config);
    let mut history = NoteHistory::new_permanent();

    for chunk in clip.samples.chunks(ANALYSIS_CHUNK) {
        detector.push_samples_poly(chunk, |frame| tracker.process_frame(&frame, &mut history));
    }
    tracker.finish(&mut history);

    let duration_sec = clip.samples.len() as f64 / clip.sample_rate as f64;
    AnalyzedClip {
        clip,
        events: history.events().to_vec(),
        duration_sec,
    }
}

/// Decode + analyze an audio file selected in the `Open` dialog.
pub fn analyze_audio_file(
    name: String,
    path: &Path,
    config: TrackerConfig,
    noise_gate_db: f32,
) -> Result<AnalyzedClip, String> {
    decode_audio(name, Some(path), None).map(|clip| analyze_clip(clip, config, noise_gate_db))
}

/// Emit a progressive UI snapshot every N analysis chunks (~16 * 1024 = 16,384 samples ≈ 0.34 s @ 48 kHz).
const PROGRESS_EMIT_CHUNKS: usize = 16;

/// Input payload for background clip analysis.
#[derive(Debug, Clone)]
pub enum ClipSource {
    Path(PathBuf),
    Bytes(Arc<[u8]>),
}

/// Incremental status sent from the background analyzer thread to the UI thread.
pub enum ClipJobUpdate {
    /// Decoding has started (progress = 0.0).
    Decoding,
    /// Chunked note-tracking progress with a full snapshot of events discovered so far.
    Progress {
        /// Fraction in `[0.0, 1.0]`.
        progress: f32,
        /// Chronological events discovered so far (may include currently active notes).
        events: Vec<NoteEvent>,
        /// Audio time analyzed so far (seconds).
        analyzed_sec: f64,
        /// Total clip duration (seconds).
        duration_sec: f64,
    },
    /// Analysis completed; all notes closed (`tracker.finish`).
    Finished(AnalyzedClip),
    /// Decoding failed with a human-readable error.
    Failed(String),
}

/// Handle to an in-flight background decode + analysis job.
pub struct ClipAnalysisJob {
    name: String,
    rx: Receiver<ClipJobUpdate>,
    cancel: Arc<AtomicBool>,
}

impl ClipAnalysisJob {
    /// Spawn a background thread to decode `source` and stream note analysis updates.
    /// `on_update` is invoked after every pushed message (e.g. `ctx.request_repaint()`).
    pub fn spawn(
        name: String,
        source: ClipSource,
        config: TrackerConfig,
        noise_gate_db: f32,
        on_update: Box<dyn Fn() + Send + 'static>,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_name = name.clone();
        let worker_cancel = Arc::clone(&cancel);
        std::thread::spawn(move || {
            run_job(
                worker_name,
                source,
                config,
                noise_gate_db,
                tx,
                &worker_cancel,
                &*on_update,
            );
        });
        Self { name, rx, cancel }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Non-blocking poll for the next update from the worker thread.
    pub fn try_recv(&self) -> Result<ClipJobUpdate, TryRecvError> {
        self.rx.try_recv()
    }

    /// Request early termination at the next chunk boundary.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
    }
}

impl Drop for ClipAnalysisJob {
    fn drop(&mut self) {
        self.cancel();
    }
}

fn run_job(
    name: String,
    source: ClipSource,
    config: TrackerConfig,
    noise_gate_db: f32,
    tx: Sender<ClipJobUpdate>,
    cancel: &AtomicBool,
    on_update: &dyn Fn(),
) {
    let send = |update: ClipJobUpdate| {
        if tx.send(update).is_err() {
            return false;
        }
        on_update();
        true
    };

    if !send(ClipJobUpdate::Decoding) || cancel.load(Ordering::Acquire) {
        return;
    }

    let clip = match source {
        ClipSource::Path(path) => decode_audio(name, Some(&path), None),
        ClipSource::Bytes(bytes) => decode_audio(name, None, Some(&bytes)),
    };
    let clip = match clip {
        Ok(clip) => clip,
        Err(msg) => {
            send(ClipJobUpdate::Failed(msg));
            return;
        }
    };
    if cancel.load(Ordering::Acquire) {
        return;
    }

    let total_samples = clip.samples.len().max(1);
    let duration_sec = clip.samples.len() as f64 / clip.sample_rate as f64;
    let mut detector = PitchDetector::new();
    detector.prepare(clip.sample_rate);
    detector.set_noise_gate_db(noise_gate_db);
    detector.set_max_voices(config.max_voices);
    let mut tracker = NoteTracker::new(clip.sample_rate, config);
    let mut history = NoteHistory::new_permanent();

    for (chunk_idx, chunk) in clip.samples.chunks(ANALYSIS_CHUNK).enumerate() {
        if cancel.load(Ordering::Acquire) {
            return;
        }
        detector.push_samples_poly(chunk, |frame| tracker.process_frame(&frame, &mut history));

        let processed = ((chunk_idx + 1) * ANALYSIS_CHUNK).min(total_samples);
        if (chunk_idx + 1) % PROGRESS_EMIT_CHUNKS == 0 || processed == total_samples {
            let update = ClipJobUpdate::Progress {
                progress: (processed as f32 / total_samples as f32).clamp(0.0, 1.0),
                events: history.events().to_vec(),
                analyzed_sec: processed as f64 / clip.sample_rate as f64,
                duration_sec,
            };
            if !send(update) {
                return;
            }
        }
    }

    if cancel.load(Ordering::Acquire) {
        return;
    }
    tracker.finish(&mut history);
    send(ClipJobUpdate::Finished(AnalyzedClip {
        clip,
        events: history.events().to_vec(),
        duration_sec,
    }));
}

/// Write `events` as an SMF Format 0 file (UI thread only).
pub fn export_midi_to_path(
    path: &Path,
    events: &[NoteEvent],
    tempo_bpm: f64,
) -> Result<(), String> {
    let bytes = notefy_dsp::midi::events_to_midi_bytes(events, tempo_bpm);
    std::fs::write(path, bytes).map_err(|e| e.to_string())
}

/// Copy `events` to the clipboard as a Standard MIDI File, so a DAW can paste it.
#[cfg(windows)]
pub fn copy_midi_to_clipboard(events: &[NoteEvent], tempo_bpm: f64) -> Result<(), String> {
    win_clipboard::set_midi(&notefy_dsp::midi::events_to_midi_bytes(events, tempo_bpm))
}

/// MIDI clipboard support is Windows-only (the registered `Standard MIDI File` format).
#[cfg(not(windows))]
pub fn copy_midi_to_clipboard(_events: &[NoteEvent], _tempo_bpm: f64) -> Result<(), String> {
    Err("MIDI clipboard is only supported on Windows".to_owned())
}

/// Raw SMF bytes in the clipboard format DAWs read for "paste from MIDI clipboard".
#[cfg(windows)]
mod win_clipboard {
    use std::ffi::c_void;
    use std::ptr;

    const GMEM_MOVEABLE: u32 = 0x0002;

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClipboardFormatW(name: *const u16) -> u32;
        fn OpenClipboard(owner: *mut c_void) -> i32;
        fn EmptyClipboard() -> i32;
        fn SetClipboardData(format: u32, mem: *mut c_void) -> *mut c_void;
        fn CloseClipboard() -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
        fn GlobalLock(mem: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(mem: *mut c_void) -> i32;
        fn GlobalFree(mem: *mut c_void) -> *mut c_void;
    }

    #[cfg(test)]
    #[link(name = "user32")]
    extern "system" {
        fn GetClipboardData(format: u32) -> *mut c_void;
    }

    #[cfg(test)]
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalSize(mem: *mut c_void) -> usize;
    }

    fn midi_clipboard_format() -> u32 {
        let name: Vec<u16> = "Standard MIDI File\0".encode_utf16().collect();
        unsafe { RegisterClipboardFormatW(name.as_ptr()) }
    }

    pub(super) fn set_midi(bytes: &[u8]) -> Result<(), String> {
        let format = midi_clipboard_format();
        if format == 0 {
            return Err("could not register the Standard MIDI File clipboard format".to_owned());
        }

        let mem = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len()) };
        if mem.is_null() {
            return Err("could not allocate the MIDI clipboard buffer".to_owned());
        }
        unsafe {
            let dst = GlobalLock(mem);
            if dst.is_null() {
                GlobalFree(mem);
                return Err("could not lock the MIDI clipboard buffer".to_owned());
            }
            ptr::copy_nonoverlapping(bytes.as_ptr(), dst.cast::<u8>(), bytes.len());
            GlobalUnlock(mem);
        }

        if unsafe { OpenClipboard(ptr::null_mut()) } == 0 {
            unsafe { GlobalFree(mem) };
            return Err("could not open the clipboard".to_owned());
        }
        // The clipboard must be closed on every path; the system owns `mem` on success.
        let copied = unsafe {
            let copied = EmptyClipboard() != 0 && !SetClipboardData(format, mem).is_null();
            if !copied {
                GlobalFree(mem);
            }
            CloseClipboard();
            copied
        };
        if copied {
            Ok(())
        } else {
            Err("could not put the MIDI data on the clipboard".to_owned())
        }
    }

    #[cfg(test)]
    pub(super) fn get_midi() -> Result<Vec<u8>, String> {
        let format = midi_clipboard_format();
        if format == 0 {
            return Err("could not register the Standard MIDI File clipboard format".to_owned());
        }
        if unsafe { OpenClipboard(ptr::null_mut()) } == 0 {
            return Err("could not open the clipboard".to_owned());
        }
        let bytes = unsafe {
            let mem = GetClipboardData(format);
            let mut bytes = Vec::new();
            if !mem.is_null() {
                let src = GlobalLock(mem);
                if !src.is_null() {
                    bytes.extend_from_slice(std::slice::from_raw_parts(
                        src.cast::<u8>(),
                        GlobalSize(mem),
                    ));
                    GlobalUnlock(mem);
                }
            }
            CloseClipboard();
            bytes
        };
        if bytes.is_empty() {
            Err("clipboard has no Standard MIDI File data".to_owned())
        } else {
            Ok(bytes)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: u32 = 48_000;

    /// A `duration_sec` 440 Hz mono 16-bit WAV in memory.
    fn a4_wav_bytes(duration_sec: f32) -> Vec<u8> {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: SR,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut cursor = Cursor::new(Vec::new());
        let mut writer = hound::WavWriter::new(&mut cursor, spec).unwrap();
        let n = (SR as f32 * duration_sec) as usize;
        for i in 0..n {
            let sample = 0.5 * (std::f32::consts::TAU * 440.0 * i as f32 / SR as f32).sin();
            writer
                .write_sample((sample * i16::MAX as f32) as i16)
                .unwrap();
        }
        writer.finalize().unwrap();
        cursor.into_inner()
    }

    #[test]
    fn decode_and_analyze_synthetic_wav_detects_a4() {
        let bytes = a4_wav_bytes(1.0);
        let clip = decode_audio("a4.wav".to_owned(), None, Some(&bytes)).unwrap();
        assert_eq!(clip.sample_rate, SR as f32);
        assert_eq!(clip.samples.len(), SR as usize);

        let analyzed = analyze_clip(clip, TrackerConfig::default(), -50.0);
        assert!(
            (analyzed.duration_sec - 1.0).abs() < 0.01,
            "duration {}",
            analyzed.duration_sec
        );
        assert_eq!(analyzed.events.len(), 1, "{:?}", analyzed.events);
        assert_eq!(analyzed.events[0].midi, 69);
        assert!(!analyzed.events[0].is_active);
    }

    #[test]
    fn clip_analyze_poly_chord() {
        use notefy_dsp::midi_to_hz;

        let sample_rate = SR as f32;
        let midis = [60u8, 64, 67];
        let samples: Vec<f32> = (0..SR as usize)
            .map(|i| {
                let t = i as f32 / sample_rate;
                midis
                    .iter()
                    .map(|&midi| {
                        0.2 * (std::f32::consts::TAU * midi_to_hz(midi as f32, 440.0) * t).sin()
                    })
                    .sum::<f32>()
            })
            .collect();

        let clip = LoadedClip {
            name: "chord.wav".to_owned(),
            sample_rate,
            samples,
        };
        let config = TrackerConfig {
            max_voices: 4,
            ..TrackerConfig::default()
        };
        let analyzed = analyze_clip(clip, config, -50.0);

        let mut chord: Vec<u8> = analyzed
            .events
            .iter()
            .map(|ev| ev.midi)
            .filter(|midi| midis.contains(midi))
            .collect();
        chord.sort_unstable();
        chord.dedup();
        assert_eq!(chord, midis, "{:?}", analyzed.events);

        // The tracked chord tones overlap on the timeline.
        let first_end = analyzed
            .events
            .iter()
            .find(|ev| ev.midi == midis[0])
            .map(|ev| ev.end_sec);
        let second_start = analyzed
            .events
            .iter()
            .find(|ev| ev.midi == midis[1])
            .map(|ev| ev.start_sec);
        assert!(first_end > second_start, "{:?}", analyzed.events);
    }

    #[test]
    fn corrupt_audio_bytes_returns_err_without_panic() {
        assert!(decode_audio("bad.wav".to_owned(), None, Some(b"definitely not audio")).is_err());
        assert!(decode_audio("nothing.wav".to_owned(), None, None).is_err());
    }

    #[test]
    fn streaming_job_emits_progress_and_finished_for_wav() {
        let bytes = a4_wav_bytes(2.0);
        let wakeups = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = Arc::clone(&wakeups);
        let job = ClipAnalysisJob::spawn(
            "a4.wav".to_owned(),
            ClipSource::Bytes(bytes.into()),
            TrackerConfig::default(),
            -50.0,
            Box::new(move || {
                counter.fetch_add(1, Ordering::Relaxed);
            }),
        );

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut updates = Vec::new();
        while std::time::Instant::now() < deadline {
            match job.try_recv() {
                Ok(update) => {
                    let last = matches!(
                        update,
                        ClipJobUpdate::Finished(_) | ClipJobUpdate::Failed(_)
                    );
                    updates.push(update);
                    if last {
                        break;
                    }
                }
                Err(TryRecvError::Empty) => {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                Err(TryRecvError::Disconnected) => break,
            }
        }

        assert!(matches!(updates.first(), Some(ClipJobUpdate::Decoding)));
        let progress: Vec<_> = updates
            .iter()
            .filter_map(|update| match update {
                ClipJobUpdate::Progress {
                    progress,
                    events,
                    analyzed_sec,
                    ..
                } => Some((*progress, events, *analyzed_sec)),
                _ => None,
            })
            .collect();
        assert!(progress.len() >= 2, "{} progress updates", progress.len());
        assert!(progress.windows(2).all(|w| w[0].0 <= w[1].0));
        assert!(progress
            .iter()
            .all(|(p, _, analyzed)| (0.0..=1.0).contains(p) && *analyzed >= 0.0));
        assert!(progress
            .iter()
            .any(|(_, events, _)| events.iter().any(|ev| ev.midi == 69)));

        match updates.last() {
            Some(ClipJobUpdate::Finished(analyzed)) => {
                assert_eq!(analyzed.events.len(), 1, "{:?}", analyzed.events);
                assert_eq!(analyzed.events[0].midi, 69);
                assert!(!analyzed.events[0].is_active);
                assert!((analyzed.duration_sec - 2.0).abs() < 0.02);
            }
            _ => panic!("expected Finished as the last update"),
        }
        assert!(wakeups.load(Ordering::Relaxed) >= 4);
    }

    #[test]
    fn streaming_job_emits_failed_on_corrupt_bytes() {
        let job = ClipAnalysisJob::spawn(
            "bad.wav".to_owned(),
            ClipSource::Bytes(Arc::from(&b"not audio"[..])),
            TrackerConfig::default(),
            -50.0,
            Box::new(|| {}),
        );

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            match job.try_recv() {
                Ok(ClipJobUpdate::Failed(msg)) => {
                    assert!(!msg.is_empty());
                    return;
                }
                Ok(_) => {}
                Err(TryRecvError::Empty) => {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                Err(TryRecvError::Disconnected) => break,
            }
        }
        panic!("expected a Failed update");
    }

    #[test]
    fn streaming_job_cancel_stops_before_finished() {
        let job = ClipAnalysisJob::spawn(
            "a4.wav".to_owned(),
            ClipSource::Bytes(a4_wav_bytes(10.0).into()),
            TrackerConfig::default(),
            -50.0,
            Box::new(|| {}),
        );
        job.cancel();
        assert!(job.cancel.load(Ordering::Acquire));

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            match job.try_recv() {
                Ok(ClipJobUpdate::Finished(_)) => panic!("finished after cancel"),
                Ok(_) => {}
                Err(TryRecvError::Empty) => {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                Err(TryRecvError::Disconnected) => return,
            }
        }
        panic!("worker thread did not exit after cancel");
    }

    #[test]
    fn export_midi_writes_valid_header_to_temp_file() {
        let events: Vec<NoteEvent> = [60u8, 64, 67]
            .into_iter()
            .enumerate()
            .map(|(i, midi)| NoteEvent {
                id: i as u64 + 1,
                midi,
                start_sec: i as f64 * 0.5,
                end_sec: i as f64 * 0.5 + 0.4,
                avg_cents: 0.0,
                confidence: 0.9,
                is_active: false,
            })
            .collect();
        let path = std::env::temp_dir().join(format!("notefy_export_{}.mid", std::process::id()));

        export_midi_to_path(&path, &events, 120.0).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);

        assert_eq!(&bytes[..4], b"MThd");
        let note_ons = bytes
            .windows(3)
            .filter(|w| w[0] == 0x90 && w[2] == 100)
            .count();
        let note_offs = bytes
            .windows(3)
            .filter(|w| w[0] == 0x80 && w[2] == 0)
            .count();
        assert_eq!(note_ons, 3, "expected 3 NoteOn messages");
        assert_eq!(note_offs, 3, "expected 3 NoteOff messages");
    }

    #[test]
    #[cfg(windows)]
    #[ignore = "writes the real OS clipboard"]
    fn copy_midi_puts_smf_bytes_on_the_clipboard() {
        let events = [NoteEvent {
            id: 1,
            midi: 69,
            start_sec: 0.0,
            end_sec: 0.5,
            avg_cents: 0.0,
            confidence: 0.9,
            is_active: false,
        }];

        copy_midi_to_clipboard(&events, 120.0).unwrap();

        let bytes = win_clipboard::get_midi().unwrap();
        assert_eq!(&bytes[..4], b"MThd");
        assert!(
            bytes.windows(3).any(|w| w == [0x90, 69, 100]),
            "clipboard SMF must contain the A4 NoteOn"
        );
    }
}
