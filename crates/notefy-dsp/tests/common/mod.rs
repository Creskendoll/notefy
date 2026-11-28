//! Shared synthetic-signal generators for `notefy-dsp` integration tests.
#![allow(dead_code)]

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

pub fn harmonic_note(freq: f64, dur: f64, rate: f32, amp: f64) -> Vec<f32> {
    partials(
        freq,
        dur,
        rate,
        amp,
        &[1.0, 0.6, 0.4, 0.25, 0.15, 0.1, 0.08, 0.06],
    )
}

pub fn chord(freqs: &[f64], dur: f64, rate: f32) -> Vec<f32> {
    let amp = 0.7 / freqs.len() as f64;
    let mut out = vec![0.0f32; (dur * rate as f64).round() as usize];
    for &f in freqs {
        for (dst, s) in out.iter_mut().zip(harmonic_note(f, dur, rate, amp)) {
            *dst = (*dst + s).clamp(-1.0, 1.0);
        }
    }
    out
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

pub fn cents_error(measured: f32, expected: f64) -> f64 {
    (1200.0 * (measured as f64 / expected).log2()).abs()
}
