//! Lock-free audio-to-UI pipeline glue (`AudioShared`, `UiPipeline`).

use notefy_dsp::history::NoteHistory;
use notefy_dsp::tracker::{NoteTracker, TrackerConfig};
use notefy_dsp::{NoteEvent, NoteInfo, PitchEstimate, PitchFrame};
use notefy_ui::{LoadingProgress, NoteEditAction, UiActions, VisualizerSnapshot};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::audition::AuditionPlayer;
use crate::clip::{AnalyzedClip, LoadedClip};

pub const RING_CAPACITY: usize = 256;
/// Default seconds of continuous silence before auto-recording stops.
pub const DEFAULT_SILENCE_STOP_SEC: f64 = 2.0;
/// Lock-free ring for mono live-audio capture (~1.36 s at 48 kHz).
pub const AUDIO_CAPTURE_RING_CAPACITY: usize = 65_536;
/// Maximum live audio retained for re-analysis.
pub const MAX_LIVE_AUDIO_SEC: f64 = 600.0;
const STALL_TIMEOUT: Duration = Duration::from_millis(250);

/// Sample count for `sec` at `sample_rate`, sanitized for non-finite or negative input.
fn clip_samples_at(sec: f64, sample_rate: f32) -> usize {
    if !sec.is_finite() {
        return 0;
    }
    (sec * f64::from(sample_rate)).round().max(0.0) as usize
}

/// Atomics shared between the audio thread and editor thread (no locks).
pub struct AudioShared {
    pub sample_rate_bits: AtomicU32,
    pub reset_epoch: AtomicU32,
    pub dropped_frames: AtomicU32,
    /// Bumped by the UI thread when the audition ring must be drained.
    pub audition_flush_epoch: AtomicU32,
    /// Audio-thread acknowledgment after draining the requested flush epoch.
    pub audition_flush_ack_epoch: AtomicU32,
    is_standalone: AtomicBool,
}

