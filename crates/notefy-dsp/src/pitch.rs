//! Real-time-safe monophonic pitch detector (MPM with FFT-based NSDF + dual window).

use crate::multi_f0::MultiF0Workspace;
use crate::types::{PitchEstimate, PitchFrame, MAX_VOICES};
use realfft::num_complex::Complex;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use std::sync::Arc;

const DEFAULT_NOISE_GATE_DB: f32 = -50.0;
const GATE_HYSTERESIS_DB: f32 = 3.0;
const MIN_CLARITY: f32 = 0.3;
// 75 Hz sits safely below E2 (82.4 Hz) so guitar/bass E2–A2 stay on the low-latency short window
// and A2 (110 Hz) never oscillates across the short/long cutoff; A0–D2 use the long window.
const SHORT_ACCEPT_MIN_HZ: f32 = 75.0;
const SHORT_ACCEPT_MIN_CLARITY: f32 = 0.5;
const MPM_K: f32 = 0.9;
const OCTAVE_GUARD_RATIO: f32 = 0.85;
const OCTAVE_GUARD_MAX_HZ: f64 = 4200.0;
const MAX_DETECT_HZ: f64 = 4500.0;
const MIN_DETECT_HZ: f64 = 24.0;
const STEREO_CHUNK: usize = 256;

/// Pre-allocated FFT + NSDF scratch buffers for one analysis window length.
struct WindowWorkspace {
    win_len: usize,
    max_lag: usize,
    fft_len: usize,
    r2c: Arc<dyn RealToComplex<f32>>,
    c2r: Arc<dyn ComplexToReal<f32>>,
    time_buf: Vec<f32>,
    x_sq: Vec<f32>,
    spec_buf: Vec<Complex<f32>>,
    r2c_scratch: Vec<Complex<f32>>,
    c2r_scratch: Vec<Complex<f32>>,
    autocorr_buf: Vec<f32>,
    nsdf: Vec<f32>,
    peaks: Vec<(usize, f32)>,
}

impl WindowWorkspace {
    fn new(planner: &mut RealFftPlanner<f32>, win_len: usize) -> Self {
        let fft_len = win_len * 2;
        let max_lag = win_len / 2;
        let r2c = planner.plan_fft_forward(fft_len);
        let c2r = planner.plan_fft_inverse(fft_len);
        Self {
            win_len,
            max_lag,
            fft_len,
            time_buf: r2c.make_input_vec(),
            x_sq: vec![0.0; win_len],
            spec_buf: r2c.make_output_vec(),
            r2c_scratch: r2c.make_scratch_vec(),
            c2r_scratch: c2r.make_scratch_vec(),
            autocorr_buf: c2r.make_output_vec(),
            nsdf: vec![0.0; max_lag + 1],
            peaks: Vec::with_capacity(max_lag / 2 + 1),
            r2c,
            c2r,
        }
    }

    /// Run FFT-based NSDF + MPM peak picking on the last `win_len` samples of `ring`.
    /// Returns `(frequency_hz, clarity)` if a voiced peak with clarity >= `MIN_CLARITY` is found.
    fn analyze(&mut self, ring: &[f32], write_pos: usize, sample_rate: f32) -> Option<(f32, f32)> {
        let win_len = self.win_len;
        let (first, second) = ring_window(ring, write_pos, win_len);

        // Copy chronological window into time_buf[..win_len] and precompute x_sq before r2c mutates time_buf.
        let mut sum_sq = 0.0f64;
        for (i, &s) in first.iter().chain(second).enumerate() {
            self.time_buf[i] = s;
            let sq = s * s;
            self.x_sq[i] = sq;
            sum_sq += sq as f64;
        }
        self.time_buf[win_len..].fill(0.0);

        if sum_sq <= 1e-20 {
            return None;
        }

        // Autocorrelation via zero-padded real FFT -> |X|^2 -> IFFT.
        if self
            .r2c
            .process_with_scratch(
                &mut self.time_buf,
                &mut self.spec_buf,
                &mut self.r2c_scratch,
            )
            .is_err()
        {
            return None;
        }
        for c in &mut self.spec_buf {
            c.re = c.re * c.re + c.im * c.im;
            c.im = 0.0;
        }
        if self
            .c2r
            .process_with_scratch(
                &mut self.spec_buf,
                &mut self.autocorr_buf,
                &mut self.c2r_scratch,
            )
            .is_err()
        {
            return None;
        }

        // Compute NSDF(tau) = 2 * r(tau) / m(tau) using f64 recurrence to avoid drift.
        let inv_fft_len = 1.0 / self.fft_len as f64;
        let mut m = 2.0 * sum_sq;
        self.nsdf[0] = 1.0;
        for tau in 1..=self.max_lag {
            m -= self.x_sq[win_len - tau] as f64 + self.x_sq[tau - 1] as f64;
            self.nsdf[tau] = if m > 1e-20 {
                ((2.0 * self.autocorr_buf[tau] as f64 * inv_fft_len) / m).clamp(-1.0, 1.0) as f32
            } else {
                0.0
            };
        }

        self.pick_pitch(sample_rate as f64)
    }

