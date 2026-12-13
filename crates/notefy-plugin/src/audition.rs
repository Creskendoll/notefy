//! UI-thread audition playback for clicked notes.
//!
//! `trigger()` builds the sample buffer (UI thread only, may allocate), and
//! `pump()` streams it to the audio thread through a lock-free `rtrb::Producer`.
//! The audio thread only pops from the matching consumer in `process_channels()`.

use crate::clip::LoadedClip;
use notefy_dsp::{midi_to_hz, NoteEvent};

/// Capacity of the plugin's audition ring (≈1.4 s at 48 kHz).
pub const AUDITION_RING_CAPACITY: usize = 65_536;

/// Sequence playback keeps at most this much audio buffered ahead of the
/// playhead, so stop/seek stays responsive.
pub const PLAYBACK_LOOKAHEAD_SEC: f64 = 0.250;
/// Settings preview tone length for the noise gate.
pub const GATE_PREVIEW_DURATION_SEC: f64 = 0.200;
/// Bounds of the linear gain used by the noise-gate preview.
pub const GATE_PREVIEW_MIN_GAIN: f32 = 0.0001;
pub const GATE_PREVIEW_MAX_GAIN: f32 = 0.25;

/// Trailing silence generated after the last note before playback stops.
const PLAYBACK_TAIL_SEC: f64 = 0.050;
/// Starting at or after `end_sec - PLAYBACK_WRAP_EPS_SEC` wraps to zero.
const PLAYBACK_WRAP_EPS_SEC: f64 = 0.010;

/// Click-free taper applied to both ends of every audition buffer.
const FADE_SEC: f32 = 0.005;
/// Fallback reference-tone length bounds, in seconds.
const MIN_TONE_SEC: f64 = 0.15;
const MAX_TONE_SEC: f64 = 2.0;
/// Fallback tone level, leaving headroom when summed with the dry signal.
const TONE_GAIN: f32 = 0.2;

/// One sequence note with its pitch resolved up front, so the sample loop
/// never calls `powf`.
#[derive(Clone, Copy)]
struct PrecomputedNote {
    start_sec: f64,
    end_sec: f64,
    freq_hz: f32,
}

/// Streaming state for polyphonic timeline playback.
#[derive(Default)]
struct SequencePlayer {
    /// Sorted by `start_sec`.
    notes: Vec<PrecomputedNote>,
    /// Notes overlapping the current pump window, rebuilt once per call.
    active_buf: Vec<PrecomputedNote>,
    sample_rate: f32,
    /// Samples generated so far (also the absolute timeline cursor).
    cursor: usize,
    end_sec: f64,
    active: bool,
}

/// Pre-renders one note at a time and streams it to the audio thread.
#[derive(Default)]
pub struct AuditionPlayer {
    pending: Vec<f32>,
    cursor: usize,
    sequence: SequencePlayer,
}

