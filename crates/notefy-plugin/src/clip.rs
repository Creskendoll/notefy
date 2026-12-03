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
use symphonia::core::audio::{SampleBuffer, SignalSpec};
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

/// Samples fed to the detector per offline analysis step.
const ANALYSIS_CHUNK: usize = 1024;
/// Longest audio span decoded from a clip (600 s).
pub const MAX_CLIP_AUDIO_SEC: f64 = 600.0;

#[derive(Debug, Clone)]
pub struct LoadedClip {
    pub name: String,
    pub sample_rate: f32,
    pub samples: Vec<f32>, // mono downmix
}

pub struct AnalyzedClip {
    pub clip: Arc<LoadedClip>,
    pub events: Vec<NoteEvent>,
    pub duration_sec: f64,
}

/// Decode `path` (or the raw `bytes` of a dropped file) to mono `f32`.
///
/// A path is preferred so dropped files are not copied through memory.
/// `cancel` is polled once per packet so the caller can abort a long decode.
pub fn decode_audio(
    name: String,
    path: Option<&Path>,
    bytes: Option<&[u8]>,
    cancel: &AtomicBool,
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
    let mut buf: Option<SampleBuffer<f32>> = None;
    let mut buf_spec: Option<SignalSpec> = None;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".to_owned());
        }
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
                // Reuse one buffer; recreate only when the packet count or stream spec grows/changes.
                // `SampleBuffer::capacity` counts samples, `decoded.capacity` frames.
                if buf_spec != Some(spec)
                    || buf
                        .as_ref()
                        .is_none_or(|buf| buf.capacity() < decoded.capacity() * channels)
                {
                    buf = Some(SampleBuffer::<f32>::new(decoded.capacity() as u64, spec));
                    buf_spec = Some(spec);
                }
                let buf = buf.as_mut().unwrap();
                buf.copy_interleaved_ref(decoded);
                let max_samples = (f64::from(sample_rate) * MAX_CLIP_AUDIO_SEC) as usize;
                let remaining = max_samples.saturating_sub(samples.len());
                samples.extend(
                    buf.samples()
                        .chunks_exact(channels)
                        .take(remaining)
                        .map(|frame| {
                            let mono = frame.iter().sum::<f32>() / channels as f32;
                            if mono.is_finite() {
                                mono
                            } else {
                                0.0
                            }
                        }),
                );
                if samples.len() >= max_samples {
                    break;
                }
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

/// Emit a progressive UI snapshot every N analysis chunks (~16 * 1024 = 16,384 samples ≈ 0.34 s @ 48 kHz).
const PROGRESS_EMIT_CHUNKS: usize = 16;

/// Input payload for background clip analysis.
#[derive(Debug, Clone)]
pub enum ClipSource {
    Path(PathBuf),
    Bytes(Arc<[u8]>),
    MidiPath(PathBuf),
    MidiBytes(Arc<[u8]>),
    /// Already-decoded samples; re-analysis skips `decode_audio()`.
    Decoded(Arc<LoadedClip>),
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
    },
    /// Analysis completed; all notes closed (`tracker.finish`).
    Finished(AnalyzedClip),
    /// MIDI parsing completed on the worker thread.
    MidiFinished(Vec<NoteEvent>),
    /// Decoding failed with a human-readable error.
    Failed(String),
}

/// Handle to an in-flight background decode + analysis job.
pub struct ClipAnalysisJob {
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
        let worker_cancel = Arc::clone(&cancel);
        std::thread::spawn(move || {
            run_job(
                name,
                source,
                config,
                noise_gate_db,
                tx,
                &worker_cancel,
                &*on_update,
            );
        });
        Self { rx, cancel }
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