    fn pick_pitch(&mut self, sample_rate: f64) -> Option<(f32, f32)> {
        let max_lag = self.max_lag;
        let min_tau = ((sample_rate / MAX_DETECT_HZ).floor() as usize).max(2);
        let max_tau =
            ((sample_rate / MIN_DETECT_HZ).ceil() as usize).min(max_lag.saturating_sub(1));
        if min_tau >= max_tau {
            return None;
        }

        // Skip the initial positive lobe starting at tau = 0.
        let mut tau = 1usize;
        while tau <= max_lag && self.nsdf[tau] > 0.0 {
            tau += 1;
        }
        if tau >= max_lag {
            return None;
        }

        // Collect one key maximum per positive lobe after the first zero crossing.
        self.peaks.clear();
        while tau < max_lag {
            while tau < max_lag && self.nsdf[tau] <= 0.0 {
                tau += 1;
            }
            if tau >= max_lag {
                break;
            }
            let mut best_tau = tau;
            let mut best_val = self.nsdf[tau];
            while tau <= max_lag && self.nsdf[tau] > 0.0 {
                let v = self.nsdf[tau];
                if v > best_val {
                    best_val = v;
                    best_tau = tau;
                }
                tau += 1;
            }
            if best_tau >= min_tau
                && best_tau <= max_tau
                && best_val > 0.0
                && self.nsdf[best_tau] >= self.nsdf[best_tau - 1]
                && self.nsdf[best_tau] >= self.nsdf[best_tau + 1]
            {
                self.peaks.push((best_tau, best_val));
            }
        }

        let max_peak = self.peaks.iter().map(|&(_, v)| v).fold(0.0f32, f32::max);
        if max_peak < MIN_CLARITY {
            return None;
        }

        // MPM rule: pick the first key maximum >= k * max_peak (k = 0.9).
        let threshold = MPM_K * max_peak;
        let &(mut chosen_tau, mut chosen_val) =
            self.peaks.iter().find(|&&(_, v)| v >= threshold)?;

        // Octave-error guard: if there is a key maximum near tau/2 with nsdf >= 0.85 * nsdf(tau)
        // and freq(tau/2) <= 4200 Hz, prefer tau/2 to reject octave-down errors.
        loop {
            let half_tau = chosen_tau as f64 * 0.5;
            if half_tau < min_tau as f64 || sample_rate / half_tau > OCTAVE_GUARD_MAX_HZ {
                break;
            }
            let tol = (half_tau * 0.06).max(2.0);
            let min_val = OCTAVE_GUARD_RATIO * chosen_val;
            let half_peak = self
                .peaks
                .iter()
                .copied()
                .filter(|&(t, v)| (t as f64 - half_tau).abs() <= tol && v >= min_val)
                .max_by(|a, b| a.1.total_cmp(&b.1));
            match half_peak {
                Some((t, v)) if t < chosen_tau => {
                    chosen_tau = t;
                    chosen_val = v;
                }
                _ => break,
            }
        }

        // Parabolic interpolation around chosen_tau.
        let y0 = self.nsdf[chosen_tau - 1] as f64;
        let y1 = self.nsdf[chosen_tau] as f64;
        let y2 = self.nsdf[chosen_tau + 1] as f64;
        let denom = y0 - 2.0 * y1 + y2;
        let (tau_refined, clarity) = if denom.abs() > 1e-12 {
            let delta = (0.5 * (y0 - y2) / denom).clamp(-0.5, 0.5);
            let val = y1 - 0.25 * (y0 - y2) * delta;
            (chosen_tau as f64 + delta, val)
        } else {
            (chosen_tau as f64, y1)
        };

        let clarity = (clarity as f32).clamp(0.0, 1.0);
        if clarity < MIN_CLARITY || !tau_refined.is_finite() || tau_refined <= 0.0 {
            return None;
        }
        let freq = (sample_rate / tau_refined) as f32;
        if !freq.is_finite() || freq <= 0.0 {
            return None;
        }
        Some((freq, clarity))
    }
}

struct PreparedState {
    sample_rate: f32,
    hop_size: usize,
    ring: Vec<f32>,
    write_pos: usize,
    hop_fill: usize,
    gate_open: bool,
    short: WindowWorkspace,
    long: WindowWorkspace,
    multi: MultiF0Workspace,
}