impl AuditionPlayer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Queue an isolated reference tone at the note's (cents-corrected) pitch.
    /// The clip supplies a fallback sample rate only.
    pub fn trigger(
        &mut self,
        event: NoteEvent,
        clip: Option<&LoadedClip>,
        host_sample_rate: f32,
        a4_hz: f32,
    ) {
        let host_rate = if host_sample_rate.is_finite() && host_sample_rate > 0.0 {
            host_sample_rate
        } else {
            clip.map_or(48_000.0, |clip| clip.sample_rate)
        };

        self.stop_sequence();
        self.render_tone(&event, host_rate, a4_hz);
    }

    /// Stream as much of the pending buffer or active sequence as the ring can
    /// take; leftovers continue on the next UI frame.
    pub fn pump(&mut self, tx: &mut rtrb::Producer<f32>) {
        if self.sequence.active {
            self.pump_sequence(tx);
            return;
        }
        while self.cursor < self.pending.len() && tx.push(self.pending[self.cursor]).is_ok() {
            self.cursor += 1;
        }
        if self.cursor == self.pending.len() {
            self.pending.clear();
            self.cursor = 0;
        }
    }

    pub fn is_playing(&self) -> bool {
        self.cursor < self.pending.len() || self.sequence.active
    }

    /// Start streaming playback from `start_sec`. Returns `false` when there is
    /// nothing to play or the sample rate is unusable.
    pub fn start_sequence(
        &mut self,
        events: &[NoteEvent],
        start_sec: f64,
        sample_rate: f32,
        a4_hz: f32,
    ) -> bool {
        let end_sec = events
            .iter()
            .filter(|ev| playable_event(ev))
            .map(|ev| ev.end_sec)
            .fold(f64::NEG_INFINITY, f64::max);
        if !sample_rate.is_finite() || sample_rate <= 0.0 || !end_sec.is_finite() {
            return false;
        }

        let mut start = if start_sec.is_finite() && start_sec > 0.0 {
            start_sec
        } else {
            0.0
        };
        if start >= end_sec - PLAYBACK_WRAP_EPS_SEC {
            start = 0.0;
        }

        let a4_hz = if a4_hz.is_finite() && a4_hz > 0.0 {
            a4_hz
        } else {
            440.0
        };

        self.pending.clear();
        self.cursor = 0;
        self.sequence.notes.clear();
        self.sequence.active_buf.clear();
        self.sequence.notes.extend(events.iter().filter_map(|ev| {
            if !playable_event(ev) {
                return None;
            }
            let cents = if ev.avg_cents.is_finite() {
                ev.avg_cents
            } else {
                0.0
            };
            let freq_hz = midi_to_hz(ev.midi as f32 + cents / 100.0, a4_hz);
            (freq_hz.is_finite() && freq_hz > 0.0).then_some(PrecomputedNote {
                start_sec: ev.start_sec,
                end_sec: ev.end_sec,
                freq_hz,
            })
        }));
        // Stable sort keeps simultaneous notes in their original order.
        self.sequence
            .notes
            .sort_by(|a, b| a.start_sec.total_cmp(&b.start_sec));
        self.sequence.sample_rate = sample_rate;
        self.sequence.end_sec = end_sec;
        self.sequence.cursor = (start * f64::from(sample_rate)).round() as usize;
        self.sequence.active = true;
        true
    }

    pub fn stop_sequence(&mut self) {
        self.sequence.active = false;
        self.sequence.notes.clear();
        self.sequence.active_buf.clear();
        self.sequence.cursor = 0;
    }

    pub fn is_sequence_playing(&self) -> bool {
        self.sequence.active
    }

    /// Playhead position of the audio the listener has actually reached, given
    /// how many generated samples are still queued in the ring.
    pub fn sequence_playhead_sec(&self, ring_slots_occupied: usize) -> Option<f64> {
        if !self.sequence.active {
            return None;
        }
        let heard = self.sequence.cursor.saturating_sub(ring_slots_occupied) as f64
            / f64::from(self.sequence.sample_rate);
        Some(heard.clamp(0.0, self.sequence.end_sec))
    }

    /// Play a sine tone at `a4_hz` for exactly `duration_ms` (no minimum-length
    /// clamp), at the shared audition level.
    pub fn trigger_duration_preview(&mut self, duration_ms: f32, sample_rate: f32, a4_hz: f32) {
        self.render_preview(
            f64::from(duration_ms) / 1000.0,
            TONE_GAIN,
            sample_rate,
            a4_hz,
        );
    }

    /// Play a 200 ms sine tone at `a4_hz` with the noise gate's linear gain.
    pub fn trigger_gate_preview(&mut self, noise_gate_db: f32, sample_rate: f32, a4_hz: f32) {
        let gain = if noise_gate_db.is_finite() {
            10_f32
                .powf(noise_gate_db / 20.0)
                .clamp(GATE_PREVIEW_MIN_GAIN, GATE_PREVIEW_MAX_GAIN)
        } else {
            GATE_PREVIEW_MIN_GAIN
        };
        self.render_preview(GATE_PREVIEW_DURATION_SEC, gain, sample_rate, a4_hz);
    }

    fn render_preview(&mut self, duration_sec: f64, gain: f32, sample_rate: f32, a4_hz: f32) {
        // Preview replaces any sequence audio so it stays audible on its own.
        self.stop_sequence();
        self.pending.clear();
        self.cursor = 0;
        let a4_hz = if a4_hz.is_finite() && a4_hz > 0.0 {
            a4_hz
        } else {
            440.0
        };
        self.render_sine(a4_hz, duration_sec, gain, sample_rate);
    }

    fn pump_sequence(&mut self, tx: &mut rtrb::Producer<f32>) {
        let capacity = tx.buffer().capacity();
        let sample_rate = f64::from(self.sequence.sample_rate);
        let lookahead = ((PLAYBACK_LOOKAHEAD_SEC * sample_rate) as usize).max(1);

        // One window per call: this call can generate at most `lookahead`
        // samples, so no note starting after it can be heard yet.
        let win_start = self.sequence.cursor as f64 / sample_rate;
        let win_end = (self.sequence.cursor + lookahead) as f64 / sample_rate;
        let hi = self
            .sequence
            .notes
            .partition_point(|n| n.start_sec <= win_end);
        self.sequence.active_buf.clear();
        self.sequence.active_buf.extend(
            self.sequence.notes[..hi]
                .iter()
                .copied()
                .filter(|n| n.end_sec > win_start),
        );
        // Cap this call to the window just built: `tx.slots()` drops as the
        // audio thread drains, so without this a preemption could push past it
        // and skip note attacks missing from `active_buf`.
        let window_end = self.sequence.cursor + lookahead;

        while self.sequence.active {
            if self.sequence.cursor >= window_end {
                break;
            }
            let occupied = capacity - tx.slots();
            if occupied >= lookahead {
                break;
            }
            let t = self.sequence.cursor as f64 / sample_rate;
            if t >= self.sequence.end_sec + PLAYBACK_TAIL_SEC {
                // Keep the sequence active until the queued tail is heard, so the
                // playhead tracks it instead of jumping back to zero early.
                if capacity - tx.slots() == 0 {
                    self.stop_sequence();
                }
                break;
            }

            let mut sum = 0.0_f32;
            let mut env_sum = 0.0_f32;
            for n in &self.sequence.active_buf {
                if !(n.start_sec <= t && t < n.end_sec) {
                    continue;
                }
                let local_t = t - n.start_sec;
                let phase = std::f64::consts::TAU * f64::from(n.freq_hz) * local_t;
                let env = fade_envelope(local_t, n.end_sec - n.start_sec, sample_rate);
                sum += phase.sin() as f32 * TONE_GAIN * env;
                env_sum += env;
            }
            // Normalize by active envelope sum rather than voice count so
            // overlapping note edges ramp gain smoothly instead of clicking.
            if env_sum > 1.0 {
                sum /= env_sum.sqrt();
            }
            if tx.push(sum.clamp(-1.0, 1.0)).is_err() {
                break;
            }
            self.sequence.cursor += 1;
        }
    }

    fn render_tone(&mut self, event: &NoteEvent, host_rate: f32, a4_hz: f32) {
        let raw = event.end_sec - event.start_sec;
        let duration = if raw.is_finite() && raw > 0.0 {
            raw
        } else {
            MIN_TONE_SEC
        }
        .clamp(MIN_TONE_SEC, MAX_TONE_SEC);

        let cents = if event.avg_cents.is_finite() {
            event.avg_cents
        } else {
            0.0
        };
        let a4_hz = if a4_hz.is_finite() && a4_hz > 0.0 {
            a4_hz
        } else {
            440.0
        };
        let freq = midi_to_hz(event.midi as f32 + cents / 100.0, a4_hz);
        self.render_sine(freq, duration, TONE_GAIN, host_rate);
    }

    /// Render one fixed-pitch tone; invalid inputs leave the buffer empty.
    fn render_sine(&mut self, freq_hz: f32, duration_sec: f64, gain: f32, sample_rate: f32) {
        self.pending.clear();
        self.cursor = 0;
        if !freq_hz.is_finite()
            || freq_hz <= 0.0
            || !duration_sec.is_finite()
            || duration_sec <= 0.0
            || !sample_rate.is_finite()
            || sample_rate <= 0.0
        {
            return;
        }

        let out_len = (duration_sec * f64::from(sample_rate)).round() as usize;
        if out_len == 0 {
            return;
        }
        let rate = f64::from(sample_rate);
        self.pending.reserve(out_len);
        let step = std::f64::consts::TAU * f64::from(freq_hz) / rate;
        for i in 0..out_len {
            let env = fade_envelope(i as f64 / rate, duration_sec, rate);
            self.pending
                .push((step * i as f64).sin() as f32 * gain * env);
        }
    }
}

