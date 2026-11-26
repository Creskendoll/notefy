# Proposal: P1A — Pitch Detection DSP

- **Read first:** `openspec/PLAN.md`, `openspec/CONTRACTS.md` (§3 conventions, §5.1 signatures)
- **Depends on:** `p0-bootstrap-and-contracts`
- **Parallelizable with:** `p1b-note-tracker-dsp`, `p1c-visualizer-ui`
- **Owned Crates / Files:** `crates/notefy-dsp/src/pitch.rs`, `crates/notefy-dsp/examples/analyze_wav.rs`, `crates/notefy-dsp/examples/gen_test_wav.rs`, `crates/notefy-dsp/tests/no_alloc.rs`. **No `Cargo.toml`/`Cargo.lock`/`lib.rs`/`types.rs` edits** (`realfft`, `hound`, `assert_no_alloc` were pre-declared by p0).

## Why
Notefy needs a real-time-safe, allocation-free monophonic fundamental-frequency (F0) detector for plain instrument recordings spanning **A0 (27.5 Hz) to C7 (2093 Hz)**. It depends only on `PitchEstimate` from p0, so an agent can build and validate it with synthetic waveforms and `.wav` files in parallel with `p1b`/`p1c`.

## What Changes
- Implement `PitchDetector` in `pitch.rs` (McLeod Pitch Method on an FFT-computed NSDF, parabolic peak interpolation, dual analysis window) with the exact API of `CONTRACTS.md §5.1`.
- Add `examples/gen_test_wav.rs`: deterministic synthetic WAV generator (sine, sawtooth, Karplus-Strong pluck, piano-like decaying partials, scripted melodies) — gives the user and the tests reproducible material because **no recordings exist in the repo**.
- Add `examples/analyze_wav.rs`: CLI that reads a WAV and prints per-hop pitch estimates.
- Add `tests/no_alloc.rs`: integration test proving zero allocations inside `push_*`.

**Out of Scope:**
- Note quantization & tracking (`p1b`), plugin wiring (`p2`), guitar tabs (Iteration 2).
- Polyphonic detection; re-attack detection.
- Resampling in the CLI (WAV is analysed at its native sample rate).

## Capabilities

### New Capabilities
- `pitch-detection`: Real-time-safe F0 + confidence estimation covering A0–C7 with silence gating, plus reproducible WAV tooling.

## Impact
- Modifies only the four owned files above.