pub struct PitchDetector {
    samples_processed: u64,
    noise_gate_db: f32,
    max_voices: u8,
    state: Option<PreparedState>,
}

#[inline]
fn sanitize_sample(s: f32) -> f32 {
    if s.is_finite() {
        s.clamp(-1.0e6, 1.0e6)
    } else {
        0.0
    }
}

impl PitchDetector {
    /// May allocate (not on the audio thread).
    pub fn new() -> Self {
        Self {
            samples_processed: 0,
            noise_gate_db: DEFAULT_NOISE_GATE_DB,
            max_voices: 1,
            state: None,
        }
    }

    /// Allocates all buffers/FFT plans; implies `reset()`.
    pub fn prepare(&mut self, sample_rate: f32) {
        if !sample_rate.is_finite() || !(1_000.0..=384_000.0).contains(&sample_rate) {
            self.state = None;
            self.samples_processed = 0;
            return;
        }

        let sr = sample_rate as f64;
        // Scales 2048/8192 @ 44.1-48 kHz and 4096/16384 @ 88.2-96 kHz (exact ratio 2048/48000, 8192/48000).
        let short_len = ((sr * (2048.0 / 48_000.0)).round() as usize)
            .max(64)
            .next_power_of_two();
        let long_len = ((sr * (8192.0 / 48_000.0)).round() as usize)
            .max(short_len)
            .next_power_of_two();
        let hop_size = if (sr - 44_100.0).abs() <= 1.0 || (sr - 48_000.0).abs() <= 1.0 {
            256
        } else {
            ((sr / 48_000.0) * 256.0).round().max(1.0) as usize
        }
        .min(short_len);

        let mut planner = RealFftPlanner::<f32>::new();
        let short = WindowWorkspace::new(&mut planner, short_len);
        let long = WindowWorkspace::new(&mut planner, long_len);
        let multi = MultiF0Workspace::new(long_len, sample_rate);

        self.state = Some(PreparedState {
            sample_rate,
            hop_size,
            ring: vec![0.0; long_len],
            write_pos: 0,
            hop_fill: 0,
            gate_open: false,
            short,
            long,
            multi,
        });
        self.reset();
    }

    /// Zero state, timestamp := 0, no allocation.
    pub fn reset(&mut self) {
        self.samples_processed = 0;
        if let Some(st) = &mut self.state {
            st.ring.fill(0.0);
            st.write_pos = 0;
            st.hop_fill = 0;
            st.gate_open = false;
        }
    }

    /// Default -50.0 dBFS, clamped to [-100, -10].
    pub fn set_noise_gate_db(&mut self, db: f32) {
        if db.is_finite() {
            self.noise_gate_db = db.clamp(-100.0, -10.0);
        }
    }

    /// Set maximum simultaneous voices, clamped to `1..=MAX_VOICES as u8` (default `1`).
    /// Real-time safe: no allocation.
    pub fn set_max_voices(&mut self, max_voices: u8) {
        self.max_voices = max_voices.clamp(1, MAX_VOICES as u8);
    }

    /// Current `max_voices` setting (`1..=MAX_VOICES as u8`).
    pub fn max_voices(&self) -> u8 {
        self.max_voices
    }

    /// Monophonic sample push; emits the first voice of each frame.
    pub fn push_samples(&mut self, mono: &[f32], mut on_estimate: impl FnMut(PitchEstimate)) {
        self.push_samples_poly(mono, |frame| on_estimate(frame.primary_estimate()));
    }

    /// Polyphonic sample push; runs MPM for `max_voices == 1`, multi-F0 otherwise.
    pub fn push_samples_poly(&mut self, mono: &[f32], mut on_frame: impl FnMut(PitchFrame)) {
        if mono.is_empty() {
            return;
        }
        let Some(st) = &mut self.state else {
            return;
        };

        let mut offset = 0usize;
        let ring_len = st.ring.len();
        let short_len = st.short.win_len as u64;
        let gate_db = self.noise_gate_db;
        let max_voices = self.max_voices;

        while offset < mono.len() {
            let to_hop = st.hop_size - st.hop_fill;
            let take = (mono.len() - offset).min(to_hop);
            let slice = &mono[offset..offset + take];

            let first = (ring_len - st.write_pos).min(take);
            for (dst, &src) in st.ring[st.write_pos..st.write_pos + first]
                .iter_mut()
                .zip(&slice[..first])
            {
                *dst = sanitize_sample(src);
            }
            if first < take {
                for (dst, &src) in st.ring[..take - first].iter_mut().zip(&slice[first..take]) {
                    *dst = sanitize_sample(src);
                }
            }
            st.write_pos = (st.write_pos + take) % ring_len;
            st.hop_fill += take;
            self.samples_processed += take as u64;
            offset += take;

            if st.hop_fill == st.hop_size {
                st.hop_fill = 0;
                if self.samples_processed >= short_len {
                    let frame = analyze_frame(st, gate_db, self.samples_processed, max_voices);
                    on_frame(frame);
                }
            }
        }
    }

