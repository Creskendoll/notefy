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
        let ring_len = ring.len();
        let win_len = self.win_len;
        let start = (write_pos + ring_len - win_len) % ring_len;
        let first = (ring_len - start).min(win_len);

        // Copy chronological window into time_buf[..win_len] and precompute x_sq before r2c mutates time_buf.
        let mut sum_sq = 0.0f64;
        for (i, &s) in ring[start..start + first].iter().enumerate() {
            self.time_buf[i] = s;
            let sq = s * s;
            self.x_sq[i] = sq;
            sum_sq += sq as f64;
        }
        if first < win_len {
            for (i, &s) in ring[..win_len - first].iter().enumerate() {
                let dst = first + i;
                self.time_buf[dst] = s;
                let sq = s * s;
                self.x_sq[dst] = sq;
                sum_sq += sq as f64;
            }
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
        if !sample_rate.is_finite() || sample_rate <= 0.0 {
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
        let multi = MultiF0Workspace::new(&mut planner, long_len, sample_rate);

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

fn short_window_rms_db(ring: &[f32], write_pos: usize, short_len: usize) -> f32 {
    let ring_len = ring.len();
    let start = (write_pos + ring_len - short_len) % ring_len;
    let first = (ring_len - start).min(short_len);
    let mut sum_sq = 0.0f64;
    for &s in &ring[start..start + first] {
        sum_sq += (s as f64) * (s as f64);
    }
    if first < short_len {
        for &s in &ring[..short_len - first] {
            sum_sq += (s as f64) * (s as f64);
        }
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

#[cfg(test)]
mod testsig {
    use std::f64::consts::PI;

    pub struct Xorshift64(u64);

    impl Xorshift64 {
        pub fn new(seed: u64) -> Self {
            Self(seed)
        }

        pub fn next_f64(&mut self) -> f64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            (x as f64 / u64::MAX as f64) * 2.0 - 1.0
        }
    }

    pub fn sine(freq: f64, dur: f64, rate: f32, amp: f64) -> Vec<f32> {
        let n = (dur * rate as f64).round() as usize;
        let step = 2.0 * PI * freq / rate as f64;
        (0..n)
            .map(|i| (amp * (step * i as f64).sin()) as f32)
            .collect()
    }

    pub fn saw(freq: f64, dur: f64, rate: f32, amp: f64) -> Vec<f32> {
        let n = (dur * rate as f64).round() as usize;
        let max_h = (((rate as f64 * 0.45) / freq).floor() as usize).clamp(1, 64);
        let base = 2.0 * PI * freq / rate as f64;
        let scale = amp * 2.0 / PI;
        (0..n)
            .map(|i| {
                let phase = base * i as f64;
                let mut s = 0.0;
                for h in 1..=max_h {
                    s += (phase * h as f64).sin() / h as f64;
                }
                (s * scale).clamp(-1.0, 1.0) as f32
            })
            .collect()
    }

    pub fn partials(freq: f64, dur: f64, rate: f32, amp: f64, weights: &[f64]) -> Vec<f32> {
        let n = (dur * rate as f64).round() as usize;
        let sum: f64 = weights.iter().sum();
        let base = 2.0 * PI * freq / rate as f64;
        (0..n)
            .map(|i| {
                let phase = base * i as f64;
                let mut s = 0.0;
                for (idx, &w) in weights.iter().enumerate() {
                    s += w * (phase * (idx + 1) as f64).sin();
                }
                (amp * s / sum) as f32
            })
            .collect()
    }

    pub fn pluck(freq: f64, dur: f64, rate: f32, amp: f64) -> Vec<f32> {
        let n = (dur * rate as f64).round() as usize;
        let total_delay = (rate as f64 / freq - 0.5).max(2.5);
        let mut delay_int = total_delay.floor() as usize;
        let mut frac = total_delay - delay_int as f64;
        if frac < 0.5 && delay_int > 2 {
            delay_int -= 1;
            frac += 1.0;
        }
        let ap_c = (1.0 - frac) / (1.0 + frac);

        let mut rng = Xorshift64::new(0x9E37_79B9_7F4A_7C15);
        let mut buf = vec![0.0f64; delay_int];
        let mut mean = 0.0;
        for s in &mut buf {
            *s = rng.next_f64();
            mean += *s;
        }
        mean /= delay_int as f64;
        for s in &mut buf {
            *s = (*s - mean) * amp;
        }

        let decay = 10.0_f64
            .powf(-18.0 / (20.0 * dur.max(0.5) * freq))
            .clamp(0.990, 0.9996);

        let mut out = Vec::with_capacity(n);
        let mut idx = 0usize;
        let mut prev_lp = 0.0;
        let mut prev_ap_in = 0.0;
        let mut prev_ap_out = 0.0;
        for _ in 0..n {
            let cur = buf[idx];
            out.push(cur.clamp(-1.0, 1.0) as f32);
            let lp = 0.5 * (cur + prev_lp);
            prev_lp = cur;
            let ap = ap_c * lp + prev_ap_in - ap_c * prev_ap_out;
            prev_ap_in = lp;
            prev_ap_out = ap;
            buf[idx] = ap * decay;
            idx = (idx + 1) % delay_int;
        }
        out
    }

    pub fn white_noise(dur: f64, rate: f32, rms_db: f64) -> Vec<f32> {
        let n = (dur * rate as f64).round() as usize;
        let mut rng = Xorshift64::new(0x1234_5678_9ABC_DEF0);
        // Uniform [-1, 1] has RMS = 1 / sqrt(3).
        let target_rms = 10.0_f64.powf(rms_db / 20.0);
        let scale = target_rms * 3.0_f64.sqrt();
        (0..n).map(|_| (rng.next_f64() * scale) as f32).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cents_error(measured: f32, expected: f64) -> f64 {
        (1200.0 * (measured as f64 / expected).log2()).abs()
    }

    fn median(vals: &mut [f32]) -> f32 {
        assert!(!vals.is_empty());
        vals.sort_by(|a, b| a.total_cmp(b));
        let mid = vals.len() / 2;
        if vals.len() % 2 == 1 {
            vals[mid]
        } else {
            0.5 * (vals[mid - 1] + vals[mid])
        }
    }

    fn run_mono(sr: f32, samples: &[f32]) -> Vec<PitchEstimate> {
        let mut det = PitchDetector::new();
        det.prepare(sr);
        let mut out = Vec::new();
        det.push_samples(samples, |e| out.push(e));
        out
    }

    #[test]
    fn range_sines_and_saws_44k1_48k_96k() {
        let freqs = [27.5, 82.41, 110.0, 440.0, 1046.5, 2093.0];
        let rates = [44_100.0f32, 48_000.0, 96_000.0];

        for &sr in &rates {
            for &f in &freqs {
                for (name, sig) in [
                    ("sine", testsig::sine(f, 1.0, sr, 0.5)),
                    ("saw", testsig::saw(f, 1.0, sr, 0.5)),
                ] {
                    let ests = run_mono(sr, &sig);
                    let tail_start = (0.5 * sr as f64) as u64;
                    let mut tail_freqs: Vec<f32> = ests
                        .iter()
                        .filter(|e| e.timestamp_samples >= tail_start && e.is_voiced)
                        .map(|e| e.frequency_hz)
                        .collect();
                    let mut tail_confs: Vec<f32> = ests
                        .iter()
                        .filter(|e| e.timestamp_samples >= tail_start && e.is_voiced)
                        .map(|e| e.confidence)
                        .collect();

                    assert!(
                        !tail_freqs.is_empty(),
                        "{name} {f} Hz @ {sr} Hz produced no voiced tail frames"
                    );
                    let med_f = median(&mut tail_freqs);
                    let med_c = median(&mut tail_confs);
                    let err = cents_error(med_f, f);
                    assert!(
                        err <= 5.0,
                        "{name} {f} Hz @ {sr} Hz: got {med_f:.2} Hz ({err:.2} cents)"
                    );
                    assert!(
                        med_c >= 0.7,
                        "{name} {f} Hz @ {sr} Hz: median confidence {med_c:.3} < 0.7"
                    );
                }
            }

            // Stretch: C8 (4186.01 Hz) maps to the correct semitone (<= 50 cents).
            let c8 = 4186.01;
            let ests = run_mono(sr, &testsig::sine(c8, 0.5, sr, 0.5));
            let mut tail_freqs: Vec<f32> = ests
                .iter()
                .filter(|e| e.timestamp_samples >= (0.25 * sr as f64) as u64 && e.is_voiced)
                .map(|e| e.frequency_hz)
                .collect();
            assert!(!tail_freqs.is_empty(), "C8 @ {sr} Hz unvoiced");
            let med_f = median(&mut tail_freqs);
            let err = cents_error(med_f, c8);
            assert!(
                err < 50.0,
                "C8 @ {sr} Hz: got {med_f:.2} Hz ({err:.2} cents)"
            );
        }
    }

    #[test]
    fn weak_fundamental_a1() {
        let sr = 48_000.0;
        let sig = testsig::partials(55.0, 1.0, sr, 0.6, &[0.2, 1.0, 0.8, 0.6, 0.4]);
        let ests = run_mono(sr, &sig);
        let mut tail_freqs: Vec<f32> = ests
            .iter()
            .filter(|e| e.timestamp_samples >= 24_000 && e.is_voiced)
            .map(|e| e.frequency_hz)
            .collect();
        assert!(!tail_freqs.is_empty());
        let med_f = median(&mut tail_freqs);
        let err = cents_error(med_f, 55.0);
        assert!(err <= 5.0, "weak A1 got {med_f:.2} Hz ({err:.2} cents)");
    }

    #[test]
    fn pluck_e2_a4_no_octave_jump() {
        let sr = 48_000.0;
        for f in [82.41, 440.0] {
            let sig = testsig::pluck(f, 2.0, sr, 0.7);
            let ests = run_mono(sr, &sig);
            let t0 = (0.1 * sr as f64) as u64;
            let t1 = (1.1 * sr as f64) as u64;
            let sustained: Vec<&PitchEstimate> = ests
                .iter()
                .filter(|e| e.timestamp_samples >= t0 && e.timestamp_samples <= t1 && e.is_voiced)
                .collect();
            assert!(!sustained.is_empty(), "pluck {f} Hz had no voiced frames");
            for e in sustained {
                let err = cents_error(e.frequency_hz, f);
                assert!(
                    err <= 100.0,
                    "pluck {f} Hz at sample {}: got {:.2} Hz ({err:.1} cents)",
                    e.timestamp_samples,
                    e.frequency_hz
                );
            }
        }
    }

    #[test]
    fn silence_then_tone_then_silence() {
        let sr = 48_000.0;
        // -20 dBFS RMS sine has peak amplitude = 10^(-20/20) * sqrt(2).
        let amp = 10.0_f64.powf(-20.0 / 20.0) * 2.0_f64.sqrt();
        let mut sig = vec![0.0f32; 48_000];
        sig.extend(testsig::sine(220.0, 1.0, sr, amp));
        sig.extend(vec![0.0f32; 48_000]);

        let ests = run_mono(sr, &sig);

        // First 1 s of pure silence.
        let lead_silence: Vec<_> = ests
            .iter()
            .filter(|e| e.timestamp_samples <= 48_000)
            .collect();
        assert!(!lead_silence.is_empty());
        for e in &lead_silence {
            assert!(!e.is_voiced);
            assert_eq!(e.rms_db, -120.0);
            assert_eq!(e.frequency_hz, 0.0);
            assert_eq!(e.confidence, 0.0);
        }

        // First voiced frame must appear <= 60 ms after tone starts at sample 48_000.
        let first_voiced = ests
            .iter()
            .find(|e| e.is_voiced)
            .expect("tone should produce voiced frames");
        let lag_ms = (first_voiced.timestamp_samples as f64 - 48_000.0) * 1000.0 / sr as f64;
        assert!(
            lag_ms <= 60.0,
            "first voiced frame took {lag_ms:.1} ms (> 60 ms)"
        );

        // Trailing silence after short window flushes (> 2.1 s).
        let tail_silence: Vec<_> = ests
            .iter()
            .filter(|e| e.timestamp_samples >= 100_800)
            .collect();
        assert!(!tail_silence.is_empty());
        for e in &tail_silence {
            assert!(!e.is_voiced);
            assert_eq!(e.rms_db, -120.0);
        }
    }

    #[test]
    fn below_gate_then_lower_gate() {
        let sr = 48_000.0;
        let amp = 10.0_f64.powf(-60.0 / 20.0) * 2.0_f64.sqrt();
        let sig = testsig::sine(220.0, 1.0, sr, amp);

        let mut det = PitchDetector::new();
        det.prepare(sr);
        let mut ests = Vec::new();
        det.push_samples(&sig, |e| ests.push(e));
        assert!(!ests.is_empty());
        assert!(ests.iter().all(|e| !e.is_voiced));

        det.reset();
        det.set_noise_gate_db(-70.0);
        ests.clear();
        det.push_samples(&sig, |e| ests.push(e));
        assert!(ests.iter().any(|e| e.is_voiced));
    }

    #[test]
    fn white_noise_mostly_unvoiced() {
        let sr = 48_000.0;
        let noise = testsig::white_noise(2.0, sr, -20.0);
        let ests = run_mono(sr, &noise);
        assert!(!ests.is_empty());
        let high_conf = ests
            .iter()
            .filter(|e| e.is_voiced && e.confidence >= 0.7)
            .count();
        let ratio = high_conf as f64 / ests.len() as f64;
        assert!(
            ratio < 0.05,
            "white noise false-voiced ratio {ratio:.4} >= 0.05"
        );
    }

    #[test]
    fn block_size_independence() {
        let sr = 48_000.0;
        let mut sig = testsig::sine(82.41, 1.0, sr, 0.5);
        sig.extend(testsig::saw(440.0, 1.0, sr, 0.5));

        let reference = run_mono(sr, &sig);
        assert!(!reference.is_empty());

        for &block in &[0usize, 1, 64, 128, 256, 512, 1024, 4096] {
            let mut det = PitchDetector::new();
            det.prepare(sr);
            let mut got = Vec::new();
            if block == 0 {
                det.push_samples(&[], |e| got.push(e));
                assert!(got.is_empty());
                det.push_samples(&sig, |e| got.push(e));
            } else {
                for chunk in sig.chunks(block) {
                    det.push_samples(chunk, |e| got.push(e));
                }
            }
            assert_eq!(got, reference, "mismatch for block size {block}");
        }
    }

    #[test]
    fn timestamps_hop_aligned() {
        let sr = 48_000.0;
        let sig = testsig::sine(440.0, 1.0, sr, 0.5);
        assert_eq!(sig.len(), 48_000);
        let ests = run_mono(sr, &sig);
        assert!(!ests.is_empty());
        for (i, e) in ests.iter().enumerate() {
            assert_eq!(e.timestamp_samples % 256, 0);
            if i > 0 {
                assert_eq!(e.timestamp_samples - ests[i - 1].timestamp_samples, 256);
            }
        }
        let expected_last = (48_000 / 256) * 256;
        assert_eq!(ests.last().unwrap().timestamp_samples, expected_last);
    }

    #[test]
    fn nan_and_empty_input_safe() {
        let mut det = PitchDetector::new();
        det.prepare(48_000.0);
        det.set_noise_gate_db(f32::NAN);

        let mut ests = Vec::new();
        det.push_samples(&[], |e| ests.push(e));
        assert!(ests.is_empty());

        let dirty = vec![f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.5, -0.5]
            .into_iter()
            .cycle()
            .take(10_000)
            .collect::<Vec<_>>();
        det.push_samples(&dirty, |e| ests.push(e));
        assert!(!ests.is_empty());
        for e in &ests {
            assert!(e.frequency_hz.is_finite());
            assert!(e.confidence.is_finite());
            assert!(e.rms_db.is_finite());
        }
    }

    #[test]
    fn push_before_prepare_is_noop() {
        let mut det = PitchDetector::new();
        let sig = testsig::sine(440.0, 0.2, 48_000.0, 0.5);
        let mut count = 0usize;
        det.push_samples(&sig, |_| count += 1);
        det.push_stereo(&sig, &sig, |_| count += 1);
        assert_eq!(count, 0);
        assert_eq!(det.samples_processed(), 0);
    }

    #[test]
    fn stereo_downmix_matches_mono() {
        let sr = 48_000.0;
        let left = testsig::sine(330.0, 0.5, sr, 0.6);
        let right = testsig::sine(330.0, 0.5, sr, 0.2);
        let mono: Vec<f32> = left
            .iter()
            .zip(&right)
            .map(|(&l, &r)| (l + r) * 0.5)
            .collect();

        let ref_ests = run_mono(sr, &mono);

        let mut det = PitchDetector::new();
        det.prepare(sr);
        let mut stereo_ests = Vec::new();
        // Also pass a longer right slice to confirm min-length handling.
        let mut right_longer = right.clone();
        right_longer.extend_from_slice(&[0.1; 100]);
        det.push_stereo(&left, &right_longer, |e| stereo_ests.push(e));

        assert_eq!(stereo_ests, ref_ests);
        assert_eq!(det.samples_processed(), left.len() as u64);
    }

    #[test]
    #[ignore]
    fn perf_budget() {
        let sr = 48_000.0;
        let sig = testsig::sine(27.5, 10.0, sr, 0.5);
        let mut det = PitchDetector::new();
        det.prepare(sr);

        let start = std::time::Instant::now();
        let mut frames = 0u64;
        for chunk in sig.chunks(256) {
            det.push_samples(chunk, |_| frames += 1);
        }
        let elapsed = start.elapsed();
        let rt_factor = 10.0 / elapsed.as_secs_f64();
        eprintln!(
            "perf_budget: 10s A0 @ 48kHz ({frames} hops) took {:.4}s ({rt_factor:.1}x real-time)",
            elapsed.as_secs_f64()
        );
        assert!(
            elapsed.as_secs_f64() < 0.5,
            "perf_budget exceeded: {:.4}s >= 0.5s ({rt_factor:.1}x real-time)",
            elapsed.as_secs_f64()
        );
    }

    #[test]
    fn wav_cli_round_trip() {
        use std::process::Command;

        let cargo = env!("CARGO");
        let tmp = std::env::temp_dir().join(format!("notefy_p1a_test_{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        let wav1 = tmp.join("e2_1.wav");
        let wav2 = tmp.join("e2_2.wav");

        for wav in [&wav1, &wav2] {
            let status = Command::new(cargo)
                .args([
                    "run",
                    "--quiet",
                    "-p",
                    "notefy-dsp",
                    "--example",
                    "gen_test_wav",
                    "--",
                    "--kind",
                    "pluck",
                    "--freq",
                    "82.41",
                    "--dur",
                    "2",
                    "--rate",
                    "48000",
                    "--out",
                    wav.to_str().unwrap(),
                ])
                .status()
                .expect("failed to run gen_test_wav");
            assert!(status.success(), "gen_test_wav failed");
        }

        // Determinism: generating twice produces byte-identical WAV files.
        let bytes1 = std::fs::read(&wav1).unwrap();
        let bytes2 = std::fs::read(&wav2).unwrap();
        assert_eq!(bytes1, bytes2, "gen_test_wav output is not deterministic");

        // Run analyze_wav and verify summary line.
        let out = Command::new(cargo)
            .args([
                "run",
                "--quiet",
                "-p",
                "notefy-dsp",
                "--example",
                "analyze_wav",
                "--",
                wav1.to_str().unwrap(),
            ])
            .output()
            .expect("failed to run analyze_wav");
        assert!(
            out.status.success(),
            "analyze_wav failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8(out.stdout).unwrap();
        let mut lines = stdout.lines();
        assert_eq!(
            lines.next(),
            Some("time_sec,freq_hz,confidence,rms_db,voiced")
        );
        let summary = stdout.lines().last().unwrap_or("");
        let freq_str = summary
            .split_whitespace()
            .find_map(|tok| tok.strip_prefix("median_freq_hz="))
            .expect("missing median_freq_hz in summary");
        let med_f: f32 = freq_str.parse().unwrap();
        let err = cents_error(med_f, 82.41);
        assert!(
            err <= 5.0,
            "analyze_wav E2 pluck median {med_f:.2} Hz ({err:.2} cents); summary='{summary}'"
        );

        // Unsupported/missing input must exit with code 2.
        let bad = Command::new(cargo)
            .args([
                "run",
                "--quiet",
                "-p",
                "notefy-dsp",
                "--example",
                "analyze_wav",
                "--",
                tmp.join("does_not_exist.wav").to_str().unwrap(),
            ])
            .output()
            .expect("failed to run analyze_wav on missing file");
        assert_eq!(bad.status.code(), Some(2));

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
