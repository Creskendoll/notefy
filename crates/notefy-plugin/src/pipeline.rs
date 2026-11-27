//! Lock-free audio-to-UI pipeline glue (`AudioShared`, `UiPipeline`).

use notefy_dsp::history::NoteHistory;
use notefy_dsp::tracker::{NoteTracker, TrackerConfig};
use notefy_dsp::{AccidentalStyle, NoteEvent, NoteInfo, PitchEstimate, PitchFrame};
use notefy_ui::{LoadingProgress, UiActions, VisualizerSnapshot};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use crate::audition::AuditionPlayer;
use crate::clip::{AnalyzedClip, LoadedClip};

pub const RING_CAPACITY: usize = 256;
/// Default seconds of continuous silence before free-play auto-stops.
pub const DEFAULT_SILENCE_STOP_SEC: f64 = 3.0;
const DEFAULT_WINDOW_SEC: f32 = 10.0;
const STALL_TIMEOUT: Duration = Duration::from_millis(250);

/// Atomics shared between the audio thread and editor thread (no locks).
pub struct AudioShared {
    pub sample_rate_bits: AtomicU32,
    pub reset_epoch: AtomicU32,
    pub dropped_frames: AtomicU32,
    /// Host transport state, written every `process()` call.
    pub host_playing: AtomicBool,
}

impl AudioShared {
    pub fn new(initial_sample_rate: f32) -> Self {
        Self {
            sample_rate_bits: AtomicU32::new(initial_sample_rate.to_bits()),
            reset_epoch: AtomicU32::new(0),
            dropped_frames: AtomicU32::new(0),
            host_playing: AtomicBool::new(true),
        }
    }

    pub fn sample_rate(&self) -> f32 {
        f32::from_bits(self.sample_rate_bits.load(Ordering::Acquire))
    }

    pub fn set_sample_rate(&self, sample_rate: f32) {
        self.sample_rate_bits
            .store(sample_rate.to_bits(), Ordering::Release);
    }

    pub fn bump_epoch(&self) {
        self.reset_epoch.fetch_add(1, Ordering::Release);
    }

    pub fn epoch(&self) -> u32 {
        self.reset_epoch.load(Ordering::Acquire)
    }

    pub fn record_drop(&self) {
        self.dropped_frames.fetch_add(1, Ordering::Relaxed);
    }

    pub fn dropped_frames(&self) -> u32 {
        self.dropped_frames.load(Ordering::Relaxed)
    }

    pub fn host_playing(&self) -> bool {
        self.host_playing.load(Ordering::Acquire)
    }

    pub fn set_host_playing(&self, playing: bool) {
        self.host_playing.store(playing, Ordering::Release);
    }
}

/// UI-thread pipeline: drains `rtrb::Consumer<PitchFrame>` into `NoteTracker` + `NoteHistory`.
///
/// Wrapped in a `parking_lot::Mutex` inside the editor user state solely to satisfy
/// `create_egui_editor`'s `Sync` bound; the audio thread never locks it.
pub struct UiPipeline {
    consumer: rtrb::Consumer<PitchFrame>,
    tracker: NoteTracker,
    history: NoteHistory,
    current_pitch: Option<PitchEstimate>,
    /// Cache of `tracker.active_notes()` so the snapshot can borrow it.
    active_notes: Vec<NoteInfo>,
    sample_rate: f32,
    epoch_seen: u32,
    just_opened: bool,
    last_rx: Instant,
    config: TrackerConfig,
    window_sec: f32,
    /// Current timeline position; recorded frames are anchored to it.
    playhead_sec: f64,
    /// Playhead when the current recording segment received its first frame.
    record_anchor_playhead_sec: f64,
    /// Raw `timestamp_samples` of that first frame; `None` between segments.
    record_anchor_raw_samples: Option<u64>,
    /// Set by `seek_to`; the next incoming frame truncates notes at the playhead.
    pending_punch_in: bool,
    /// Clip loaded via drop/`Open`; live frames are ignored while this is `Some`.
    loaded_clip: Option<LoadedClip>,
    /// Active background clip loading indicator; live frames are ignored while `Some`.
    loading: Option<LoadingProgress>,
    /// Mirrors `params.sync_transport`: when false, auto-record on note and auto-stop
    /// after `silence_stop_sec` of silence.
    follow_host: bool,
    /// True while free-play auto-recording is actively advancing the timeline.
    auto_recording: bool,
    /// Playhead timestamp of the most recent frame with an active note during auto-recording.
    last_active_playhead_sec: f64,
    /// Playhead timestamp when continuous silence began during auto-recording.
    silence_since_sec: Option<f64>,
    /// Silence duration that triggers the free-play auto-stop.
    silence_stop_sec: f64,
    audition_tx: Option<rtrb::Producer<f32>>,
    audition_player: AuditionPlayer,
}

