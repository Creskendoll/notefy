# Tasks: p2-a — Multi-F0 Polyphonic Pitch Detector

## 1. Implement Multi-F0 Estimator

- [x] 1.1 Create `crates/notefy-dsp/src/multi_f0.rs` with `MultiF0Workspace::new(&mut RealFftPlanner<f32>, win_len: usize, sample_rate: f32)` and `analyze(&mut self, ring: &[f32], write_pos: usize, sample_rate: f32, max_voices: u8, out_voices: &mut [PitchVoice; MAX_VOICES]) -> u8` using the pinned 10-cent grid (`A0..=C7`), 8-harmonic weighted salience, residual-energy confidence (`>= 0.60` on clean chords), bounded `max_voices * 2` loop, `best_i - 120` octave guard, and octave-safe 10-harmonic 5-tap subtraction (`[0.25, 0.75, 1.0, 0.75, 0.25]`).
- [x] 1.2 Wire `MultiF0Workspace` into `PreparedState` and `PitchDetector` in `crates/notefy-dsp/src/pitch.rs`: add `set_max_voices`, `max_voices`, `push_samples_poly`, and `push_stereo_poly`. Keep `max_voices == 1` on the existing MPM path and preserve `max_voices` across `prepare()`. Export `multi_f0` in `crates/notefy-dsp/src/lib.rs`.

## 2. Tests & CLI Tooling

- [x] 2.1 Add `crates/notefy-dsp/tests/multi_f0.rs` covering: `mono_mode_preserves_mpm_accuracy`, `detects_c_major_triad_c4_e4_g4` (also asserting `confidence >= 0.60` per voice), `detects_octave_and_fifth_dyads`, `enforces_max_voices_cap`, and `silence_and_empty_slices_emit_no_voices`. Run `cargo test -p notefy-dsp --test multi_f0`.
- [x] 2.2 Update `crates/notefy-dsp/tests/no_alloc.rs` to also test `push_samples_poly` and `push_stereo_poly` with `max_voices = 4` inside `assert_no_alloc`. Run `cargo test -p notefy-dsp --test no_alloc`.
- [x] 2.3 Update `crates/notefy-dsp/examples/gen_test_wav.rs` (add `--chord "C4,E4,G4"` mixing each voice at `amp / voices.len()`) and `crates/notefy-dsp/examples/analyze_wav.rs` (add `--max-voices <n>` flag with pinned multi-voice CSV output `time_sec,voice_count,freqs_hz,confidences,rms_db`; keep `--notes` mono until `p2-b` lands). Verify locally by generating a chord WAV and analyzing it with `--max-voices 4`.

## Manual Validation Checkpoint

- [x] `[AGENT]` Run CLI round-trip:
  `cargo run -p notefy-dsp --example gen_test_wav -- --kind piano --chord "C4,E4,G4" --rate 48000 --out target/test_chord.wav`
  `cargo run -p notefy-dsp --example analyze_wav -- target/test_chord.wav --max-voices 4`
  Verify C4 (~261.6 Hz), E4 (~329.6 Hz), and G4 (~392.0 Hz) are reported.
- [x] `[AGENT]` Run workspace checks:
  - `cargo fmt --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - `powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1`

## Definition of Done

- All task checkboxes above are ticked.
- All `AGENTS.md` Section 2 workspace checks pass on the branch.
- Report lists files changed and verification output.