    let clip: Result<Arc<LoadedClip>, String> = match source {
        ClipSource::MidiPath(path) => {
            // Parsing is not interruptible mid-file; cancellation drops its result.
            let events = std::fs::read(path)
                .map_err(|err| err.to_string())
                .and_then(|bytes| notefy_dsp::midi::midi_bytes_to_events(&bytes));
            if cancel.load(Ordering::Acquire) {
                return;
            }
            match events {
                Ok(events) => {
                    send(ClipJobUpdate::MidiFinished(events));
                }
                Err(err) => {
                    send(ClipJobUpdate::Failed(err));
                }
            }
            return;
        }
        ClipSource::MidiBytes(bytes) => {
            // Parsing is not interruptible mid-file; cancellation drops its result.
            let events = notefy_dsp::midi::midi_bytes_to_events(&bytes);
            if cancel.load(Ordering::Acquire) {
                return;
            }
            match events {
                Ok(events) => {
                    send(ClipJobUpdate::MidiFinished(events));
                }
                Err(err) => {
                    send(ClipJobUpdate::Failed(err));
                }
            }
            return;
        }
        ClipSource::Path(path) => decode_audio(name, Some(&path), None, cancel).map(Arc::new),
        ClipSource::Bytes(bytes) => decode_audio(name, None, Some(&bytes), cancel).map(Arc::new),
        ClipSource::Decoded(clip) => Ok(clip),
    };
    let clip = match clip {
        Ok(clip) => clip,
        Err(msg) => {
            // A cancelled decode is a silent stop, not a user-facing failure.
            if cancel.load(Ordering::Acquire) {
                return;
            }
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
        // The final chunk reports through `Finished`, so never queue a full snapshot for it.
        if (chunk_idx + 1) % PROGRESS_EMIT_CHUNKS == 0 && processed < total_samples {
            let update = ClipJobUpdate::Progress {
                progress: (processed as f32 / total_samples as f32).clamp(0.0, 1.0),
                events: history.events().to_vec(),
                analyzed_sec: processed as f64 / clip.sample_rate as f64,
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

/// Mono 16-bit WAV bytes of `samples` at 48 kHz (test fixtures only).
#[cfg(test)]
pub(crate) fn mono_wav_bytes(samples: &[f32]) -> Vec<u8> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 48_000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut cursor = Cursor::new(Vec::new());
    let mut writer = hound::WavWriter::new(&mut cursor, spec).unwrap();
    for &sample in samples {
        writer
            .write_sample((sample * i16::MAX as f32) as i16)
            .unwrap();
    }
    writer.finalize().unwrap();
    cursor.into_inner()
}

/// A `duration_sec` 440 Hz mono 16-bit WAV in memory (test fixtures only).
#[cfg(test)]
pub(crate) fn a4_wav_bytes(duration_sec: f32) -> Vec<u8> {
    let rate = 48_000.0;
    let n = (rate * duration_sec) as usize;
    let samples: Vec<f32> = (0..n)
        .map(|i| 0.5 * (std::f32::consts::TAU * 440.0 * i as f32 / rate).sin())
        .collect();
    mono_wav_bytes(&samples)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: u32 = 48_000;

    /// Run the production worker over `bytes` and block until it finishes.
    fn analyze_bytes(bytes: Vec<u8>, config: TrackerConfig) -> AnalyzedClip {
        let job = ClipAnalysisJob::spawn(
            "t".to_owned(),
            ClipSource::Bytes(bytes.into()),
            config,
            -50.0,
            Box::new(|| {}),
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            match job
                .rx
                .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
            {
                Ok(ClipJobUpdate::Finished(analyzed)) => return analyzed,
                Ok(ClipJobUpdate::Failed(err)) => panic!("{err}"),
                Ok(_) => {}
                Err(err) => panic!("analysis worker: {err}"),
            }
        }
    }

    /// Re-analyze an already-decoded clip with the given gate and tracker settings.
    fn analyze_decoded(
        clip: Arc<LoadedClip>,
        config: TrackerConfig,
        noise_gate_db: f32,
    ) -> AnalyzedClip {
        let job = ClipAnalysisJob::spawn(
            "Recorded Audio".to_owned(),
            ClipSource::Decoded(clip),
            config,
            noise_gate_db,
            Box::new(|| {}),
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            match job
                .rx
                .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
            {
                Ok(ClipJobUpdate::Finished(analyzed)) => return analyzed,
                Ok(ClipJobUpdate::Failed(err)) => panic!("{err}"),
                Ok(_) => {}
                Err(err) => panic!("analysis worker: {err}"),
            }
        }
    }

    /// Drain every update until the worker reports `Finished`/`Failed`/disconnect.
    fn drain_updates(job: &ClipAnalysisJob) -> Vec<ClipJobUpdate> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut updates = Vec::new();
        loop {
            match job
                .rx
                .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
            {
                Ok(update) => {
                    let last = matches!(
                        update,
                        ClipJobUpdate::Finished(_)
                            | ClipJobUpdate::MidiFinished(_)
                            | ClipJobUpdate::Failed(_)
                    );
                    updates.push(update);
                    if last {
                        return updates;
                    }
                }
                Err(err) => panic!("analysis worker: {err}"),
            }
        }
    }

    #[test]
    fn decode_and_analyze_synthetic_wav_detects_a4() {
        let analyzed = analyze_bytes(a4_wav_bytes(1.0), TrackerConfig::default());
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
    fn decoded_clip_source_reanalyzes_without_disk_io() {
        let sample_rate = SR as f32;
        // Quiet 440 Hz tone (≈ -29 dBFS RMS) for 0.25 s, too short for a 1 s minimum note.
        let samples: Vec<f32> = (0..(sample_rate * 0.25) as usize)
            .map(|i| 0.05 * (std::f32::consts::TAU * 440.0 * i as f32 / sample_rate).sin())
            .collect();
        let clip = Arc::new(LoadedClip {
            name: "Recorded Audio".to_owned(),
            sample_rate,
            samples,
        });
        let original = clip.samples.clone();

        let baseline = analyze_decoded(
            Arc::clone(&clip),
            TrackerConfig {
                min_note_duration_ms: 10.0,
                ..TrackerConfig::default()
            },
            -80.0,
        );
        assert!(
            baseline.events.iter().any(|ev| ev.midi == 69),
            "{:?}",
            baseline.events
        );
        assert_eq!(
            baseline.clip.samples, original,
            "decoded samples must be reused"
        );
        assert!(
            Arc::ptr_eq(&clip, &baseline.clip),
            "re-analysis must share the decoded buffer, not clone it"
        );

        let gated = analyze_decoded(
            Arc::clone(&clip),
            TrackerConfig {
                min_note_duration_ms: 10.0,
                ..TrackerConfig::default()
            },
            -20.0,
        );
        assert!(
            gated.events.is_empty(),
            "higher noise gate must drop the quiet tone: {:?}",
            gated.events
        );
        assert!(Arc::ptr_eq(&clip, &gated.clip));

        let long_min_note = analyze_decoded(
            Arc::clone(&clip),
            TrackerConfig {
                min_note_duration_ms: 1000.0,
                ..TrackerConfig::default()
            },
            -80.0,
        );
        assert!(
            long_min_note.events.is_empty(),
            "longer minimum note must drop the short tone: {:?}",
            long_min_note.events
        );
        assert!(Arc::ptr_eq(&clip, &long_min_note.clip));

        assert_eq!(
            Arc::strong_count(&clip),
            4,
            "worker must release its own Arc"
        );
        assert_eq!(clip.samples, original, "source clip must stay untouched");
    }

    #[test]
    fn midi_bytes_are_parsed_by_clip_worker() {
        let event = NoteEvent {
            id: 1,
            midi: 69,
            start_sec: 0.0,
            end_sec: 0.5,
            avg_cents: 0.0,
            confidence: 1.0,
            is_active: false,
        };
        let bytes = notefy_dsp::midi::events_to_midi_bytes(&[event], 120.0);
        let job = ClipAnalysisJob::spawn(
            "test.mid".to_owned(),
            ClipSource::MidiBytes(bytes.into()),
            TrackerConfig::default(),
            -50.0,
            Box::new(|| {}),
        );
        let updates = drain_updates(&job);
        let Some(ClipJobUpdate::MidiFinished(events)) = updates.last() else {
            panic!("MIDI worker did not finish: {:?}", updates.len());
        };
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].midi, 69);
        assert_eq!(events[0].start_sec, 0.0);
        assert!((events[0].end_sec - 0.5).abs() < 0.001);
    }

    #[test]
    fn decode_stereo_wav_downmixes_to_mono() {
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: SR,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut cursor = Cursor::new(Vec::new());
        let mut writer = hound::WavWriter::new(&mut cursor, spec).unwrap();
        for i in 0..SR {
            let t = std::f32::consts::TAU * 440.0 * i as f32 / SR as f32;
            writer
                .write_sample(((0.8 * t.sin()) * i16::MAX as f32) as i16)
                .unwrap();
            writer.write_sample(0i16).unwrap();
        }
        writer.finalize().unwrap();

        let clip = decode_audio(
            "stereo.wav".to_owned(),
            None,
            Some(&cursor.into_inner()),
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(clip.samples.len(), SR as usize);
        // Left-only signal averages down to half amplitude, sample by sample.
        for (i, sample) in clip.samples.iter().enumerate().take(256) {
            let expected = 0.4 * (std::f32::consts::TAU * 440.0 * i as f32 / SR as f32).sin();
            assert!((sample - expected).abs() < 1e-3, "sample {i}: {sample}");
        }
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

        let config = TrackerConfig {
            max_voices: 4,
            ..TrackerConfig::default()
        };
        let analyzed = analyze_bytes(mono_wav_bytes(&samples), config);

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
        let cancel = AtomicBool::new(false);
        assert!(decode_audio(
            "bad.wav".to_owned(),
            None,
            Some(b"definitely not audio"),
            &cancel
        )
        .is_err());
        assert!(decode_audio("nothing.wav".to_owned(), None, None, &cancel).is_err());
    }

    #[test]
    fn decode_audio_respects_cancel_flag() {
        let cancel = AtomicBool::new(true);
        let result = decode_audio("a4.wav".to_owned(), None, Some(&a4_wav_bytes(1.0)), &cancel);
        assert!(result.is_err(), "cancelled decode must abort");
    }

    #[test]
    fn decode_audio_sanitizes_non_finite_samples() {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: SR,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut cursor = Cursor::new(Vec::new());
        let mut writer = hound::WavWriter::new(&mut cursor, spec).unwrap();
        for sample in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.5] {
            writer.write_sample(sample).unwrap();
        }
        writer.finalize().unwrap();

        let clip = decode_audio(
            "float.wav".to_owned(),
            None,
            Some(&cursor.into_inner()),
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(clip.samples.len(), 4);
        assert!(clip.samples.iter().all(|s| s.is_finite()));
        assert_eq!(clip.samples, [0.0, 0.0, 0.0, 0.5]);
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
    fn streaming_job_path_missing_file_fails() {
        let path =
            std::env::temp_dir().join(format!("notefy_missing_clip_{}.wav", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let job = ClipAnalysisJob::spawn(
            "missing.wav".to_owned(),
            ClipSource::Path(path),
            TrackerConfig::default(),
            -50.0,
            Box::new(|| {}),
        );

        match drain_updates(&job).pop() {
            Some(ClipJobUpdate::Failed(msg)) => assert!(!msg.is_empty()),
            other => panic!("expected Failed, got {}", update_name(&other)),
        }
    }

    #[test]
    fn streaming_job_drop_cancels_cleanly() {
        let worker = Arc::new(());
        let weak = Arc::downgrade(&worker);
        let job = ClipAnalysisJob::spawn(
            "a4.wav".to_owned(),
            ClipSource::Bytes(a4_wav_bytes(10.0).into()),
            TrackerConfig::default(),
            -50.0,
            Box::new(move || {
                let _ = &worker;
            }),
        );
        let cancel = Arc::clone(&job.cancel);
        assert!(!cancel.load(Ordering::Acquire));

        drop(job);
        assert!(
            cancel.load(Ordering::Acquire),
            "Drop must request cancellation"
        );

        // The worker is owned only by its thread; it must exit at the next chunk boundary.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while weak.strong_count() > 0 && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(weak.strong_count(), 0, "worker did not stop after Drop");
    }

    #[test]
    fn short_clip_finishes_without_progress() {
        // 0.05 s ≈ 3 chunks, under the 16-chunk progress interval.
        let job = ClipAnalysisJob::spawn(
            "short.wav".to_owned(),
            ClipSource::Bytes(a4_wav_bytes(0.05).into()),
            TrackerConfig::default(),
            -50.0,
            Box::new(|| {}),
        );
        let updates = drain_updates(&job);
        assert!(
            !updates
                .iter()
                .any(|update| matches!(update, ClipJobUpdate::Progress { .. })),
            "short clips must not queue progress"
        );
        assert!(matches!(updates.last(), Some(ClipJobUpdate::Finished(_))));
    }

    fn update_name(update: &Option<ClipJobUpdate>) -> &'static str {
        match update {
            Some(ClipJobUpdate::Decoding) => "Decoding",
            Some(ClipJobUpdate::Progress { .. }) => "Progress",
            Some(ClipJobUpdate::Finished(_)) => "Finished",
            Some(ClipJobUpdate::MidiFinished(_)) => "MidiFinished",
            Some(ClipJobUpdate::Failed(_)) => "Failed",
            None => "no update",
        }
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