impl UiPipeline {
    pub fn new(consumer: rtrb::Consumer<PitchFrame>, shared: &AudioShared) -> Self {
        let sample_rate = shared.sample_rate();
        let config = TrackerConfig::default();
        Self {
            consumer,
            tracker: NoteTracker::new(sample_rate, config),
            history: NoteHistory::new_permanent(),
            current_pitch: None,
            active_notes: Vec::new(),
            sample_rate,
            epoch_seen: shared.epoch(),
            just_opened: false,
            last_rx: Instant::now(),
            config,
            window_sec: DEFAULT_WINDOW_SEC,
            playhead_sec: 0.0,
            record_anchor_playhead_sec: 0.0,
            record_anchor_raw_samples: None,
            pending_punch_in: false,
            loaded_clip: None,
            loading: None,
            follow_host: true,
            auto_recording: false,
            last_active_playhead_sec: 0.0,
            silence_since_sec: None,
            silence_stop_sec: DEFAULT_SILENCE_STOP_SEC,
            audition_tx: None,
            audition_player: AuditionPlayer::new(),
        }
    }

    /// Flagged in the editor `build` closure on every `Editor::spawn()` so the first
    /// `update` frame discards any stale pre-close items in the ring.
    pub fn mark_opened(&mut self) {
        self.just_opened = true;
    }

    pub fn pump(&mut self, shared: &AudioShared) {
        self.pump_at(shared, Instant::now());
    }

    pub(crate) fn pump_at(&mut self, shared: &AudioShared, now: Instant) {
        let epoch = shared.epoch();
        if epoch != self.epoch_seen || std::mem::take(&mut self.just_opened) {
            // Mute/bypass/reopen: drop stale frames and close the active note, but keep
            // recorded notes and the playhead. The next segment re-anchors here.
            while self.consumer.pop().is_ok() {}
            self.tracker.finish(&mut self.history);
            self.active_notes.clear();
            self.sample_rate = shared.sample_rate();
            self.tracker.set_sample_rate(self.sample_rate);
            self.record_anchor_raw_samples = None;
            self.current_pitch = None;
            self.auto_recording = false;
            self.silence_since_sec = None;
            self.last_active_playhead_sec = self.playhead_sec;
            self.epoch_seen = epoch;
            self.last_rx = now;
        }

        // A loaded clip replaces the live board: keep the ring drained so playback
        // cannot append to the clip's notes.
        if self.loaded_clip.is_some() || self.loading.is_some() {
            while self.consumer.pop().is_ok() {}
            self.current_pitch = None;
            self.active_notes.clear();
            self.last_rx = now;
            return;
        }

        while let Ok(frame) = self.consumer.pop() {
            if !self.follow_host && !self.auto_recording {
                if frame.voice_count == 0 {
                    // Free-play idle: silence must not move the playhead.
                    self.current_pitch = None;
                    self.last_rx = now;
                    continue;
                }
                self.auto_recording = true;
                self.record_anchor_raw_samples = None;
                self.last_active_playhead_sec = self.playhead_sec;
                self.silence_since_sec = None;
            }
            if std::mem::take(&mut self.pending_punch_in) {
                self.history.truncate_from(self.playhead_sec);
            }
            if self.record_anchor_raw_samples.is_none() {
                self.record_anchor_raw_samples = Some(frame.timestamp_samples);
                self.record_anchor_playhead_sec = self.playhead_sec;
            }
            let remapped = self.remap(frame);
            self.tracker.process_frame(&remapped, &mut self.history);
            self.current_pitch = (frame.voice_count > 0).then(|| frame.primary_estimate());
            self.active_notes = self.tracker.active_notes();
            self.playhead_sec = self.tracker.now_sec().max(self.playhead_sec);
            self.last_rx = now;

            if !self.follow_host && self.auto_recording {
                if !self.active_notes.is_empty() || frame.voice_count > 0 {
                    if !self.active_notes.is_empty() {
                        self.last_active_playhead_sec = self.playhead_sec;
                    }
                    self.silence_since_sec = None;
                } else {
                    let since = *self.silence_since_sec.get_or_insert(self.playhead_sec);
                    if self.playhead_sec - since >= self.silence_stop_sec {
                        // Auto-stop and trim the trailing silence: next note appends here.
                        self.tracker.finish(&mut self.history);
                        self.tracker.reset();
                        self.active_notes.clear();
                        self.current_pitch = None;
                        self.playhead_sec = self.last_active_playhead_sec;
                        self.record_anchor_raw_samples = None;
                        self.auto_recording = false;
                        self.silence_since_sec = None;
                    }
                }
            }
        }
        self.history.prune(self.tracker.now_sec());

        if now.saturating_duration_since(self.last_rx) > STALL_TIMEOUT {
            if !self.active_notes.is_empty() || self.current_pitch.is_some() {
                self.tracker.finish(&mut self.history);
                self.current_pitch = None;
                self.active_notes.clear();
            }
            // Playback resumes relative to the playhead, not the detector's raw clock.
            self.record_anchor_raw_samples = None;
            self.auto_recording = false;
            self.silence_since_sec = None;
            self.last_active_playhead_sec = self.playhead_sec;
        }
    }

