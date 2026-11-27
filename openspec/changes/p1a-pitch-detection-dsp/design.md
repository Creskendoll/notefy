# Design: P1A — Pitch Detection DSP

## Context
Runs in parallel with `p1b` and `p1c` after `p0` froze `PitchEstimate` and the `PitchDetector` signatures (`CONTRACTS.md §4, §5.1`). The user requires tracking down to **A0 (27.5 Hz)** (piano/general instruments), which drives the window size.

## Goals / Non-Goals

**Goals:**
- ±5 cents accuracy on clean tones A0–C7, strong octave-error resistance on harmonic-rich tones.
- Zero allocations on the audio path; bounded, small CPU cost.
- Display latency as low as the register allows (short window for mid/high notes).

**Non-Goals:** polyphony, note naming, UI.

## Decisions

### Algorithm: McLeod Pitch Method (MPM) with FFT-based NSDF
- Normalized square difference function `nsdf(τ) = 2·r(τ) / m(τ)` where `r` is autocorrelation (computed with `realfft`: FFT of zero-padded window → |X|² → IFFT) and `m(τ) = Σ(x_i² + x_{i+τ}²)` (incremental recurrence, O(N)).
- Peak picking: take key maxima (one per positive lobe after the first zero crossing), choose the **first** maximum with `nsdf ≥ k · max_peak`, **k = 0.9** (MPM default 0.8–0.93; 0.9 reduces octave-down errors). Refine with parabolic interpolation over the 3 points around the peak; `frequency = sample_rate / τ_refined`, `confidence = clarity = nsdf(τ_refined)` clamped to `[0, 1]`.
- A candidate with clarity < **0.3** ⇒ unvoiced frame (see conventions).

### Dual analysis window (resolves latency vs. A0)
| Mode | Window length at 48 kHz | Max lag | Used when |
| :--- | :--- | :--- | :--- |
| Short | 2048 samples (~43 ms) | 1024 | always tried first |
| Long | 8192 samples (~171 ms) | 4096 | short result is unvoiced, **or** short f0 < **75 Hz** (E2 82.4 Hz has only ~3.5 short-window cycles; the 0.5 short-mode clarity threshold still rejects unreliable frames. p2 lowered this from 110 Hz to meet the ±60 ms start tolerance for E2–A2 — the shipped value wins) |

Windows scale with sample rate: `len = next_pow2(round(sample_rate · 0.0427))` for short and `next_pow2(round(sample_rate · 0.171))` for long (→ 2048/8192 at 44.1 & 48 kHz, 4096/16384 at 88.2–96 kHz). Both windows are the **last N samples of one shared ring buffer** (length = long window). If short mode finds f ≥ 75 Hz with clarity ≥ 0.5, the long mode is skipped (CPU saving). A0–D2 still use the long window. A0 requires ≥ 2 periods: 2 × 1745 = 3490 < 8192 ✓ (period at 27.5 Hz @ 48 kHz = 1745 samples).
- **Hop:** 256 samples at 44.1/48 kHz (≈ 5.3 ms), scaled by `sample_rate / 48000` and rounded otherwise (`CONTRACTS.md §7`). One `PitchEstimate` per hop; the first estimate is emitted once the *short* window is filled, before that nothing is emitted.
- **Window function:** none for NSDF (the normalisation handles amplitude changes); apply no Hann.
- **Octave-error guard:** if the chosen τ has a peak at τ/2 with nsdf ≥ 0.85·nsdf(τ), prefer τ/2 only when `frequency(τ/2) ≤ 4200 Hz`; (document the final rule in code comments and keep tests for sawtooth/pluck in all octaves).
- **RMS:** over the *short* window (so gating reacts quickly), in dBFS, clamped to [-120, 0].
- **Noise gate:** frame voiced only if `rms_db ≥ noise_gate_db` (default −50). Add 3 dB hysteresis on release (stay voiced until `rms_db < gate − 3`) to avoid chatter.

### Pre-allocation & real-time safety
`prepare(sample_rate)` allocates: the ring buffer, FFT plans (`RealFftPlanner` is used only here and dropped/kept), scratch buffers for both window sizes, complex spectrum buffers. `push_*` uses `process_with_scratch` (non-allocating) and fixed buffers only. `push_stereo` downmixes in a 256-sample stack array loop. `reset()` zeroes buffers with `fill(0.0)`.

### Performance budget (measured, not guessed)
Add an `#[ignore]` test `perf_budget` (run with `cargo test -p notefy-dsp --release -- --ignored`): processing 10 s of an A0 sine @ 48 kHz (worst case: long mode every hop) must take **< 0.5 s** (≥ 20× real time, i.e. < 5% of one core). If it fails, increase the long-mode hop to 512 internally (still emitting every 256 by repeating the last long result is **not** allowed — emit only on actual analysis).

### Tooling
- `gen_test_wav --kind {sine|saw|pluck|piano|melody} --freq <Hz> --dur <s> --rate <Hz> --out <file>` and `--melody "E2:0.5,G2:0.5,A2:0.5,..."` producing mono 16-bit (default) or 32-bit-float WAV. Deterministic (fixed PRNG seed for pluck noise).
- `analyze_wav <file.wav> [--gate-db -50]`: reads 16/24-bit int or 32-bit float, any channel count (downmix with `push_stereo` for 2 ch, average for >2), prints a CSV header `time_sec,freq_hz,confidence,rms_db,voiced` and one line per estimate, then a summary line `median_freq_hz=… voiced_ratio=…`. Unsupported format ⇒ clear error and exit code 2. (p2 extends it with `--notes`.)

## Risks / Trade-offs
- **Latency for bass/piano lows:** ≤ ~85 ms (half of the long window) — accepted by the user's choice of A0.
- **Real piano low notes:** weak fundamental, strong harmonics: MPM is generally robust, but real recordings need the user's ear; the synthetic `piano` generator deliberately weakens the fundamental below ~100 Hz to cover this.
- **Chords** will produce unstable clarity; they should end up unvoiced/low confidence, not crash.