/// Sequence events are synthesizable only with finite, increasing bounds;
/// anything else would turn the phase math into NaN.
fn playable_event(ev: &NoteEvent) -> bool {
    ev.start_sec.is_finite() && ev.end_sec.is_finite() && ev.end_sec > ev.start_sec
}

/// Raised-cosine taper over `min(5 ms, duration / 4)` at both ends of a note.
/// Returns 0 at the note edges and 1 outside the fade region.
fn fade_envelope(local_sec: f64, duration_sec: f64, sample_rate: f64) -> f32 {
    if !duration_sec.is_finite()
        || duration_sec <= 0.0
        || !sample_rate.is_finite()
        || sample_rate <= 0.0
    {
        return 0.0;
    }
    let fade_sec = (f64::from(FADE_SEC)).min(duration_sec * 0.25);
    if fade_sec <= 0.0 {
        return 1.0;
    }
    let edge = local_sec.min(duration_sec - local_sec);
    if edge <= 0.0 {
        0.0
    } else if edge >= fade_sec {
        1.0
    } else {
        (0.5 - 0.5 * (std::f64::consts::PI * edge / fade_sec).cos()) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn make_clip(rate: f32, samples: usize) -> LoadedClip {
        LoadedClip {
            name: "test".to_owned(),
            sample_rate: rate,
            samples: vec![1.0; samples],
        }
    }

    fn note(start_sec: f64, end_sec: f64) -> NoteEvent {
        NoteEvent {
            id: 1,
            midi: 69,
            start_sec,
            end_sec,
            avg_cents: 0.0,
            confidence: 0.9,
            is_active: false,
        }
    }

    fn assert_near_count(actual: usize, expected: usize) {
        assert!(
            (actual as i64 - expected as i64).abs() <= 1,
            "expected ~{expected} samples, got {actual}"
        );
    }

    #[test]
    fn audition_synth_is_isolated_from_loaded_clip() {
        // A constant clip makes any leaked clip slice easy to distinguish from the tone.
        let clip = make_clip(SR, 48_000);
        let mut player = AuditionPlayer::new();
        player.trigger(note(0.1, 0.6), Some(&clip), SR, 440.0);

        assert!(player.is_playing());
        assert_near_count(player.pending.len(), 24_000);
        assert!(player
            .pending
            .iter()
            .all(|s| s.is_finite() && s.abs() <= TONE_GAIN + 1e-6));
        assert!(player.pending.iter().any(|s| *s < -0.05));
        assert!(player.pending.iter().any(|s| *s > 0.05));

        let first = player.pending[0].abs();
        let last = player.pending.last().unwrap().abs();
        assert!(first < 1e-3, "missing fade-in: {first}");
        assert!(last < 1e-3, "missing fade-out: {last}");

        let with_clip = player.pending.clone();
        player.trigger(note(0.1, 0.6), None, SR, 440.0);
        assert_eq!(player.pending, with_clip);

        // The clip sample rate does not affect the rendered length.
        let low = make_clip(24_000.0, 24_000);
        player.trigger(note(0.0, 0.5), Some(&low), SR, 440.0);
        assert_near_count(player.pending.len(), 24_000);

        // The whole buffer fits in the production-sized ring.
        let (mut tx, mut rx) = rtrb::RingBuffer::new(AUDITION_RING_CAPACITY);
        player.pump(&mut tx);
        assert!(!player.is_playing());
        assert_eq!((0..24_000).filter(|_| rx.pop().is_ok()).count(), 24_000);
    }

    #[test]
    fn audition_fallback_synth_produces_440hz_finite_samples() {
        let mut player = AuditionPlayer::new();
        player.trigger(note(0.0, 0.5), None, SR, 440.0);

        let n = player.pending.len();
        assert_near_count(n, 24_000);
        assert!(player
            .pending
            .iter()
            .all(|s| s.is_finite() && (-1.0..=1.0).contains(s)));

        // Skip the fades and count upward zero crossings: 440 Hz over 0.4 s ≈ 176 cycles.
        let steady = &player.pending[2_400..n - 2_400];
        let crossings = steady
            .windows(2)
            .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
            .count();
        let expected = 440.0 * (steady.len() as f32 / SR);
        assert!(
            (crossings as f32 - expected).abs() <= 2.0,
            "expected ~{expected} upward crossings, got {crossings}"
        );
    }

    #[test]
    fn audition_pump_streams_across_frames_under_ring_backpressure() {
        let (mut tx, mut rx) = rtrb::RingBuffer::new(1_000);
        let mut player = AuditionPlayer::new();
        player.trigger(note(0.0, 0.5), None, SR, 440.0);
        let total = player.pending.len();
        let mut received = Vec::with_capacity(total);

        // Each pump only fills the small ring; the rest must continue after draining.
        while player.is_playing() {
            player.pump(&mut tx);
            while let Ok(sample) = rx.pop() {
                received.push(sample);
            }
        }
        while let Ok(sample) = rx.pop() {
            received.push(sample);
        }

        assert_eq!(received.len(), total);
        assert!(received
            .iter()
            .all(|s| s.is_finite() && (-1.0..=1.0).contains(s)));
    }

    const RATES: [f32; 3] = [44_100.0, 48_000.0, 96_000.0];

    fn peak(buf: &[f32]) -> f32 {
        buf.iter().fold(0.0_f32, |max, s| max.max(s.abs()))
    }

    fn render_sequence(
        events: &[NoteEvent],
        start_sec: f64,
        rate: f32,
    ) -> (Vec<f32>, AuditionPlayer) {
        let (mut tx, mut rx) = rtrb::RingBuffer::new(AUDITION_RING_CAPACITY);
        let mut player = AuditionPlayer::new();
        assert!(player.start_sequence(events, start_sec, rate, 440.0));
        let mut out = Vec::new();
        while player.is_sequence_playing() {
            player.pump(&mut tx);
            while let Ok(sample) = rx.pop() {
                out.push(sample);
            }
        }
        while let Ok(sample) = rx.pop() {
            out.push(sample);
        }
        (out, player)
    }

    #[test]
    fn duration_preview_exact_20ms_and_10ms_fade() {
        let mut player = AuditionPlayer::new();
        player.trigger_duration_preview(20.0, SR, 440.0);
        assert_eq!(player.pending.len(), 960);
        assert_eq!(player.pending[0], 0.0);
        assert!(player.pending[959].abs() < 1e-3);
        assert!((peak(&player.pending) - TONE_GAIN).abs() <= 0.005);
        // 5 ms fade at 48 kHz means the first 240 samples are attenuated.
        assert!(player.pending[..240].iter().all(|s| s.abs() <= TONE_GAIN));

        player.trigger_duration_preview(10.0, SR, 440.0);
        assert_eq!(player.pending.len(), 480);
        assert_eq!(player.pending[0], 0.0);
        assert!(player.pending[479].abs() < 1e-3);
        // 10 ms notes fade over 2.5 ms; full level is reached before the middle.
        let middle = &player.pending[230..250];
        assert!((peak(middle) - TONE_GAIN).abs() <= 0.005);
        assert!(player.pending[60].abs() < TONE_GAIN);
    }

    #[test]
    fn duration_preview_rejects_invalid_inputs() {
        for (duration_ms, rate) in [
            (f32::NAN, SR),
            (0.0, SR),
            (-5.0, SR),
            (20.0, 0.0),
            (20.0, -48_000.0),
            (20.0, f32::NAN),
            (20.0, f32::INFINITY),
        ] {
            let mut player = AuditionPlayer::new();
            player.trigger_duration_preview(duration_ms, rate, 440.0);
            assert!(player.pending.is_empty(), "{duration_ms} ms at {rate} Hz");
            assert!(!player.is_playing());
        }
    }

    #[test]
    fn gate_preview_amplitude_matches_db() {
        let mut player = AuditionPlayer::new();
        player.trigger_gate_preview(-20.0, SR, 440.0);
        assert_near_count(player.pending.len(), 9_600);
        assert!((peak(&player.pending) - 0.100).abs() <= 0.002);
        assert_eq!(player.pending[0], 0.0);
        assert!(player.pending[9_599].abs() < 1e-3);

        player.trigger_gate_preview(-50.0, SR, 440.0);
        assert_near_count(player.pending.len(), 9_600);
        assert!((peak(&player.pending) - 0.00316).abs() <= 0.0002);
    }

    #[test]
    fn gate_preview_clamps_extremes() {
        for db in [-80.0, -200.0, 0.0, 100.0, f32::NEG_INFINITY, f32::NAN] {
            let mut player = AuditionPlayer::new();
            player.trigger_gate_preview(db, SR, 440.0);
            let level = peak(&player.pending);
            assert!(level.is_finite(), "{db} dB produced non-finite audio");
            assert!(level >= GATE_PREVIEW_MIN_GAIN * 0.99, "{db} dB: {level}");
            assert!(level <= GATE_PREVIEW_MAX_GAIN * 1.01, "{db} dB: {level}");
            assert!(player.pending.iter().all(|s| s.is_finite()));
        }
    }

    #[test]
    fn sequence_single_note_matches_audition_pitch_and_gain() {
        for rate in RATES {
            let (buf, player) = render_sequence(&[note(0.0, 0.5)], 0.0, rate);
            assert!(!player.is_sequence_playing());
            assert!(player.sequence_playhead_sec(0).is_none());

            let sr = f64::from(rate);
            assert_near_count(buf.len(), ((0.5 + PLAYBACK_TAIL_SEC) * sr) as usize);
            assert_eq!(buf[0], 0.0);
            assert!(buf.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
            assert!(
                (peak(&buf) - TONE_GAIN).abs() <= 0.005,
                "peak {} at {rate} Hz",
                peak(&buf)
            );

            let from = (0.010 * sr) as usize;
            let to = (0.490 * sr) as usize;
            let crossings = buf[from..to]
                .windows(2)
                .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
                .count();
            let expected = 440.0 * (to - from) as f64 / sr;
            assert!(
                (crossings as f64 - expected).abs() <= 2.0,
                "expected ~{expected} crossings at {rate} Hz, got {crossings}"
            );

            // The tone spans 0.5 s; the rest is the auto-stop tail.
            let audible_end = buf.iter().rposition(|s| s.abs() > 1e-3).unwrap();
            let tone_sec = (audible_end as f64 + 1.0) / sr;
            assert!(
                (tone_sec - 0.5).abs() <= 0.002,
                "tone ended at {tone_sec} s at {rate} Hz"
            );
        }
    }

    #[test]
    fn sequence_8_voices_never_clips_or_emits_nan() {
        let chord: Vec<NoteEvent> = [60_u8, 64, 67, 71, 72, 76, 79, 83]
            .into_iter()
            .map(|midi| NoteEvent {
                midi,
                ..note(0.0, 1.0)
            })
            .collect();
        for rate in RATES {
            let (buf, _) = render_sequence(&chord, 0.0, rate);
            assert!(!buf.is_empty());
            assert!(buf.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
            assert!(peak(&buf) > 0.05, "silent chord at {rate} Hz");
        }
    }

    #[test]
    fn sequence_overlapping_voice_edges_have_no_step_clicks() {
        // Place the second voice's onset and offset right on peaks of the 440 Hz voice.
        let events = [
            note(0.0, 1.0),
            NoteEvent {
                midi: 76,
                ..note(110.25 / 440.0, 330.25 / 440.0)
            },
        ];
        for rate in RATES {
            let (buf, _) = render_sequence(&events, 0.0, rate);
            let max_delta = buf
                .windows(2)
                .fold(0.0_f32, |m, w| m.max((w[1] - w[0]).abs()));
            // Smooth 440 Hz + 659 Hz sines stay well below a step jump (~0.059).
            let max_smooth_slope = TONE_GAIN * std::f32::consts::TAU * (440.0 + 660.0) / rate;
            assert!(
                max_delta < max_smooth_slope,
                "step discontinuity {max_delta} >= {max_smooth_slope} at {rate} Hz"
            );
        }
    }

    #[test]
    fn sequence_skips_non_finite_event_bounds() {
        let invalid = [
            NoteEvent {
                start_sec: f64::NEG_INFINITY,
                end_sec: 1.0,
                ..note(0.0, 1.0)
            },
            NoteEvent {
                start_sec: 0.0,
                end_sec: f64::INFINITY,
                ..note(0.0, 1.0)
            },
            NoteEvent {
                start_sec: f64::NAN,
                end_sec: 1.0,
                ..note(0.0, 1.0)
            },
            NoteEvent {
                start_sec: 0.0,
                end_sec: f64::NAN,
                ..note(0.0, 1.0)
            },
            NoteEvent {
                start_sec: 0.5,
                end_sec: 0.5,
                ..note(0.0, 1.0)
            },
        ];

        for rate in RATES {
            // Only invalid events: there is nothing to play.
            let mut player = AuditionPlayer::new();
            assert!(!player.start_sequence(&invalid, 0.0, rate, 440.0));

            // Mixed with a valid note: every queued sample stays finite.
            let mut events = invalid.to_vec();
            events.push(note(0.0, 0.5));
            let (buf, _) = render_sequence(&events, 0.0, rate);
            assert!(!buf.is_empty());
            assert!(buf.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        }
    }

    #[test]
    fn sequence_wraps_to_zero_at_end() {
        let events = [note(0.0, 4.0)];
        for rate in RATES {
            let mut player = AuditionPlayer::new();
            for start in [4.0, 4.5, 3.99] {
                assert!(player.start_sequence(&events, start, rate, 440.0));
                assert_eq!(player.sequence_playhead_sec(0), Some(0.0), "start {start}");
            }
            assert!(player.start_sequence(&events, 1.5, rate, 440.0));
            let playhead = player.sequence_playhead_sec(0).unwrap();
            assert!((playhead - 1.5).abs() < 1e-9, "playhead {playhead}");

            assert!(!player.start_sequence(&[], 0.0, rate, 440.0));
            assert!(!player.start_sequence(&events, 0.0, 0.0, 440.0));
        }
    }

    #[test]
    fn sequence_auto_stops_after_last_note() {
        for rate in RATES {
            let (buf, player) = render_sequence(&[note(0.0, 0.2)], 0.0, rate);
            assert!(!player.is_sequence_playing());
            let sr = f64::from(rate);
            assert_near_count(buf.len(), ((0.2 + PLAYBACK_TAIL_SEC) * sr) as usize);

            let tail_start = (0.2 * sr) as usize;
            assert!(buf[tail_start..].iter().all(|s| s.abs() < 1e-3));
        }
    }

    #[test]
    fn sequence_stays_active_until_queued_tail_drains() {
        let (mut tx, mut rx) = rtrb::RingBuffer::new(4_096);
        let mut player = AuditionPlayer::new();
        assert!(player.start_sequence(&[note(0.0, 0.01)], 0.0, SR, 440.0));

        // Generation reaches the end first; the ring still holds the tail.
        player.pump(&mut tx);
        let queued = 4_096 - tx.slots();
        assert!(queued > 0);
        assert!(player.is_sequence_playing());
        player.pump(&mut tx);
        assert!(player.is_sequence_playing());
        assert_eq!(4_096 - tx.slots(), queued, "draining must not generate");

        for _ in 0..queued / 2 {
            assert!(rx.pop().is_ok());
        }
        player.pump(&mut tx);
        assert!(player.is_sequence_playing());
        assert!(player.sequence_playhead_sec(4_096 - tx.slots()).is_some());

        while rx.pop().is_ok() {}
        player.pump(&mut tx);
        assert!(!player.is_sequence_playing());
        assert!(player.sequence_playhead_sec(0).is_none());
    }

    #[test]
    fn pump_sequence_3000_notes_stays_fast_and_finite() {
        let notes: Vec<NoteEvent> = (0..3_000)
            .map(|i| {
                let start = f64::from(i) * 0.2;
                note(start, start + 0.15)
            })
            .collect();
        let (mut tx, mut rx) = rtrb::RingBuffer::new(AUDITION_RING_CAPACITY);
        let mut player = AuditionPlayer::new();
        assert!(player.start_sequence(&notes, 0.0, SR, 440.0));

        let started = std::time::Instant::now();
        player.pump(&mut tx);
        let elapsed = started.elapsed();

        assert!(
            elapsed < std::time::Duration::from_millis(5),
            "lookahead chunk took {elapsed:?}"
        );
        let chunk: Vec<f32> = std::iter::from_fn(|| rx.pop().ok()).collect();
        assert_near_count(
            chunk.len(),
            (PLAYBACK_LOOKAHEAD_SEC * f64::from(SR)) as usize,
        );
        assert!(chunk.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        assert!(peak(&chunk) > 0.05, "silent first chunk");
    }

    #[test]
    fn pump_sequence_caps_one_call_to_built_window() {
        let (mut tx, mut rx) = rtrb::RingBuffer::new(AUDITION_RING_CAPACITY);
        let mut player = AuditionPlayer::new();
        assert!(player.start_sequence(&[note(0.0, 0.1), note(0.2, 0.3)], 0.0, SR, 440.0));

        // A live consumer is what made `tx.slots()` fall mid-call; the window
        // cap must hold no matter how fast the ring drains.
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let drain_stop = std::sync::Arc::clone(&stop);
        let drainer = std::thread::spawn(move || {
            while !drain_stop.load(std::sync::atomic::Ordering::Relaxed) {
                while rx.pop().is_ok() {}
            }
        });

        player.pump(&mut tx);
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        drainer.join().unwrap();

        let lookahead = (PLAYBACK_LOOKAHEAD_SEC * f64::from(SR)) as usize;
        assert_eq!(player.sequence.cursor, lookahead);
        assert!(player.is_sequence_playing());
    }

    #[test]
    fn sequence_lookahead_bounds_ring_occupancy() {
        let events = [note(0.0, 2.0)];
        for rate in RATES {
            let (mut tx, _rx) = rtrb::RingBuffer::new(AUDITION_RING_CAPACITY);
            let mut player = AuditionPlayer::new();
            assert!(player.start_sequence(&events, 0.0, rate, 440.0));
            player.pump(&mut tx);

            let occupied = AUDITION_RING_CAPACITY - tx.slots();
            let lookahead = (PLAYBACK_LOOKAHEAD_SEC * f64::from(rate)) as usize;
            assert_eq!(occupied, lookahead, "ring occupancy at {rate} Hz");
            let heard = player.sequence_playhead_sec(occupied).unwrap();
            assert!(heard.abs() < 1e-9, "heard {heard} at {rate} Hz");
        }
    }

    #[test]
    fn audition_sanitizes_nan_and_out_of_range_note_bounds() {
        let mut player = AuditionPlayer::new();

        // Non-finite bounds fall back to the minimum reference-tone length.
        player.trigger(note(f64::NAN, f64::NAN), None, SR, 440.0);
        assert_near_count(
            player.pending.len(),
            (MIN_TONE_SEC * f64::from(SR)) as usize,
        );
        assert!(player.pending.iter().all(|s| s.is_finite()));

        // Synth duration clamps to the 2 s maximum, even when a clip is loaded.
        let clip = make_clip(SR, 48_000);
        player.trigger(note(-1.0, 1.5), Some(&clip), SR, 440.0);
        assert_near_count(
            player.pending.len(),
            (MAX_TONE_SEC * f64::from(SR)) as usize,
        );
        assert!(player
            .pending
            .iter()
            .all(|s| s.is_finite() && s.abs() <= 1.0));
    }
}