    /// Map a detector timestamp onto the timeline, anchored at the current segment start.
    fn remap(&self, frame: PitchFrame) -> PitchFrame {
        let anchor = self
            .record_anchor_raw_samples
            .unwrap_or(frame.timestamp_samples);
        let delta = frame.timestamp_samples.saturating_sub(anchor);
        let sr = self.sample_rate.max(1.0) as f64;
        let timeline_sec = self.record_anchor_playhead_sec + delta as f64 / sr;
        PitchFrame {
            timestamp_samples: (timeline_sec * sr).round().max(0.0) as u64,
            ..frame
        }
    }

    pub fn snapshot(&mut self) -> VisualizerSnapshot<'_> {
        VisualizerSnapshot {
            current_pitch: self.current_pitch,
            active_note: self.active_notes.first().copied(),
            active_notes: &self.active_notes,
            events: self.history.events(),
            now_sec: self.playhead_sec,
            sample_rate: self.sample_rate,
            accidental_style: self.config.accidental_style,
            window_sec: self.window_sec,
            follow_host: self.follow_host,
            loading: self.loading.clone(),
        }
    }

    /// Toggle free-play auto-record mode; switching closes any in-progress segment.
    pub fn set_follow_host(&mut self, follow_host: bool) {
        if self.follow_host == follow_host {
            return;
        }
        self.follow_host = follow_host;
        if !follow_host {
            // Switching to free-play: close any in-progress host segment and arm idle state.
            self.tracker.finish(&mut self.history);
            self.active_notes.clear();
            self.current_pitch = None;
            self.record_anchor_raw_samples = None;
            self.auto_recording = false;
            self.silence_since_sec = None;
            self.last_active_playhead_sec = self.playhead_sec;
        } else {
            // Switching back to Follow Host: re-anchor on the next host frame.
            self.auto_recording = false;
            self.silence_since_sec = None;
            self.record_anchor_raw_samples = None;
        }
    }

    pub fn follow_host(&self) -> bool {
        self.follow_host
    }

    /// Begin progressive loading of a new audio clip: clears the board and sets indeterminate loading.
    pub fn begin_clip_load(&mut self, name: String) {
        while self.consumer.pop().is_ok() {}
        self.history.reset();
        self.tracker.reset();
        self.current_pitch = None;
        self.active_notes.clear();
        self.loaded_clip = None;
        self.playhead_sec = 0.0;
        self.record_anchor_raw_samples = None;
        self.pending_punch_in = false;
        self.auto_recording = false;
        self.silence_since_sec = None;
        self.loading = Some(LoadingProgress {
            label: name,
            progress: None,
        });
    }

    /// Replace the board with the latest partial analysis so notes draw gradually.
    pub fn apply_clip_progress(
        &mut self,
        progress: f32,
        events: Vec<NoteEvent>,
        analyzed_sec: f64,
    ) {
        let clamped = if progress.is_finite() {
            progress.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if let Some(loading) = &mut self.loading {
            loading.progress = Some(clamped);
        }
        self.history.reset();
        for ev in events {
            let is_active = ev.is_active;
            let end_sec = ev.end_sec;
            self.history.begin_event(ev);
            if !is_active {
                self.history.close_active(end_sec);
            }
        }
        if analyzed_sec.is_finite() {
            self.playhead_sec = analyzed_sec.max(0.0);
        }
    }

    /// Finalize clip loading: install the completed events and `LoadedClip`, clear loading.
    pub fn finish_clip_load(&mut self, analyzed: AnalyzedClip) {
        self.loading = None;
        self.load_analyzed_clip(analyzed);
    }

    /// Abort/fail clip loading and clear the loading indicator.
    pub fn fail_clip_load(&mut self) {
        self.loading = None;
    }

    /// Seconds of continuous silence before free-play auto-stops.
    pub fn silence_stop_sec(&self) -> f64 {
        self.silence_stop_sec
    }

    pub fn set_silence_stop_sec(&mut self, sec: f64) {
        if sec.is_finite() {
            self.silence_stop_sec = sec.clamp(0.1, 60.0);
        }
    }

    /// Replace the live board with an offline-analyzed clip (UI thread only).
    pub fn load_analyzed_clip(&mut self, analyzed: AnalyzedClip) {
        while self.consumer.pop().is_ok() {}
        self.history.reset();
        self.tracker.reset();
        self.current_pitch = None;
        self.active_notes.clear();
        for ev in analyzed.events {
            let end_sec = ev.end_sec;
            self.history.begin_event(ev);
            self.history.close_active(end_sec);
        }
        self.loaded_clip = Some(analyzed.clip);
        self.playhead_sec = 0.0;
        self.record_anchor_raw_samples = None;
        self.pending_punch_in = false;
        self.auto_recording = false;
        self.silence_since_sec = None;
        self.last_active_playhead_sec = 0.0;
    }

    /// Move the playhead without erasing notes; the next incoming frame punches in:
    /// notes at or after the target are truncated and recording starts there.
    pub fn seek_to(&mut self, target_sec: f64) {
        if !target_sec.is_finite() {
            return;
        }
        self.tracker.finish(&mut self.history);
        self.tracker.reset();
        self.current_pitch = None;
        self.active_notes.clear();
        self.playhead_sec = target_sec.max(0.0);
        self.record_anchor_raw_samples = None;
        self.pending_punch_in = true;
        self.auto_recording = false;
        self.silence_since_sec = None;
        self.last_active_playhead_sec = self.playhead_sec;
    }

    pub fn loaded_clip(&self) -> Option<&LoadedClip> {
        self.loaded_clip.as_ref()
    }

    /// Drop the loaded clip so live detection resumes at the current board.
    pub fn clear_clip(&mut self) {
        self.loaded_clip = None;
    }

    /// Hand over the UI half of the audition ring (called once from `editor::create`).
    pub fn set_audition_tx(&mut self, tx: rtrb::Producer<f32>) {
        self.audition_tx = Some(tx);
    }

    /// Render the clicked note: the clip slice when a clip is loaded, else a
    /// reference tone at the note's pitch.
    pub fn trigger_audition(&mut self, event: NoteEvent) {
        self.audition_player.trigger(
            event,
            self.loaded_clip.as_ref(),
            self.sample_rate,
            self.config.a4_hz,
        );
    }

    /// Stream pending audition samples into the audio ring; called once per UI frame.
    pub fn pump_audition(&mut self) {
        if let Some(tx) = &mut self.audition_tx {
            self.audition_player.pump(tx);
        }
    }

    pub fn config(&self) -> TrackerConfig {
        self.config
    }

    /// Never splits the active note; `NoteTracker::set_config` guarantees that.
    pub fn set_config(&mut self, config: TrackerConfig) {
        self.config = config;
        self.tracker.set_config(config);
        self.active_notes = self.tracker.active_notes();
    }

    pub fn window_sec(&self) -> f32 {
        self.window_sec
    }

    pub fn set_window_sec(&mut self, sec: f32) {
        self.window_sec = if sec.is_finite() {
            sec.clamp(2.0, 30.0)
        } else {
            DEFAULT_WINDOW_SEC
        };
    }

    pub fn apply_actions(&mut self, actions: UiActions) {
        if actions.clear_history {
            self.history.reset();
            self.tracker.reset();
            self.active_notes.clear();
            self.clear_clip();
            self.loading = None;
            self.playhead_sec = 0.0;
            self.record_anchor_raw_samples = None;
            self.pending_punch_in = false;
            self.auto_recording = false;
            self.silence_since_sec = None;
            self.last_active_playhead_sec = 0.0;
        }
        if let Some(id) = actions.delete_note_id {
            // `history.active()` only inspects the newest event, so scan every active one.
            let was_active = self
                .history
                .events()
                .iter()
                .any(|ev| ev.is_active && ev.id == id);
            self.history.remove_by_id(id);
            // The tracker would otherwise keep updating the deleted event.
            if was_active {
                self.tracker.reset();
                self.active_notes.clear();
            }
        }
        if actions.toggle_accidental_style {
            self.config.accidental_style = match self.config.accidental_style {
                AccidentalStyle::Sharps => AccidentalStyle::Flats,
                AccidentalStyle::Flats => AccidentalStyle::Sharps,
            };
            self.tracker.set_config(self.config);
            self.active_notes = self.tracker.active_notes();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notefy_dsp::{midi_to_hz, NoteEvent};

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

    /// Push in ring-sized chunks so long free-play takes fit through the ring.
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
    fn free_play_silence_does_not_advance_playhead() {
        let (mut prod, shared, mut pipe) = make_pipeline();
        pipe.set_follow_host(false);
        assert!(!pipe.follow_host());
        assert_eq!(pipe.silence_stop_sec(), DEFAULT_SILENCE_STOP_SEC);

        let frames = frames_of(None, 0, frame_count(10.0));
        pump_frames(&mut pipe, &mut prod, &shared, frames);

        let snap = pipe.snapshot();
        assert_eq!(snap.now_sec, 0.0, "idle silence must not move the playhead");
        assert!(snap.events.is_empty());
    }

    #[test]
    fn free_play_auto_starts_on_note_and_auto_stops_after_silence_trimming_tail() {
        let (mut prod, shared, mut pipe) = make_pipeline();
        pipe.set_follow_host(false);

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
    fn free_play_silence_stop_is_configurable() {
        let (mut prod, shared, mut pipe) = make_pipeline();
        pipe.set_follow_host(false);

        let note = frame_count(0.5);
        let mut frames = frames_of(Some(69), 0, note);
        frames.extend(frames_of(None, note, frame_count(1.2)));
        pump_frames(&mut pipe, &mut prod, &shared, frames);
        assert!(
            pipe.snapshot().now_sec > 1.0,
            "1.2 s silence is under the 3 s default"
        );

        // A 1 s threshold stops the same take; the playhead trims back to the note end.
        let (mut prod, shared, mut pipe) = make_pipeline();
        pipe.set_follow_host(false);
        pipe.set_silence_stop_sec(1.0);
        let mut frames = frames_of(Some(69), 0, note);
        frames.extend(frames_of(None, note, frame_count(1.2)));
        pump_frames(&mut pipe, &mut prod, &shared, frames);

        let snap = pipe.snapshot();
        let a4 = snap.events[0];
        assert!((snap.now_sec - a4.end_sec).abs() <= 0.1);
    }

    #[test]
    fn free_play_short_silence_under_limit_keeps_recording() {
        let (mut prod, shared, mut pipe) = make_pipeline();
        pipe.set_follow_host(false);

        let note = frame_count(0.5);
        let mut frames = frames_of(Some(69), 0, note);
        frames.extend(frames_of(None, note, frame_count(2.0)));
        let c5_start = note + frame_count(2.0);
        frames.extend(frames_of(Some(72), c5_start, note));
        pump_frames(&mut pipe, &mut prod, &shared, frames);

        let snap = pipe.snapshot();
        assert_eq!(snap.events.len(), 2, "recording must bridge a short gap");
        let c5 = snap.events[1];
        assert_eq!(c5.midi, 72);
        assert!(
            (2.3..=2.7).contains(&c5.start_sec),
            "C5 started at {}",
            c5.start_sec
        );
    }

    #[test]
    fn free_play_next_note_after_auto_stop_appends_at_last_note_end() {
        let (mut prod, shared, mut pipe) = make_pipeline();
        pipe.set_follow_host(false);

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
        let snap = pipe.snapshot();
        assert_eq!(snap.sample_rate, 96_000.0);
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
        pipe.apply_actions(UiActions {
            clear_history: true,
            ..Default::default()
        });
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
        let (_prod, _shared, mut pipe) = recorded_notes_pipe();

        pipe.seek_to(1.5);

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
        pipe.seek_to(1.5);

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
    fn host_playing_defaults_true_and_roundtrips() {
        let shared = AudioShared::new(SR);
        assert!(shared.host_playing());
        shared.set_host_playing(false);
        assert!(!shared.host_playing());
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

        pipe.apply_actions(UiActions {
            clear_history: true,
            ..Default::default()
        });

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

        pipe.apply_actions(UiActions {
            delete_note_id: Some(completed),
            ..Default::default()
        });
        assert_eq!(pipe.snapshot().events.len(), 1);
        assert_eq!(pipe.snapshot().events[0].id, active);

        // Deleting the active note also resets the tracker.
        pipe.apply_actions(UiActions {
            delete_note_id: Some(active),
            ..Default::default()
        });
        let snap = pipe.snapshot();
        assert!(snap.events.is_empty());
        assert!(snap.active_note.is_none());

        // Unknown id is a no-op.
        pipe.apply_actions(UiActions {
            delete_note_id: Some(999),
            ..Default::default()
        });
        assert!(pipe.snapshot().events.is_empty());
    }

    fn analyzed_a4_clip() -> AnalyzedClip {
        AnalyzedClip {
            clip: LoadedClip {
                name: "clip.wav".to_owned(),
                sample_rate: SR,
                samples: vec![0.0; 8],
            },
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

        // Live playback must not append to the clip's board.
        push_note(&mut prod, 57, 21, 20);
        pipe.pump_at(&shared, t0 + Duration::from_millis(16));
        let snap = pipe.snapshot();
        assert_eq!(snap.events.len(), 1);
        assert_eq!(snap.events[0].midi, 69);
        assert!(snap.current_pitch.is_none());
        assert_eq!(snap.now_sec, 0.0);

        // Clear drops the clip and live notes appear again.
        pipe.apply_actions(UiActions {
            clear_history: true,
            ..Default::default()
        });
        assert!(pipe.loaded_clip().is_none());
        assert!(pipe.snapshot().events.is_empty());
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

        pipe.apply_actions(UiActions {
            clear_history: true,
            ..Default::default()
        });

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
    fn window_sec_is_clamped() {
        let (_prod, _shared, mut pipe) = make_pipeline();
        assert_eq!(pipe.window_sec(), DEFAULT_WINDOW_SEC);

        pipe.set_window_sec(1.0);
        assert_eq!(pipe.window_sec(), 2.0);
        assert_eq!(pipe.snapshot().window_sec, 2.0);

        pipe.set_window_sec(99.0);
        assert_eq!(pipe.window_sec(), 30.0);
        assert_eq!(pipe.snapshot().window_sec, 30.0);

        pipe.set_window_sec(12.5);
        assert_eq!(pipe.snapshot().window_sec, 12.5);

        pipe.set_window_sec(f32::NAN);
        assert_eq!(pipe.window_sec(), DEFAULT_WINDOW_SEC);
    }

    #[test]
    fn style_toggle_flips_names() {
        let (mut prod, shared, mut pipe) = make_pipeline();
        let t0 = Instant::now();

        // C#4 / Db4 (MIDI 61).
        push_note(&mut prod, 61, 1, 20);
        pipe.pump_at(&shared, t0);
        {
            let snap = pipe.snapshot();
            assert_eq!(snap.accidental_style, AccidentalStyle::Sharps);
            assert_eq!(snap.active_note.unwrap().name, "C#");
        }

        pipe.apply_actions(UiActions {
            toggle_accidental_style: true,
            ..Default::default()
        });
        {
            let snap = pipe.snapshot();
            assert_eq!(snap.accidental_style, AccidentalStyle::Flats);
            assert_eq!(snap.active_note.unwrap().name, "Db");
        }

        pipe.apply_actions(UiActions {
            toggle_accidental_style: true,
            ..Default::default()
        });
        {
            let snap = pipe.snapshot();
            assert_eq!(snap.accidental_style, AccidentalStyle::Sharps);
            assert_eq!(snap.active_note.unwrap().name, "C#");
        }
    }
}
