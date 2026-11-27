//! Temporal stabilization of `PitchFrame` / `PitchEstimate` input into `NoteEvent`s.

use crate::history::NoteHistory;
use crate::note::{freq_to_note, hz_to_midi_f64};
use crate::types::{
    midi_octave, midi_to_name, AccidentalStyle, NoteEvent, NoteInfo, PitchEstimate, PitchFrame,
    PitchVoice, MAX_VOICES,
};

const MAX_TIME_MS: f32 = 2000.0;
const FALLBACK_SAMPLE_RATE: f64 = 48_000.0;
const TIME_EPS_SEC: f64 = 1e-9;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackerConfig {
    pub min_confidence: f32,
    pub min_note_duration_ms: f32,
    pub release_hang_ms: f32,
    pub hysteresis_cents: f32,
    pub a4_hz: f32,
    pub accidental_style: AccidentalStyle,
    pub max_voices: u8,
}

impl Default for TrackerConfig {
    fn default() -> Self {
        Self {
            min_confidence: 0.6,
            min_note_duration_ms: 40.0,
            release_hang_ms: 60.0,
            hysteresis_cents: 15.0,
            a4_hz: 440.0,
            accidental_style: AccidentalStyle::Sharps,
            max_voices: 1,
        }
    }
}

impl TrackerConfig {
    fn sanitized(mut self) -> Self {
        let def = Self::default();
        self.min_confidence = if self.min_confidence.is_finite() {
            self.min_confidence.clamp(0.0, 1.0)
        } else {
            def.min_confidence
        };
        self.min_note_duration_ms = if self.min_note_duration_ms.is_finite() {
            self.min_note_duration_ms.clamp(0.0, MAX_TIME_MS)
        } else {
            def.min_note_duration_ms
        };
        self.release_hang_ms = if self.release_hang_ms.is_finite() {
            self.release_hang_ms.clamp(0.0, MAX_TIME_MS)
        } else {
            def.release_hang_ms
        };
        self.hysteresis_cents = if self.hysteresis_cents.is_finite() {
            self.hysteresis_cents.max(0.0)
        } else {
            def.hysteresis_cents
        };
        self.max_voices = self.max_voices.clamp(1, MAX_VOICES as u8);
        self
    }

    fn hysteresis_semitones(&self) -> f64 {
        0.5 + (self.hysteresis_cents as f64 / 100.0)
    }

    fn min_note_duration_sec(&self) -> f64 {
        self.min_note_duration_ms as f64 / 1000.0
    }

    fn release_hang_sec(&self) -> f64 {
        self.release_hang_ms as f64 / 1000.0
    }
}

struct Median5 {
    buf: [f64; 5],
    len: usize,
    pos: usize,
}

impl Median5 {
    fn new() -> Self {
        Self {
            buf: [0.0; 5],
            len: 0,
            pos: 0,
        }
    }

    fn clear(&mut self) {
        self.len = 0;
        self.pos = 0;
    }

    fn push(&mut self, val: f64) -> f64 {
        self.buf[self.pos] = val;
        self.pos = (self.pos + 1) % 5;
        if self.len < 5 {
            self.len += 1;
        }
        let mut sorted = [0.0; 5];
        sorted[..self.len].copy_from_slice(&self.buf[..self.len]);
        sorted[..self.len].sort_by(f64::total_cmp);
        let mid = self.len / 2;
        if self.len % 2 == 1 {
            sorted[mid]
        } else {
            0.5 * (sorted[mid - 1] + sorted[mid])
        }
    }
}

struct NoteStats {
    cents_sum: f64,
    cents_count: u64,
    conf_sum: f64,
    conf_count: u64,
    live_cents: f32,
}

impl NoteStats {
    fn new() -> Self {
        Self {
            cents_sum: 0.0,
            cents_count: 0,
            conf_sum: 0.0,
            conf_count: 0,
            live_cents: 0.0,
        }
    }

