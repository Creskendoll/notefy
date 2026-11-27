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

### Warmup & Noise Gate Behavior (`push_samples_poly`)
- Reuse the exact same warmup check (`self.samples_processed >= st.short.win_len as u64`) and `gate_open` hysteresis (`short_window_rms_db` + `GATE_HYSTERESIS_DB`) as `push_samples`.
- When `!st.gate_open`, emit an unvoiced `PitchFrame { voices: [PitchVoice::default(); MAX_VOICES], voice_count: 0, rms_db, timestamp_samples }`.
- `PitchDetector::prepare(sample_rate)` preserves `self.max_voices` (do not reset it to `1` on sample-rate change).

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
- **Partial lookup:** For candidate `f0` and harmonic `h`, target bin `b = (f0 * h as f64) * win_len as f64 / sample_rate as f64`. If `b >= (mag.len() - 1) as f64`, stop summing harmonics for this candidate. Take the local maximum `(peak_bin, peak_mag)` of `residual` within `[floor(b).saturating_sub(1), (ceil(b) + 1).min(residual.len() - 1)]`.
- **Iterative extraction loop:** Bound iterations with `for _ in 0..(max_voices as usize * 2)` and break early once `voice_count == max_voices as usize`:
  1. Compute `residual_energy: f32 = residual.iter().copied().sum()`. If `residual_energy <= 1e-12`, break.
  2. Compute `salience[i]` across all `cand_freqs` using `residual`, finding `(best_i, best_salience)`.
  3. Compute `confidence = (best_salience / (best_salience + 0.03 * residual_energy)).clamp(0.0, 1.0)`.
     *(Calibration: broadband noise yields ~0.06 `< 0.25`, while clean 1–6 note harmonic chords yield ~0.65–0.92, cleanly exceeding `TrackerConfig::default().min_confidence = 0.60`.)*
  4. Stop if `best_salience <= 0.0` or `confidence < MULTI_F0_MIN_CONFIDENCE` (`0.25`) or `best_salience < 0.08 * initial_best_salience`.
  5. **Octave guard:** Since 1 octave = 1200 cents / 10 cents = `120` grid steps, if `best_i >= 120`, check `sub_i = best_i - 120`. If `salience[sub_i] >= 0.85 * best_salience` and the fundamental local-max magnitude at `cand_freqs[sub_i]` is `>= 0.35` of the fundamental local-max magnitude at `cand_freqs[best_i]`, set `best_i = sub_i` and `best_salience = salience[sub_i]`.
  6. **Sub-bin / fine refinement:** If `best_i > 0 && best_i + 1 < salience.len()`, run parabolic interpolation on `(y0, y1, y2) = (salience[best_i - 1], salience[best_i], salience[best_i + 1])`:
     - `denom = y0 - 2.0 * y1 + y2`; if `denom.abs() > 1e-12`, `delta = (0.5 * (y0 - y2) / denom).clamp(-0.5, 0.5)`, else `delta = 0.0`.
     - `best_f0 = cand_freqs[best_i] * 2.0_f32.powf(delta * (STEP_CENTS as f32) / 1200.0)`.
  7. **Octave-safe harmonic subtraction (ALWAYS run, even if `best_f0` is later skipped as a duplicate, so the loop cannot stall):**
     - Find `f1_mag = local_max_mag(residual, best_f0, 1)`.
     - For `h = 1..=10`: find `(peak_bin, peak_mag)` of `residual` around `b = best_f0 * h * win_len / sr`.
     - To avoid wiping out a simultaneously sounding octave (`C4 + C5`), cap the subtracted amplitude for `h >= 2`: `capped = if h == 1 { peak_mag } else { peak_mag.min(f1_mag / (h as f32).powf(0.5)) }`.
     - Subtract `SUBTRACT_FACTOR * capped * KERNEL[offset + 2]` (`SUBTRACT_FACTOR = 0.85`, pinned 5-tap kernel `KERNEL: [f32; 5] = [0.25, 0.75, 1.0, 0.75, 0.25]`) for `offset in -2isize..=2` around `peak_bin`, clamping `residual[k] = (residual[k] - sub).max(0.0)`.
  8. **Duplicate check & append:** If `best_f0` is finite, `> 0.0`, and not within `±35 cents` (`|1200.0 * (best_f0 / v.frequency_hz).log2()| <= 35.0`) of any already-extracted voice in `out_voices[..voice_count]`, store `PitchVoice { frequency_hz: best_f0, confidence }` and increment `voice_count`.
- Sort extracted `out_voices[..voice_count]` by `frequency_hz` ascending (`total_cmp`) for deterministic output.

## Pinned CLI Tooling Contracts (`examples/gen_test_wav.rs`, `examples/analyze_wav.rs`)

- **`gen_test_wav` (`--chord "C4,E4,G4"`):**
  - Parse comma-separated note names via existing `parse_note_hz` (error if empty or contains rest).
  - Synthesize each voice with the chosen `--kind` (`sine|saw|pluck|piano`; default `piano` when `--chord` is passed without `--kind`) at amplitude `amp / voices.len() as f64`, and sum sample-by-sample clamped to `[-1.0, 1.0]`.
- **`analyze_wav` (`--max-voices <n>`):**
  - Default `1`, clamped to `1..=MAX_VOICES as u8`, applied via `detector.set_max_voices(max_voices)`.
  - When `max_voices == 1`, keep the exact existing CSV output format unchanged.
  - When `max_voices > 1` in default CSV mode, call `push_samples_poly` / `push_stereo_poly` and print header `time_sec,voice_count,freqs_hz,confidences,rms_db` with semicolon-separated `freqs_hz` (2 decimals) and `confidences` (4 decimals) per frame, followed by summary `voiced_frames=<n> total_frames=<m>`.
  - Note: `--notes` mode continues using `NoteTracker::process` (mono) in `p2-a` because `p2-b` (`TrackerConfig.max_voices` and `process_frame`) is developed in parallel.

## Technical Decisions

1. **Keep MPM for `max_voices == 1`:** Avoids any regression on monophonic latency (short window 2048 samples) and accuracy.
2. **Precomputed log-frequency grid (`10 cents`):** Eliminates `powf`/`log2` calls on the audio thread and gives uniform musical resolution from A0 to C7.
3. **Hann-windowed `long_len` FFT:** Zero-allocations, reuses `realfft`, and provides sufficient frequency resolution for bass chords.