impl AudioShared {
    pub fn new(initial_sample_rate: f32) -> Self {
        Self {
            sample_rate_bits: AtomicU32::new(initial_sample_rate.to_bits()),
            reset_epoch: AtomicU32::new(0),
            dropped_frames: AtomicU32::new(0),
            audition_flush_epoch: AtomicU32::new(0),
            audition_flush_ack_epoch: AtomicU32::new(0),
            is_standalone: AtomicBool::new(false),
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

    /// Asks the audio thread to drain the audition ring before its next mix.
    pub fn bump_audition_flush(&self) {
        self.audition_flush_epoch.fetch_add(1, Ordering::Release);
    }

    pub fn audition_flush_epoch(&self) -> u32 {
        self.audition_flush_epoch.load(Ordering::Acquire)
    }

    pub fn audition_flush_ack_epoch(&self) -> u32 {
        self.audition_flush_ack_epoch.load(Ordering::Acquire)
    }

    pub fn acknowledge_audition_flush(&self, epoch: u32) {
        self.audition_flush_ack_epoch
            .store(epoch, Ordering::Release);
    }

    pub fn record_drop(&self) {
        self.dropped_frames.fetch_add(1, Ordering::Relaxed);
    }

    pub fn dropped_frames(&self) -> u32 {
        self.dropped_frames.load(Ordering::Relaxed)
    }

    pub fn is_standalone(&self) -> bool {
        self.is_standalone.load(Ordering::Acquire)
    }

    pub fn set_standalone(&self, standalone: bool) {
        self.is_standalone.store(standalone, Ordering::Release);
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
    /// Current timeline position; recorded frames are anchored to it.
    playhead_sec: f64,
    /// Playhead when the current recording segment received its first frame.
    record_anchor_playhead_sec: f64,
    /// Raw `timestamp_samples` of that first frame; `None` between segments.
    record_anchor_raw_samples: Option<u64>,
    /// Set by `seek_to`; the next incoming frame truncates notes at the playhead.
    pending_punch_in: bool,
    /// Clip loaded via drop/`Open`; live frames are ignored while this is `Some`.
    loaded_clip: Option<Arc<LoadedClip>>,
    /// Active background clip loading indicator; live frames are ignored while `Some`.
    loading: Option<LoadingProgress>,
    /// Mirrors `params.sync_transport` (`Record`): when true, voiced input auto-records
    /// and auto-stops after `silence_stop_sec` of silence; when false, live audio is ignored.
    record_armed: bool,
    /// True while auto-recording is actively advancing the timeline.
    auto_recording: bool,
    /// Playhead timestamp of the most recent frame with an active note during auto-recording.
    last_active_playhead_sec: f64,
    /// Playhead timestamp when continuous silence began during auto-recording.
    silence_since_sec: Option<f64>,
    /// Silence duration that triggers the auto-stop.
    silence_stop_sec: f64,
    audition_tx: Option<rtrb::Producer<f32>>,
    audition_player: AuditionPlayer,
    audition_flush_waiting_for: Option<u32>,
    /// UI half of the live-audio capture ring, installed by the editor.
    audio_capture_rx: Option<rtrb::Consumer<f32>>,
    /// Mono live samples retained for zero-decode re-analysis.
    live_audio: Vec<f32>,
    live_audio_sample_rate: f32,
    /// True once the user edits a note; re-analysis then needs confirmation.
    has_manual_edits: bool,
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
            playhead_sec: 0.0,
            record_anchor_playhead_sec: 0.0,
            record_anchor_raw_samples: None,
            pending_punch_in: false,
            loaded_clip: None,
            loading: None,
            record_armed: true,
            auto_recording: false,
            last_active_playhead_sec: 0.0,
            silence_since_sec: None,
            silence_stop_sec: DEFAULT_SILENCE_STOP_SEC,
            audition_tx: None,
            audition_player: AuditionPlayer::new(),
            audition_flush_waiting_for: None,
            audio_capture_rx: None,
            live_audio: Vec::new(),
            live_audio_sample_rate: sample_rate,
            has_manual_edits: false,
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
        let sample_rate = shared.sample_rate();
        if sample_rate.to_bits() != self.live_audio_sample_rate.to_bits() {
            self.live_audio.clear();
            self.live_audio_sample_rate = sample_rate;
        }
        let epoch = shared.epoch();
        if epoch != self.epoch_seen || std::mem::take(&mut self.just_opened) {
            // Mute/bypass/reopen: drop stale frames and close the active note, but keep
            // recorded notes and the playhead. The next segment re-anchors here.
            while self.consumer.pop().is_ok() {}
            self.tracker.finish(&mut self.history);
            self.active_notes.clear();
            self.sample_rate = shared.sample_rate();
            if self.sample_rate.to_bits() != self.live_audio_sample_rate.to_bits() {
                self.live_audio.clear();
                self.live_audio_sample_rate = self.sample_rate;
            }
            self.tracker.set_sample_rate(self.sample_rate);
            self.record_anchor_raw_samples = None;
            self.current_pitch = None;
            self.auto_recording = false;
            self.silence_since_sec = None;
            self.last_active_playhead_sec = self.playhead_sec;
            self.epoch_seen = epoch;
            self.last_rx = now;
        }

        // Active loading/re-analysis replaces the live board: keep the rings drained.
        // A merely loaded clip is not blocking: re-armed `Record` records over it.
        if self.loading.is_some() {
            while self.consumer.pop().is_ok() {}
            if let Some(rx) = &mut self.audio_capture_rx {
                while rx.pop().is_ok() {}
            }
            self.current_pitch = None;
            self.active_notes.clear();
            self.last_rx = now;
            return;
        }

        // Disarmed `Record`: ignore all live audio, drop queued samples, and leave the
        // playhead untouched.
        if !self.record_armed {
            while self.consumer.pop().is_ok() {}
            if let Some(rx) = &mut self.audio_capture_rx {
                while rx.pop().is_ok() {}
            }
            self.current_pitch = None;
            self.active_notes.clear();
            self.last_rx = now;
            return;
        }

        while let Ok(frame) = self.consumer.pop() {
            if !self.auto_recording {
                if frame.voice_count == 0 {
                    // Idle: silence must not move the playhead.
                    self.current_pitch = None;
                    self.last_rx = now;
                    continue;
                }
                // Live sound while a sequence plays hands over from playback to recording.
                if self.is_playing() {
                    self.stop_playback(shared);
                }
                // Re-armed `Record` records over the loaded clip from the playhead.
                if self.loaded_clip.take().is_some() {
                    self.live_audio.clear();
                }
                self.auto_recording = true;
                self.record_anchor_raw_samples = None;
                self.last_active_playhead_sec = self.playhead_sec;
                self.silence_since_sec = None;
            }
            if std::mem::take(&mut self.pending_punch_in) {
                self.history.truncate_from(self.playhead_sec);
                self.live_audio.truncate(clip_samples_at(
                    self.playhead_sec,
                    self.live_audio_sample_rate,
                ));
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

            if self.auto_recording {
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
                        self.live_audio.truncate(clip_samples_at(
                            self.last_active_playhead_sec,
                            self.live_audio_sample_rate,
                        ));
                        self.record_anchor_raw_samples = None;
                        self.auto_recording = false;
                        self.silence_since_sec = None;
                    }
                }
            }
        }
        if let Some(rx) = &mut self.audio_capture_rx {
            let max_samples =
                (f64::from(self.live_audio_sample_rate) * MAX_LIVE_AUDIO_SEC) as usize;
            while let Ok(sample) = rx.pop() {
                if self.auto_recording && self.live_audio.len() < max_samples {
                    self.live_audio.push(sample);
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
        let is_playing = self.is_playing();
        VisualizerSnapshot {
            current_pitch: self.current_pitch,
            active_note: self.active_notes.first().copied(),
            active_notes: &self.active_notes,
            events: self.history.events(),
            now_sec: self.playhead_sec,
            accidental_style: self.config.accidental_style,
            record_armed: self.record_armed,
            loading: self.loading.clone(),
            is_playing,
            reanalysis_pending_confirm: false,
            external_file_hovering: false,
        }
    }

    /// Arm or disarm sound-triggered recording; disarming closes any in-progress segment.
    /// Never touches playback.
    pub fn set_record_armed(&mut self, armed: bool, _shared: &AudioShared) {
        if self.record_armed == armed {
            return;
        }
        self.record_armed = armed;
        if !armed {
            self.tracker.finish(&mut self.history);
            self.active_notes.clear();
            self.current_pitch = None;
        }
        self.record_anchor_raw_samples = None;
        self.auto_recording = false;
        self.silence_since_sec = None;
        self.last_active_playhead_sec = self.playhead_sec;
    }

    pub fn record_armed(&self) -> bool {
        self.record_armed
    }

    pub fn is_actively_recording(&self, shared: &AudioShared) -> bool {
        !shared.is_standalone() && self.record_armed && self.auto_recording
    }

    /// Begin progressive loading of a new audio clip: clears the board and sets indeterminate loading.
    pub fn begin_clip_load(&mut self, name: String) {
        while self.consumer.pop().is_ok() {}
        self.reset_board();
        self.live_audio.clear();
        self.loaded_clip = None;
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
            let closed = (!ev.is_active).then_some((ev.id, ev.end_sec));
            self.history.begin_event(ev);
            // Close only the event itself; a sibling active polyphonic voice must stay open.
            if let Some((id, end_sec)) = closed {
                self.history.close_event(id, end_sec);
            }
        }
        if analyzed_sec.is_finite() {
            self.playhead_sec = analyzed_sec.max(0.0);
        }
    }

    /// Finalize clip loading: install the completed events and `LoadedClip`, clear loading.
    /// The next recording punches in at the playhead, overwriting clip notes.
    pub fn finish_clip_load(&mut self, analyzed: AnalyzedClip) {
        self.loading = None;
        self.load_analyzed_clip(analyzed);
        self.pending_punch_in = true;
    }

    /// Abort/fail clip loading and clear the loading indicator.
    pub fn fail_clip_load(&mut self) {
        self.loading = None;
    }

    /// Seconds of continuous silence before auto-recording stops.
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
        self.reset_board();
        for ev in analyzed.events {
            let end_sec = ev.end_sec;
            self.history.begin_event(ev);
            self.history.close_active(end_sec);
        }
        self.loaded_clip = Some(analyzed.clip);
    }

    /// Replace the board with MIDI-imported notes (UI thread only).
    pub fn load_midi_events(&mut self, events: Vec<NoteEvent>) {
        while self.consumer.pop().is_ok() {}
        self.reset_board();
        self.live_audio.clear();
        let mut max_end: f64 = 0.0;
        for ev in events {
            let end_sec = ev.end_sec;
            if end_sec.is_finite() {
                max_end = max_end.max(end_sec.max(0.0));
            }
            self.history.begin_event(ev);
            self.history.close_active(end_sec);
        }
        self.loaded_clip = None;
        self.loading = None;
        self.playhead_sec = max_end;
    }

    /// Move the playhead without erasing notes; the next incoming frame punches in:
    /// notes at or after the target are truncated and recording starts there.
    pub fn seek_to(&mut self, target_sec: f64, shared: &AudioShared) {
        if !target_sec.is_finite() {
            return;
        }
        self.stop_playback(shared);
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
        self.loaded_clip.as_deref()
    }

    /// Drop the loaded clip so live detection resumes at the current board.
    pub fn clear_clip(&mut self) {
        self.loaded_clip = None;
    }

    /// Hand over the UI half of the audition ring (called once from `editor::create`).
    pub fn set_audition_tx(&mut self, tx: rtrb::Producer<f32>) {
        self.audition_tx = Some(tx);
    }

    /// Hand over the UI half of the live-audio capture ring.
    pub fn set_audio_capture_rx(&mut self, rx: rtrb::Consumer<f32>) {
        self.audio_capture_rx = Some(rx);
    }

    pub fn toggle_playback(&mut self, shared: &AudioShared, a4_hz: f32) {
        if self.is_playing() {
            self.stop_playback(shared);
            return;
        }
        self.request_audition_flush(shared);
        let events = self.history.events();
        self.audition_player
            .start_sequence(events, self.playhead_sec, self.sample_rate, a4_hz);
    }

    pub fn stop_playback(&mut self, shared: &AudioShared) {
        self.audition_player.stop_sequence();
        self.request_audition_flush(shared);
    }

    pub fn is_playing(&self) -> bool {
        self.audition_player.is_sequence_playing()
    }

    pub fn trigger_duration_preview(&mut self, shared: &AudioShared, ms: f32, a4_hz: f32) {
        self.stop_playback(shared);
        self.audition_player
            .trigger_duration_preview(ms, self.sample_rate, a4_hz);
    }

    pub fn trigger_gate_preview(&mut self, shared: &AudioShared, db: f32, a4_hz: f32) {
        self.stop_playback(shared);
        self.audition_player
            .trigger_gate_preview(db, self.sample_rate, a4_hz);
    }

    pub fn apply_note_edit(&mut self, edit: NoteEditAction) -> Option<NoteEvent> {
        let id = match edit {
            NoteEditAction::Create {
                midi,
                start_sec,
                end_sec,
            } => self.history.insert_manual_note(NoteEvent {
                id: 0,
                midi,
                start_sec,
                end_sec,
                avg_cents: 0.0,
                confidence: 1.0,
                is_active: false,
            })?,
            NoteEditAction::Update {
                id,
                midi,
                start_sec,
                end_sec,
            } => {
                if !self.history.update_note(id, midi, start_sec, end_sec) {
                    return None;
                }
                id
            }
        };
        self.has_manual_edits = true;
        self.history.events().iter().find(|ev| ev.id == id).copied()
    }

    pub fn has_manual_edits(&self) -> bool {
        self.has_manual_edits
    }

    pub fn clear_manual_edits(&mut self) {
        self.has_manual_edits = false;
    }

    pub fn has_reanalysis_audio(&self) -> bool {
        self.loaded_clip.is_some() || !self.live_audio.is_empty()
    }

    pub fn reanalysis_source(&self) -> Option<Arc<LoadedClip>> {
        self.loaded_clip.clone().or_else(|| {
            (!self.live_audio.is_empty()).then(|| {
                Arc::new(LoadedClip {
                    name: "Recorded Audio".to_owned(),
                    sample_rate: self.live_audio_sample_rate,
                    samples: self.live_audio.clone(),
                })
            })
        })
    }

    /// Show the top-right loading indicator while re-analysis keeps the current board.
    pub fn begin_reanalysis_load(&mut self, label: String) {
        self.loading = Some(LoadingProgress {
            label,
            progress: None,
        });
    }

    /// Advance the loading indicator without touching recorded events or the playhead.
    pub fn set_loading_progress(&mut self, progress: f32) {
        let clamped = if progress.is_finite() {
            progress.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if let Some(loading) = &mut self.loading {
            loading.progress = Some(clamped);
        }
    }

    pub fn finish_reanalysis_clip(&mut self, analyzed: AnalyzedClip, keep_live_audio: bool) {
        self.history.reset();
        for ev in analyzed.events {
            self.history.begin_event(ev);
            self.history.close_active(ev.end_sec);
        }
        if !keep_live_audio {
            self.live_audio.clear();
        }
        self.loading = None;
    }

    /// Render the clicked note: the clip slice when a clip is loaded, else a
    /// reference tone at the note's pitch.
    pub fn trigger_audition(&mut self, event: NoteEvent, shared: &AudioShared) {
        self.request_audition_flush(shared);
        self.audition_player.trigger(
            event,
            self.loaded_clip.as_deref(),
            self.sample_rate,
            self.config.a4_hz,
        );
    }

    /// Stream pending audition samples into the audio ring; called once per UI frame.
    pub fn pump_audition(&mut self, shared: &AudioShared) -> bool {
        if let Some(epoch) = self.audition_flush_waiting_for {
            if shared.audition_flush_ack_epoch() != epoch {
                return self.audition_player.is_playing();
            }
            self.audition_flush_waiting_for = None;
        }
        if let Some(tx) = &mut self.audition_tx {
            let was_sequence_playing = self.audition_player.is_sequence_playing();
            self.audition_player.pump(tx);
            if let Some(playhead) = self
                .audition_player
                .sequence_playhead_sec(tx.buffer().capacity() - tx.slots())
            {
                self.playhead_sec = playhead;
            } else if was_sequence_playing {
                // Natural end of playback: rewind for the next Space press.
                self.playhead_sec = 0.0;
            }
        }
        self.audition_player.is_playing()
    }

    fn request_audition_flush(&mut self, shared: &AudioShared) {
        shared.bump_audition_flush();
        self.audition_flush_waiting_for = Some(shared.audition_flush_epoch());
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

    pub fn apply_actions(&mut self, actions: UiActions, shared: &AudioShared) {
        if actions.clear_history {
            self.stop_playback(shared);
            self.reset_board();
            self.clear_clip();
            self.loading = None;
            self.live_audio.clear();
            self.has_manual_edits = false;
        }
        if let Some(id) = actions.delete_note_id {
            // `history.active()` only inspects the newest event, so scan every active one.
            let was_active = self
                .history
                .events()
                .iter()
                .any(|ev| ev.is_active && ev.id == id);
            let removed = self.history.remove_by_id(id);
            self.has_manual_edits |= removed;
            // The tracker would otherwise keep updating the deleted event.
            if was_active {
                // Close sibling voices cleanly before resetting the tracker.
                self.tracker.finish(&mut self.history);
                self.tracker.reset();
                self.active_notes.clear();
            }
            if removed && self.history.is_empty() {
                self.stop_playback(shared);
            }
        }
    }

    /// Clear the board and every recording/auto-stop anchor; callers drain the ring.
    ///
    /// Not for epoch/mute resets, `seek_to`, or the stall timeout: those keep the current
    /// playhead as `last_active_playhead_sec` on purpose.
    fn reset_board(&mut self) {
        self.history.reset();
        self.tracker.reset();
        self.live_audio.clear();
        self.has_manual_edits = false;
        self.active_notes.clear();
        self.current_pitch = None;
        self.playhead_sec = 0.0;
        self.record_anchor_raw_samples = None;
        self.pending_punch_in = false;
        self.auto_recording = false;
        self.silence_since_sec = None;
        self.last_active_playhead_sec = 0.0;
    }
}

#[cfg(test)]
mod tests;