    /// Accumulate a frame only if its raw pitch is within the note's hysteresis band,
    /// preventing transition/glitch frames kept by median-of-5 from skewing `avg_cents`.
    fn push_if_consistent(&mut self, midi: u8, midi_f: f64, conf: f32, hyst_semitones: f64) {
        let diff = midi_f - midi as f64;
        if diff.abs() < hyst_semitones {
            let raw_cents = diff * 100.0;
            self.cents_sum += raw_cents;
            self.cents_count += 1;
            self.conf_sum += conf as f64;
            self.conf_count += 1;
            let live = (raw_cents as f32).clamp(-50.0, 50.0);
            self.live_cents = if live == 0.0 { 0.0 } else { live };
        }
    }

    fn avg_cents(&self) -> f32 {
        if self.cents_count == 0 {
            0.0
        } else {
            (self.cents_sum / self.cents_count as f64) as f32
        }
    }

    fn avg_confidence(&self) -> f32 {
        if self.conf_count == 0 {
            0.0
        } else {
            ((self.conf_sum / self.conf_count as f64) as f32).clamp(0.0, 1.0)
        }
    }
}

struct Candidate {
    midi: u8,
    start_sec: f64,
    stats: NoteStats,
}

impl Candidate {
    fn new(midi: u8, start_sec: f64, midi_f: f64, conf: f32, hyst_semitones: f64) -> Self {
        let mut stats = NoteStats::new();
        stats.push_if_consistent(midi, midi_f, conf, hyst_semitones);
        Self {
            midi,
            start_sec,
            stats,
        }
    }
}

struct Active {
    id: u64,
    midi: u8,
    start_sec: f64,
    last_valid_sec: f64,
    stats: NoteStats,
    pending_candidate: Option<Candidate>,
    release_since: Option<f64>,
}

enum SlotState {
    Idle,
    Candidate(Candidate),
    Active(Active),
}

struct VoiceSlot {
    median: Median5,
    state: SlotState,
}

impl VoiceSlot {
    fn new() -> Self {
        Self {
            median: Median5::new(),
            state: SlotState::Idle,
        }
    }

    fn is_idle(&self) -> bool {
        matches!(self.state, SlotState::Idle)
    }
}

pub struct NoteTracker {
    config: TrackerConfig,
    sample_rate: f64,
    now_sec: f64,
    last_ts: Option<u64>,
    next_id: u64,
    slots: [VoiceSlot; MAX_VOICES],
}

impl NoteTracker {
    pub fn new(sample_rate: f32, config: TrackerConfig) -> Self {
        Self {
            config: config.sanitized(),
            sample_rate: sanitize_sample_rate(sample_rate),
            now_sec: 0.0,
            last_ts: None,
            next_id: 1,
            slots: std::array::from_fn(|_| VoiceSlot::new()),
        }
    }

    /// Takes effect on the next frame; never splits the active note.
    pub fn set_config(&mut self, config: TrackerConfig) {
        self.config = config.sanitized();
    }

