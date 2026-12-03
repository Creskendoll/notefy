//! Real-time-safe polyphonic multi-F0 estimator.
//!
//! Iterative spectral salience over a precomputed 10-cent grid plus octave-safe
//! harmonic subtraction. Every buffer is allocated once in `MultiF0Workspace::new`.

use crate::pitch::ring_window;
use crate::types::{PitchVoice, MAX_VOICES};
use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};
use std::sync::Arc;

const MIN_F0_HZ: f64 = 27.5;
const MAX_F0_HZ: f64 = 2093.0;
const STEP_CENTS: f64 = 10.0;
const NUM_HARMONICS: usize = 8;
const MAX_SUBTRACT_HARMONICS: usize = 10;
const MULTI_F0_MIN_CONFIDENCE: f32 = 0.25;
const SUBTRACT_FACTOR: f32 = 0.85;
const KERNEL: [f32; 5] = [0.25, 0.75, 1.0, 0.75, 0.25];
/// One octave on the 10-cent grid.
const OCTAVE_STEPS: usize = 120;
const DUPLICATE_CENTS: f32 = 35.0;

pub(crate) struct MultiF0Workspace {
    win_len: usize,
    r2c: Arc<dyn RealToComplex<f32>>,
    hann: Vec<f32>,
    harmonic_w: [f32; NUM_HARMONICS],
    time_buf: Vec<f32>,
    spec_buf: Vec<Complex<f32>>,
    r2c_scratch: Vec<Complex<f32>>,
    mag: Vec<f32>,
    residual: Vec<f32>,
    salience: Vec<f32>,
    cand_freqs: Vec<f32>,
    cand_bins: Vec<[(usize, usize); NUM_HARMONICS]>,
}

impl MultiF0Workspace {
    /// Allocates all buffers/plans; never call on the audio thread.
    pub fn new(win_len: usize, sample_rate: f32) -> Self {
        let mut planner = RealFftPlanner::<f32>::new();
        let r2c = planner.plan_fft_forward(win_len);
        let spec_len = win_len / 2 + 1;

        // Periodic Hann normalized so its sum is win_len / 2 (unity-gain magnitude scale).
        let mut hann = vec![0.0f32; win_len];
        let mut sum = 0.0f64;
        for (i, w) in hann.iter_mut().enumerate() {
            let v = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / win_len as f64).cos();
            *w = v as f32;
            sum += v;
        }
        let scale = (win_len as f64 / 2.0) / sum;
        for w in &mut hann {
            *w = (*w as f64 * scale) as f32;
        }

        let n_cands = ((MAX_F0_HZ / MIN_F0_HZ).log2() * 1200.0 / STEP_CENTS).floor() as usize + 1;
        let cand_freqs: Vec<f32> = (0..n_cands)
            .map(|i| (MIN_F0_HZ * 2.0_f64.powf(i as f64 * STEP_CENTS / 1200.0)) as f32)
            .collect();

        let bin_scale = win_len as f64 / sample_rate as f64;
        let last_bin = spec_len - 1;
        let cand_bins: Vec<[(usize, usize); NUM_HARMONICS]> = cand_freqs
            .iter()
            .map(|&f0| {
                std::array::from_fn(|h| {
                    let bin = f0 as f64 * (h + 1) as f64 * bin_scale;
                    if bin >= last_bin as f64 {
                        (usize::MAX, 0)
                    } else {
                        let lo = (bin.floor() as usize).saturating_sub(1).min(last_bin);
                        let hi = (bin.ceil() as usize).saturating_add(1).min(last_bin);
                        (lo, hi)
                    }
                })
            })
            .collect();