    /// Monophonic stereo downmix push; emits the first voice of each frame.
    pub fn push_stereo(
        &mut self,
        left: &[f32],
        right: &[f32],
        mut on_estimate: impl FnMut(PitchEstimate),
    ) {
        self.push_stereo_poly(left, right, |frame| on_estimate(frame.primary_estimate()));
    }

    /// Polyphonic stereo downmix push `(L + R) * 0.5`.
    pub fn push_stereo_poly(
        &mut self,
        left: &[f32],
        right: &[f32],
        mut on_frame: impl FnMut(PitchFrame),
    ) {
        let len = left.len().min(right.len());
        if len == 0 || self.state.is_none() {
            return;
        }
        let mut mono = [0.0f32; STEREO_CHUNK];
        let mut offset = 0usize;
        while offset < len {
            let chunk = (len - offset).min(STEREO_CHUNK);
            for i in 0..chunk {
                let l = sanitize_sample(left[offset + i]);
                let r = sanitize_sample(right[offset + i]);
                mono[i] = l * 0.5 + r * 0.5;
            }
            self.push_samples_poly(&mono[..chunk], &mut on_frame);
            offset += chunk;
        }
    }

    pub fn samples_processed(&self) -> u64 {
        self.samples_processed
    }
}

/// The last `len` samples of circular `ring` ending at `write_pos`, as (older, newer) slices.
pub(crate) fn ring_window(ring: &[f32], write_pos: usize, len: usize) -> (&[f32], &[f32]) {
    let start = (write_pos + ring.len() - len) % ring.len();
    let first = (ring.len() - start).min(len);
    (&ring[start..start + first], &ring[..len - first])
}

fn short_window_rms_db(ring: &[f32], write_pos: usize, short_len: usize) -> f32 {
    let (first, second) = ring_window(ring, write_pos, short_len);
    let mut sum_sq = 0.0f64;
    for &s in first.iter().chain(second) {
        sum_sq += (s as f64) * (s as f64);
    }
    let rms = (sum_sq / short_len as f64).sqrt();
    if rms > 1.0e-6 {
        (20.0 * rms.log10() as f32).clamp(-120.0, 0.0)
    } else {
        -120.0
    }
}

fn analyze_frame(
    st: &mut PreparedState,
    noise_gate_db: f32,
    timestamp_samples: u64,
    max_voices: u8,
) -> PitchFrame {
    let rms_db = short_window_rms_db(&st.ring, st.write_pos, st.short.win_len);

    // Noise gate with 3 dB release hysteresis.
    if st.gate_open {
        if rms_db < noise_gate_db - GATE_HYSTERESIS_DB {
            st.gate_open = false;
        }
    } else if rms_db >= noise_gate_db {
        st.gate_open = true;
    }

    if !st.gate_open {
        return PitchFrame {
            rms_db,
            timestamp_samples,
            ..PitchFrame::default()
        };
    }

    if max_voices <= 1 {
        return PitchFrame::from_mono(mono_estimate(st, rms_db, timestamp_samples));
    }

    let mut frame = PitchFrame {
        rms_db,
        timestamp_samples,
        ..PitchFrame::default()
    };
    frame.voice_count = st.multi.analyze(
        &st.ring,
        st.write_pos,
        st.sample_rate,
        max_voices,
        &mut frame.voices,
    );
    frame
}

fn mono_estimate(st: &mut PreparedState, rms_db: f32, timestamp_samples: u64) -> PitchEstimate {
    let short_res = st.short.analyze(&st.ring, st.write_pos, st.sample_rate);
    let picked = match short_res {
        Some((freq, clarity))
            if freq >= SHORT_ACCEPT_MIN_HZ && clarity >= SHORT_ACCEPT_MIN_CLARITY =>
        {
            Some((freq, clarity))
        }
        _ => st.long.analyze(&st.ring, st.write_pos, st.sample_rate),
    };

    match picked {
        Some((freq, clarity)) if freq.is_finite() && clarity.is_finite() => PitchEstimate {
            frequency_hz: freq,
            confidence: clarity.clamp(0.0, 1.0),
            rms_db,
            is_voiced: true,
            timestamp_samples,
        },
        _ => PitchEstimate {
            frequency_hz: 0.0,
            confidence: 0.0,
            rms_db,
            is_voiced: false,
            timestamp_samples,
        },
    }
}

impl Default for PitchDetector {
    fn default() -> Self {
        Self::new()
    }
}