    /// Also performs `reset()`.
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sanitize_sample_rate(sample_rate);
        self.reset();
    }

    /// Feed one monophonic frame. Creates / updates / closes events inside `history`.
    pub fn process(&mut self, est: &PitchEstimate, history: &mut NoteHistory) {
        self.process_frame(&PitchFrame::from_mono(*est), history);
    }

    /// Feed one (polyphonic) frame. Creates / updates / closes events inside `history`.
    pub fn process_frame(&mut self, frame: &PitchFrame, history: &mut NoteHistory) {
        if self
            .last_ts
            .is_some_and(|prev| frame.timestamp_samples < prev)
        {
            self.finish(history);
        }

        let prev_t = self.now_sec;
        let t = frame.timestamp_samples as f64 / self.sample_rate;
        self.last_ts = Some(frame.timestamp_samples);
        self.now_sec = t;

        self.enforce_max_voices(prev_t, history);

        let valid = self.validate_frame(frame);
        if self.config.max_voices == 1 {
            match valid[0] {
                Some((midi_f, conf)) => self.handle_valid(0, t, midi_f, conf, history),
                None => self.handle_invalid(0, prev_t, t, history),
            }
            return;
        }
        self.process_poly(&valid, prev_t, t, history);
    }

    /// Close all active notes now. Idempotent.
    pub fn finish(&mut self, history: &mut NoteHistory) {
        for slot in &mut self.slots {
            if let SlotState::Active(act) = &slot.state {
                history.close_event(act.id, act.last_valid_sec);
            }
            slot.state = SlotState::Idle;
            slot.median.clear();
        }
    }

    /// Forget all tracking state (not the history). The id counter keeps counting.
    pub fn reset(&mut self) {
        self.now_sec = 0.0;
        self.last_ts = None;
        for slot in &mut self.slots {
            slot.state = SlotState::Idle;
            slot.median.clear();
        }
    }

    /// Stabilized notes currently sounding, sorted by ascending `midi`.
    pub fn active_notes(&self) -> Vec<NoteInfo> {
        let mut notes: Vec<NoteInfo> = self
            .slots
            .iter()
            .filter_map(|s| match &s.state {
                SlotState::Active(act) => Some(self.note_info(act)),
                _ => None,
            })
            .collect();
        notes.sort_by_key(|n| n.midi);
        notes
    }

    /// Lowest-pitched active note, if any.
    pub fn active_note(&self) -> Option<NoteInfo> {
        self.slots
            .iter()
            .filter_map(|s| match &s.state {
                SlotState::Active(act) => Some(self.note_info(act)),
                _ => None,
            })
            .min_by_key(|n| n.midi)
    }

    /// Timestamp (seconds) of the most recently processed frame.
    pub fn now_sec(&self) -> f64 {
        self.now_sec
    }

    fn note_info(&self, act: &Active) -> NoteInfo {
        NoteInfo {
            midi: act.midi,
            name: midi_to_name(act.midi, self.config.accidental_style),
            octave: midi_octave(act.midi),
            cents: act.stats.live_cents,
        }
    }

    /// Filters voices and dedupes those quantizing to the same MIDI note (highest
    /// confidence wins). Contiguous `Some` entries at the front.
    fn validate_frame(&self, frame: &PitchFrame) -> [Option<(f64, f32)>; MAX_VOICES] {
        let mut out = [None; MAX_VOICES];
        let max = self.config.max_voices as usize;
        let mut n = 0;
        for v in frame.voices() {
            if n >= max {
                break;
            }
            let Some((midi_f, conf)) = self.validate_voice(v) else {
                continue;
            };
            let Some(midi) = round_midi(midi_f) else {
                continue;
            };
            let existing = out[..n]
                .iter_mut()
                .find(|e| e.is_some_and(|(m, _)| round_midi(m) == Some(midi)));
            match existing {
                Some(slot) => {
                    if let Some((_, c)) = slot {
                        if conf > *c {
                            *slot = Some((midi_f, conf));
                        }
                    }
                }
                None => {
                    out[n] = Some((midi_f, conf));
                    n += 1;
                }
            }
        }
        out
    }

    fn validate_voice(&self, v: &PitchVoice) -> Option<(f64, f32)> {
        if !v.confidence.is_finite() || v.confidence < self.config.min_confidence {
            return None;
        }
        freq_to_note(
            v.frequency_hz,
            self.config.a4_hz,
            self.config.accidental_style,
        )?;
        let midi_f = hz_to_midi_f64(v.frequency_hz, self.config.a4_hz)?;
        Some((midi_f, v.confidence.clamp(0.0, 1.0)))
    }

    /// Closes the least confident active voices (then oldest candidates) down to
    /// `config.max_voices`; keeps the mono fast path's survivor in slot 0.
    fn enforce_max_voices(&mut self, prev_t: f64, history: &mut NoteHistory) {
        let max = self.config.max_voices as usize;
        let mut count = self.slots.iter().filter(|s| !s.is_idle()).count();
        while count > max {
            let victim = self
                .slots
                .iter()
                .enumerate()
                .filter_map(|(i, s)| match &s.state {
                    SlotState::Active(a) => Some((i, 0u8, a.stats.avg_confidence(), a.start_sec)),
                    SlotState::Candidate(c) => Some((i, 1u8, 0.0, c.start_sec)),
                    SlotState::Idle => None,
                })
                .min_by(|a, b| {
                    a.1.cmp(&b.1)
                        .then(a.2.total_cmp(&b.2))
                        .then(a.3.total_cmp(&b.3))
                })
                .map(|(i, _, _, _)| i);
            let Some(i) = victim else {
                break;
            };
            if let SlotState::Active(act) = &self.slots[i].state {
                history.close_event(act.id, prev_t);
            }
            self.slots[i].state = SlotState::Idle;
            self.slots[i].median.clear();
            count -= 1;
        }

        if max == 1 {
            if let Some(j) = self.slots.iter().position(|s| !s.is_idle()) {
                self.slots.swap(0, j);
            }
        }
    }

    fn process_poly(
        &mut self,
        valid: &[Option<(f64, f32)>; MAX_VOICES],
        prev_t: f64,
        t: f64,
        history: &mut NoteHistory,
    ) {
        let hyst = self.config.hysteresis_semitones();
        let mut used = [false; MAX_VOICES];
        let mut matched = [false; MAX_VOICES];

        // Pass 1: match active slots first, then candidates, to the nearest voice.
        for want_active in [true, false] {
            for i in 0..MAX_VOICES {
                let slot_midi = match (&self.slots[i].state, want_active) {
                    (SlotState::Active(a), true) => a.midi,
                    (SlotState::Candidate(c), false) => c.midi,
                    _ => continue,
                };
                let mut best: Option<(usize, f64)> = None;
                for (vi, voice) in valid.iter().enumerate() {
                    let Some((midi_f, _)) = voice else {
                        continue;
                    };
                    if used[vi] {
                        continue;
                    }
                    let dist = (midi_f - slot_midi as f64).abs();
                    if dist < hyst && best.is_none_or(|(_, d)| dist < d) {
                        best = Some((vi, dist));
                    }
                }
                if let Some((vi, _)) = best {
                    used[vi] = true;
                    matched[i] = true;
                    let (midi_f, conf) = valid[vi].unwrap();
                    self.handle_valid(i, t, midi_f, conf, history);
                }
            }
        }

        // Pass 2: unmatched voices start new candidates in idle slots.
        let mut non_idle = self.slots.iter().filter(|s| !s.is_idle()).count();
        let min_dur = self.config.min_note_duration_sec();
        for (vi, voice) in valid.iter().enumerate() {
            if used[vi] {
                continue;
            }
            let Some((midi_f, conf)) = voice else {
                continue;
            };
            if non_idle >= self.config.max_voices as usize {
                break;
            }
            let Some(i) = self.slots.iter().position(|s| s.is_idle()) else {
                break;
            };
            let Some(c) = round_midi(*midi_f) else {
                continue;
            };
            let cand = Candidate::new(c, t, *midi_f, *conf, hyst);
            let slot = &mut self.slots[i];
            slot.median.push(*midi_f);
            if min_dur == 0.0 {
                let id = self.next_id;
                self.next_id += 1;
                slot.state = SlotState::Active(confirm_candidate(id, cand, t, history));
            } else {
                slot.state = SlotState::Candidate(cand);
            }
            matched[i] = true;
            non_idle += 1;
        }

        // Pass 3: slots that got no voice this frame start / advance their release.
        for i in 0..MAX_VOICES {
            if !matched[i] && !self.slots[i].is_idle() {
                self.handle_invalid(i, prev_t, t, history);
            }
        }
    }

    fn handle_invalid(&mut self, idx: usize, prev_t: f64, t: f64, history: &mut NoteHistory) {
        let slot = &mut self.slots[idx];
        match &mut slot.state {
            SlotState::Idle => {}
            SlotState::Candidate(_) => {
                slot.state = SlotState::Idle;
                slot.median.clear();
            }
            SlotState::Active(act) => {
                act.pending_candidate = None;
                let release_since = *act.release_since.get_or_insert(prev_t);
                if (t - release_since) + TIME_EPS_SEC >= self.config.release_hang_sec() {
                    let end_sec = act.last_valid_sec;
                    history.close_event(act.id, end_sec);
                    slot.state = SlotState::Idle;
                    slot.median.clear();
                }
            }
        }
    }

    fn handle_valid(
        &mut self,
        idx: usize,
        t: f64,
        midi_f: f64,
        conf: f32,
        history: &mut NoteHistory,
    ) {
        let hyst = self.config.hysteresis_semitones();
        let min_dur = self.config.min_note_duration_sec();
        let slot = &mut self.slots[idx];
        let m = slot.median.push(midi_f);
        let Some(c) = round_midi(m) else {
            return;
        };

        match &mut slot.state {
            SlotState::Idle => {
                let cand = Candidate::new(c, t, midi_f, conf, hyst);
                if (t - cand.start_sec) + TIME_EPS_SEC >= min_dur {
                    let id = self.next_id;
                    self.next_id += 1;
                    slot.state = SlotState::Active(confirm_candidate(id, cand, t, history));
                } else {
                    slot.state = SlotState::Candidate(cand);
                }
            }
            SlotState::Candidate(cand) => {
                if c == cand.midi {
                    cand.stats.push_if_consistent(c, midi_f, conf, hyst);
                } else {
                    *cand = Candidate::new(c, t, midi_f, conf, hyst);
                }
                if (t - cand.start_sec) + TIME_EPS_SEC >= min_dur {
                    let SlotState::Candidate(cand) =
                        std::mem::replace(&mut slot.state, SlotState::Idle)
                    else {
                        unreachable!();
                    };
                    let id = self.next_id;
                    self.next_id += 1;
                    slot.state = SlotState::Active(confirm_candidate(id, cand, t, history));
                }
            }
            SlotState::Active(act) => {
                act.release_since = None;
                let stay = (m - act.midi as f64).abs() < hyst || c == act.midi;
                if stay {
                    act.pending_candidate = None;
                    act.last_valid_sec = t;
                    act.stats.push_if_consistent(act.midi, midi_f, conf, hyst);
                    history.update_event(
                        act.id,
                        t,
                        act.stats.avg_cents(),
                        act.stats.avg_confidence(),
                    );
                } else {
                    let cand = match &mut act.pending_candidate {
                        Some(existing) if existing.midi == c => {
                            existing.stats.push_if_consistent(c, midi_f, conf, hyst);
                            existing
                        }
                        slot => {
                            *slot = Some(Candidate::new(c, t, midi_f, conf, hyst));
                            slot.as_mut().unwrap()
                        }
                    };
                    if (t - cand.start_sec) + TIME_EPS_SEC >= min_dur {
                        let prev_end = act.last_valid_sec;
                        let cand = act.pending_candidate.take().unwrap();
                        history.close_event(act.id, prev_end);
                        let id = self.next_id;
                        self.next_id += 1;
                        let next_act = confirm_candidate(id, cand, t, history);
                        slot.state = SlotState::Active(next_act);
                    }
                }
            }
        }
    }
}

