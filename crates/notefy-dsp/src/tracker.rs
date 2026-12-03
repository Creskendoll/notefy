//! Temporal stabilization of `PitchFrame` / `PitchEstimate` input into `NoteEvent`s.

use crate::history::NoteHistory;
use crate::note::hz_to_midi_f64;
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
        self.a4_hz = if self.a4_hz.is_finite() && self.a4_hz > 0.0 {
            self.a4_hz
        } else {
            def.a4_hz
        };
        self.hysteresis_cents = if self.hysteresis_cents.is_finite() {
            self.hysteresis_cents.clamp(0.0, 100.0)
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

        self.enforce_max_voices(history);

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
        let midi_f = hz_to_midi_f64(v.frequency_hz, self.config.a4_hz)?;
        if !(0.0..=127.0).contains(&midi_f.round()) {
            return None;
        }
        Some((midi_f, v.confidence.clamp(0.0, 1.0)))
    }

    /// Closes the oldest candidates, then the least confident active voices, down to
    /// `config.max_voices`; keeps the mono fast path's survivor in slot 0.
    fn enforce_max_voices(&mut self, history: &mut NoteHistory) {
        let max = self.config.max_voices as usize;
        let mut count = self.slots.iter().filter(|s| !s.is_idle()).count();
        while count > max {
            let victim = self
                .slots
                .iter()
                .enumerate()
                .filter_map(|(i, s)| match &s.state {
                    SlotState::Candidate(c) => Some((i, 0u8, 0.0, c.start_sec)),
                    SlotState::Active(a) => Some((i, 1u8, a.stats.avg_confidence(), a.start_sec)),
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
                history.close_event(act.id, act.last_valid_sec);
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
                slot.state =
                    SlotState::Active(confirm_candidate(&mut self.next_id, cand, t, history));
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
                    slot.state =
                        SlotState::Active(confirm_candidate(&mut self.next_id, cand, t, history));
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
                    slot.state =
                        SlotState::Active(confirm_candidate(&mut self.next_id, cand, t, history));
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
                        let next_act = confirm_candidate(&mut self.next_id, cand, t, history);
                        slot.state = SlotState::Active(next_act);
                    }
                }
            }
        }
    }
}

fn confirm_candidate(
    next_id: &mut u64,
    cand: Candidate,
    t: f64,
    history: &mut NoteHistory,
) -> Active {
    let id = (*next_id).max(history.next_free_id());
    *next_id = id + 1;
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
mod tests;
