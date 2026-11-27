# Tasks: p1 — Polyphonic DSP Types & Contracts

## 1. Implement Polyphonic Frame Types

- [x] 1.1 Add `pub const MAX_VOICES: usize = 8`, `PitchVoice`, and `PitchFrame` (with `Default`, `voices()`, `from_mono()`, `primary_estimate()`) to `crates/notefy-dsp/src/types.rs`. Verify `cargo check --workspace` succeeds.
- [x] 1.2 Confirm `MAX_VOICES`, `PitchVoice`, and `PitchFrame` are re-exported from `crates/notefy-dsp/src/lib.rs` (`pub use types::*;`).

## 2. Unit Tests

- [x] 2.1 Add unit tests in `crates/notefy-dsp/src/types.rs` (`pitch_frame_default_is_empty`, `pitch_frame_voices_clamps_to_max_voices`, `pitch_frame_mono_roundtrip_voiced_and_unvoiced`, `pitch_frame_rejects_nan_frequency`) and verify `cargo test -p notefy-dsp types::tests` passes.

## Manual Validation Checkpoint

- [x] `[AGENT]` Run full workspace checks:
  - `cargo fmt --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - `powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1`

## Definition of Done

- All task checkboxes above are ticked.
- All `AGENTS.md` Section 2 workspace checks pass on the branch.
- Report lists files changed and verification output.
