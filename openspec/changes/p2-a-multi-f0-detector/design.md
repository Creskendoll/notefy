# Design: p2-a — Multi-F0 Polyphonic Pitch Detector

## Architectural Context for Implementing Agent

- **Crate isolation:** `crates/notefy-dsp` uses `std` + `realfft` ONLY. Never import `nih_plug`, `egui`, or `baseview`.
- **Hard invariants:** Zero heap allocations, zero locks, zero logging in `push_samples_poly`, `push_stereo_poly`, `set_max_voices`, `reset`. Handle `&[]` as no-op. Never emit `NaN` or `inf`.
- **Existing code:** `PitchDetector` in `crates/notefy-dsp/src/pitch.rs` already maintains a `ring: Vec<f32>` of length `long_len` (8192 @ 48 kHz, 16384 @ 96 kHz), `hop_size` (256 @ 44.1/48 kHz), and `gate_open` hysteresis.

## Pinned Public API (`crates/notefy-dsp/src/pitch.rs`)

```rust
impl PitchDetector {
    /// Set maximum simultaneous voices, clamped to `1..=MAX_VOICES as u8` (default `1`).
    /// Real-time safe: no allocation.
    pub fn set_max_voices(&mut self, max_voices: u8);

    /// Current `max_voices` setting (`1..=MAX_VOICES as u8`).
    pub fn max_voices(&self) -> u8;

    /// Polyphonic sample push. When `max_voices == 1`, runs MPM and wraps in `PitchFrame::from_mono`.
    /// When `max_voices > 1`, runs `MultiF0Workspace` and emits up to `max_voices` voices per frame.
    pub fn push_samples_poly(&mut self, mono: &[f32], mut on_frame: impl FnMut(PitchFrame));

    /// Polyphonic stereo downmix push `(L + R) * 0.5`.
    pub fn push_stereo_poly(&mut self, left: &[f32], right: &[f32], mut on_frame: impl FnMut(PitchFrame));
}
```
Existing `push_samples(&mut self, mono: &[f32], mut on_estimate: impl FnMut(PitchEstimate))` and `push_stereo(...)` remain intact and delegate to `push_samples_poly` / `push_stereo_poly` extracting `frame.primary_estimate()`.

## Pinned Multi-F0 Algorithm (`crates/notefy-dsp/src/multi_f0.rs`)

### 1. Pre-allocated Buffers (`MultiF0Workspace`)
Allocated once in `PitchDetector::prepare(sample_rate)`:
- `win_len: usize` = `long_len` (8192 @ 44.1–48 kHz, 16384 @ 88.2–96 kHz). Using `long_len` gives ~5.86 Hz bin spacing @ 48 kHz, sufficient to resolve semitones down to A0 (27.5 Hz) via parabolic interpolation.
- `hann: Vec<f32>` (length `win_len`, normalized so sum = `win_len as f32 / 2.0`).
- `time_buf: Vec<f32>` (length `win_len`, real FFT input).
- `spec_buf: Vec<Complex<f32>>` (length `win_len / 2 + 1`).
- `r2c: Arc<dyn RealToComplex<f32>>` + `r2c_scratch: Vec<Complex<f32>>`.
- `mag: Vec<f32>` (length `win_len / 2 + 1`, current magnitude spectrum).
- `residual: Vec<f32>` (length `win_len / 2 + 1`, working spectrum for iterative harmonic subtraction).
- `salience: Vec<f32>` (length `CANDIDATE_BINS`, pre-allocated).

### 2. Candidate Grid & Salience Parameters (Pinned Constants)
- **Frequency range:** `MIN_F0_HZ: f64 = 27.5` (A0) to `MAX_F0_HZ: f64 = 2093.0` (C7).
- **Candidate grid:** Log-spaced grid at **10 cents/step** (`STEP_CENTS: f64 = 10.0`), covering `A0..=C7` (~750 candidate frequencies, precomputed `cand_freqs: Vec<f32>` in `prepare()`).
- **Harmonics summed per candidate:** `NUM_HARMONICS: usize = 8` (`h = 1..=8`).
- **Harmonic weight:** `w(h) = 1.0 / (h as f32).powf(0.75)` (balances fundamental strength vs. upper partials).
- **Partial lookup:** For candidate `f0` and harmonic `h`, target bin `b = (f0 * h as f64) * win_len as f64 / sample_rate as f64`. Take the local maximum of `residual` within `[floor(b) - 1, ceil(b) + 1]` (handles slight inharmonicity and window main-lobe width).
- **Iterative extraction loop** (up to `max_voices`):
  1. Compute `salience[i]` across all `cand_freqs` using `residual`. Normalize by `max_possible_salience` or total spectral energy so confidence is in `[0.0, 1.0]`:
     - Specifically: `total_energy = sum(mag[k])` (L1 magnitude). Define `confidence = (best_salience / (best_salience + 0.15 * total_energy)).clamp(0.0, 1.0)`.
  2. Stop if `best_salience <= 0.0` or `confidence < MULTI_F0_MIN_CONFIDENCE` (`0.25`) or `best_salience < 0.08 * initial_best_salience`.
  3. **Sub-bin / fine refinement:** Refine `best_f0` by parabolic interpolation on `salience[i-1..=i+1]` (converting refined grid index back to Hz).
  4. **Octave guard:** Before accepting `best_f0`, check `best_f0 * 0.5` (if `>= MIN_F0_HZ`); if its salience is `>= 0.85 * best_salience` and its fundamental bin has `>= 0.35` of the `best_f0` fundamental magnitude, prefer the sub-octave.
  5. **Harmonic subtraction:** For `h = 1..=10`, subtract `SUBTRACT_FACTOR * peak_mag(h)` (`SUBTRACT_FACTOR = 0.85`) with a Hann-shaped kernel of radius `2` bins around `round(best_f0 * h * win_len / sr)`, clamping `residual[k] >= 0.0`.
  6. Append `PitchVoice { frequency_hz: best_f0, confidence }` to `PitchFrame` (skip duplicates within `±35 cents` of an already-extracted voice in the same frame).
- Sort extracted `voices[..voice_count]` by `frequency_hz` ascending for deterministic output.

## Technical Decisions

1. **Keep MPM for `max_voices == 1`:** Avoids any regression on monophonic latency (short window 2048 samples) and accuracy.
2. **Precomputed log-frequency grid (`10 cents`):** Eliminates `powf`/`log2` calls on the audio thread and gives uniform musical resolution from A0 to C7.
3. **Hann-windowed `long_len` FFT:** Zero-allocations, reuses `realfft`, and provides sufficient frequency resolution for bass chords.