fn confirm_candidate(id: u64, cand: Candidate, t: f64, history: &mut NoteHistory) -> Active {
    history.begin_event(NoteEvent {
        id,
        midi: cand.midi,
        start_sec: cand.start_sec,
        end_sec: t,
        avg_cents: cand.stats.avg_cents(),
        confidence: cand.stats.avg_confidence(),
        is_active: true,
    });
    Active {
        id,
        midi: cand.midi,
        start_sec: cand.start_sec,
        last_valid_sec: t,
        stats: cand.stats,
        pending_candidate: None,
        release_since: None,
    }
}

fn sanitize_sample_rate(sr: f32) -> f64 {
    if sr.is_finite() && sr > 0.0 {
        sr as f64
    } else {
        FALLBACK_SAMPLE_RATE
    }
}

fn round_midi(m: f64) -> Option<u8> {
    let r = m.round();
    (0.0..=127.0).contains(&r).then_some(r as u8)
}

#[cfg(test)]
mod tests {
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
        assert!(!evs[0].is_active);
        assert!(evs[1].is_active);
        for ev in evs {
            assert!(ev.start_sec.is_finite() && ev.end_sec.is_finite());
            assert!(ev.end_sec >= ev.start_sec);
            assert!(ev.avg_cents.is_finite());
            assert!(ev.confidence.is_finite() && (0.0..=1.0).contains(&ev.confidence));
        }
        assert!(evs[0].id < evs[1].id);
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
}