        Self {
            win_len,
            time_buf: r2c.make_input_vec(),
            spec_buf: r2c.make_output_vec(),
            r2c_scratch: r2c.make_scratch_vec(),
            mag: vec![0.0; spec_len],
            residual: vec![0.0; spec_len],
            salience: vec![0.0; n_cands],
            cand_freqs,
            cand_bins,
            hann,
            harmonic_w: std::array::from_fn(|i| 1.0 / ((i + 1) as f32).powf(0.75)),
            r2c,
        }
    }

    /// Detects up to `max_voices` pitches in the last `win_len` samples of `ring`.
    /// Writes into `out_voices`, returns the voice count. No allocation.
    pub fn analyze(
        &mut self,
        ring: &[f32],
        write_pos: usize,
        sample_rate: f32,
        max_voices: u8,
        out_voices: &mut [PitchVoice; MAX_VOICES],
    ) -> u8 {
        let max_voices = usize::from(max_voices).min(MAX_VOICES);
        if max_voices == 0
            || !sample_rate.is_finite()
            || sample_rate <= 0.0
            || ring.len() < self.win_len
        {
            return 0;
        }

        let win_len = self.win_len;
        let (first, second) = ring_window(ring, write_pos, win_len);
        for (i, (&s, h)) in first.iter().chain(second).zip(&self.hann).enumerate() {
            self.time_buf[i] = s * h;
        }

        if self
            .r2c
            .process_with_scratch(
                &mut self.time_buf,
                &mut self.spec_buf,
                &mut self.r2c_scratch,
            )
            .is_err()
        {
            return 0;
        }
        for (m, c) in self.mag.iter_mut().zip(&self.spec_buf) {
            *m = (c.re * c.re + c.im * c.im).sqrt();
        }
        self.residual.copy_from_slice(&self.mag);

        let spec_len = self.mag.len();
        let bin_scale = win_len as f64 / sample_rate as f64;
        let mut voice_count = 0usize;
        let mut initial_best = 0.0f32;

        for _ in 0..(max_voices * 2) {
            if voice_count == max_voices {
                break;
            }
            let residual_energy: f32 = self.residual.iter().copied().sum();
            if residual_energy <= 1e-12 {
                break;
            }

            let mut best_i = 0usize;
            let mut best_salience = 0.0f32;
            for (i, bins) in self.cand_bins.iter().enumerate() {
                let mut sal = 0.0f32;
                for (h, &(lo, hi)) in bins.iter().enumerate() {
                    if lo == usize::MAX {
                        break;
                    }
                    let (_, m) = peak_in_range(&self.residual, lo, hi);
                    sal += m * self.harmonic_w[h];
                }
                self.salience[i] = sal;
                if sal > best_salience {
                    best_salience = sal;
                    best_i = i;
                }
            }

            if initial_best == 0.0 {
                initial_best = best_salience;
            }
            let mut confidence =
                (best_salience / (best_salience + 0.03 * residual_energy)).clamp(0.0, 1.0);
            if best_salience <= 0.0
                || confidence < MULTI_F0_MIN_CONFIDENCE
                || best_salience < 0.08 * initial_best
            {
                break;
            }

            // Octave guard: prefer the sub-octave candidate when it is nearly as salient.
            if best_i >= OCTAVE_STEPS {
                let sub_i = best_i - OCTAVE_STEPS;
                let sub_sal = self.salience[sub_i];
                if sub_sal >= 0.85 * best_salience {
                    let (_, sub_f1) =
                        local_peak(&self.residual, self.cand_freqs[sub_i] as f64 * bin_scale);
                    let (_, best_f1) =
                        local_peak(&self.residual, self.cand_freqs[best_i] as f64 * bin_scale);
                    if sub_f1 >= 0.35 * best_f1 {
                        best_i = sub_i;
                        confidence = (sub_sal / (sub_sal + 0.03 * residual_energy)).clamp(0.0, 1.0);
                    }
                }
            }

            let mut best_f0 = self.cand_freqs[best_i];
            if best_i > 0 && best_i + 1 < self.salience.len() {
                let y0 = self.salience[best_i - 1];
                let y1 = self.salience[best_i];
                let y2 = self.salience[best_i + 1];
                let denom = y0 - 2.0 * y1 + y2;
                let delta = if denom.abs() > 1e-12 {
                    (0.5 * (y0 - y2) / denom).clamp(-0.5, 0.5)
                } else {
                    0.0
                };
                best_f0 *= 2.0_f32.powf(delta * (STEP_CENTS as f32) / 1200.0);
            }

            // Octave-safe subtraction always runs, even if this pitch is later skipped.
            let (_, f1_mag) = local_peak(&self.residual, best_f0 as f64 * bin_scale);
            for h in 1..=MAX_SUBTRACT_HARMONICS {
                let b = best_f0 as f64 * h as f64 * bin_scale;
                if b >= (spec_len - 1) as f64 {
                    break;
                }
                let (peak_bin, peak_mag) = local_peak(&self.residual, b);
                let capped = if h == 1 {
                    peak_mag
                } else {
                    peak_mag.min(f1_mag / (h as f32).sqrt())
                };
                for offset in -2isize..=2 {
                    let k = peak_bin as isize + offset;
                    if k < 0 || k >= spec_len as isize {
                        continue;
                    }
                    let sub = SUBTRACT_FACTOR * capped * KERNEL[(offset + 2) as usize];
                    let dst = &mut self.residual[k as usize];
                    *dst = (*dst - sub).max(0.0);
                }
            }

            if !best_f0.is_finite() || best_f0 <= 0.0 {
                continue;
            }
            let duplicate = out_voices[..voice_count]
                .iter()
                .any(|v| (1200.0 * (best_f0 / v.frequency_hz).log2()).abs() <= DUPLICATE_CENTS);
            if duplicate {
                continue;
            }
            out_voices[voice_count] = PitchVoice {
                frequency_hz: best_f0,
                confidence,
            };
            voice_count += 1;
        }

        out_voices[..voice_count].sort_by(|a, b| a.frequency_hz.total_cmp(&b.frequency_hz));
        voice_count as u8
    }
}

/// Local maximum of `residual` in `[floor(bin) - 1, ceil(bin) + 1]`.
fn local_peak(residual: &[f32], bin: f64) -> (usize, f32) {
    let last = residual.len() - 1;
    let lo = (bin.floor() as usize).saturating_sub(1).min(last);
    let hi = (bin.ceil() as usize).saturating_add(1).min(last);
    peak_in_range(residual, lo, hi)
}

/// Highest bin in the inclusive precomputed range `lo..=hi`.
fn peak_in_range(residual: &[f32], lo: usize, hi: usize) -> (usize, f32) {
    let mut peak_bin = lo;
    let mut peak_mag = residual[lo];
    for (i, &m) in residual[lo..=hi].iter().enumerate() {
        if m > peak_mag {
            peak_mag = m;
            peak_bin = lo + i;
        }
    }
    (peak_bin, peak_mag)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn harmonic_weights_match_formula() {
        let ws = MultiF0Workspace::new(2048, 48_000.0);
        assert_eq!(ws.harmonic_w.len(), NUM_HARMONICS);
        for (i, &w) in ws.harmonic_w.iter().enumerate() {
            let h = i + 1;
            assert_eq!(w, 1.0 / (h as f32).powf(0.75));
        }
    }
}
