//! UI-thread audition playback for clicked notes.
//!
//! `trigger()` builds the sample buffer (UI thread only, may allocate), and
//! `pump()` streams it to the audio thread through a lock-free `rtrb::Producer`.
//! The audio thread only pops from the matching consumer in `process_channels()`.

use crate::clip::LoadedClip;
use notefy_dsp::{midi_to_hz, NoteEvent};

/// Capacity of the plugin's audition ring (≈1.4 s at 48 kHz).
pub const AUDITION_RING_CAPACITY: usize = 65_536;

/// Click-free taper applied to both ends of every audition buffer.
const FADE_SEC: f32 = 0.005;
/// Fallback reference-tone length bounds, in seconds.
const MIN_TONE_SEC: f64 = 0.15;
const MAX_TONE_SEC: f64 = 2.0;
/// Fallback tone level, leaving headroom when summed with the dry signal.
const TONE_GAIN: f32 = 0.2;

/// Pre-renders one note at a time and streams it to the audio thread.
#[derive(Default)]
pub struct AuditionPlayer {
    pending: Vec<f32>,
    cursor: usize,
}

impl AuditionPlayer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Queue a note: slice the loaded clip when present, otherwise synthesize a
    /// reference tone at the note's (cents-corrected) pitch.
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

        self.pending.clear();
        self.cursor = 0;
        match clip {
            Some(clip) => self.render_clip(&event, clip, host_rate),
            None => self.render_tone(&event, host_rate, a4_hz),
        }
    }

    /// Stream as much of the pending buffer as the ring can take; leftovers
    /// continue on the next UI frame.
    pub fn pump(&mut self, tx: &mut rtrb::Producer<f32>) {
        while self.cursor < self.pending.len() && tx.push(self.pending[self.cursor]).is_ok() {
            self.cursor += 1;
        }
        if self.cursor == self.pending.len() {
            self.pending.clear();
            self.cursor = 0;
        }
    }

    pub fn is_playing(&self) -> bool {
        self.cursor < self.pending.len()
    }

    fn render_clip(&mut self, event: &NoteEvent, clip: &LoadedClip, host_rate: f32) {
        if clip.samples.is_empty() || !clip.sample_rate.is_finite() || clip.sample_rate <= 0.0 {
            return;
        }
        let start_sec = event.start_sec.max(0.0);
        let end_sec = event.end_sec.max(start_sec);
        let duration = end_sec - start_sec;
        if !duration.is_finite() || duration <= 0.0 {
            return;
        }

        let clip_rate = f64::from(clip.sample_rate);
        let src_start = start_sec * clip_rate;
        if src_start >= clip.samples.len() as f64 {
            return;
        }
        let last = clip.samples.len() - 1;
        let src_end = (end_sec * clip_rate).min(last as f64);
        let out_len = (duration * f64::from(host_rate)).round() as usize;
        if out_len == 0 {
            return;
        }

        // Linear interpolation: one source step per host sample, scaled by the rate ratio.
        let step = clip_rate / f64::from(host_rate);
        self.pending.reserve(out_len);
        for i in 0..out_len {
            let pos = (src_start + i as f64 * step).min(src_end);
            let idx = pos.floor() as usize;
            let next = (idx + 1).min(last);
            let frac = (pos - idx as f64) as f32;
            let sample = clip.samples[idx] + (clip.samples[next] - clip.samples[idx]) * frac;
            self.pending.push(sample * fade(i, out_len, host_rate));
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
        if !freq.is_finite() || freq <= 0.0 {
            return;
        }

        let out_len = (duration * f64::from(host_rate)).round() as usize;
        if out_len == 0 {
            return;
        }
        self.pending.reserve(out_len);
        let step = std::f32::consts::TAU * freq / host_rate;
        for i in 0..out_len {
            let sample = (step * i as f32).sin() * TONE_GAIN;
            self.pending.push(sample * fade(i, out_len, host_rate));
        }
    }
}

/// Raised-cosine (cosine) fade envelope: 0 at the first/last sample, 1 once
/// `FADE_SEC` has elapsed.
fn fade(index: usize, len: usize, sample_rate: f32) -> f32 {
    if len < 2 {
        return 0.0;
    }
    let fade_len = (FADE_SEC * sample_rate) as usize;
    if fade_len == 0 {
        return 1.0;
    }
    let edge = index.min(len - 1 - index).min(fade_len);
    if edge >= fade_len {
        1.0
    } else {
        0.5 - 0.5 * (std::f32::consts::PI * edge as f32 / fade_len as f32).cos()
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
    fn audition_clip_slice_matches_duration_and_fades_edges() {
        let clip = make_clip(SR, 48_000);
        let mut player = AuditionPlayer::new();
        player.trigger(note(0.1, 0.6), Some(&clip), SR, 440.0);

        assert!(player.is_playing());
        assert_near_count(player.pending.len(), 24_000);
        assert!(player
            .pending
            .iter()
            .all(|s| s.is_finite() && s.abs() <= 1.0));

        let first = player.pending[0].abs();
        let last = player.pending.last().unwrap().abs();
        assert!(first < 1e-3, "missing fade-in: {first}");
        assert!(last < 1e-3, "missing fade-out: {last}");

        // A 24 kHz clip on a 48 kHz host is linearly resampled to twice the length.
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

        // Negative start clamps to 0; an end past the clip clamps to its last sample.
        let clip = make_clip(SR, 48_000);
        player.trigger(note(-1.0, 1.5), Some(&clip), SR, 440.0);
        assert_near_count(player.pending.len(), 72_000);
        assert!(player
            .pending
            .iter()
            .all(|s| s.is_finite() && s.abs() <= 1.0));
    }
}
