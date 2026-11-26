# Tasks: p1a-pitch-detection-dsp

> Read `openspec/PLAN.md` and `openspec/CONTRACTS.md` first. Work in worktree/branch `p1a-pitch-detection-dsp` from tag `checkpoint-0`. Do **not** edit `Cargo.toml`, `Cargo.lock`, `lib.rs`, `types.rs`.

## 1. Test signal generators (write first — everything else is tested with them)

- [x] 1.1 Implement `crates/notefy-dsp/examples/gen_test_wav.rs` (CLI per `design.md`; deterministic; kinds `sine`, `saw`, `pluck` (Karplus-Strong, seeded), `piano` (decaying partials, weak fundamental below ~100 Hz), `melody`).
- [x] 1.2 Put the same generators in a `#[cfg(test)] mod testsig` inside `pitch.rs` (an example cannot be imported by tests) so unit tests do not depend on files.

## 2. PitchDetector

- [x] 2.1 `prepare`, `reset`, `set_noise_gate_db`, `samples_processed`, ring buffer + hop scheduling + timestamp bookkeeping (CONTRACTS §5.1, §3 timestamp convention).
- [x] 2.2 FFT-based NSDF + peak picking (k = 0.9) + parabolic interpolation + clarity; unvoiced when clarity < 0.3.
- [x] 2.3 Dual window selection (short 2048 / long 8192 at 48 kHz, scaled by sample rate; switch rule in `design.md`), RMS + gate with 3 dB hysteresis, `push_samples`, `push_stereo` (chunked stack downmix).
- [x] 2.4 Unit tests (names → spec scenarios): `range_sines_and_saws_44k1_48k_96k` (A0…C7, ±5 cents, confidence ≥ 0.7), `weak_fundamental_a1`, `pluck_e2_a4_no_octave_jump`, `silence_then_tone_then_silence`, `below_gate_then_lower_gate`, `white_noise_mostly_unvoiced`, `block_size_independence` (0,1,64,128,256,512,1024,4096 give identical outputs), `timestamps_hop_aligned`, `nan_and_empty_input_safe`, `push_before_prepare_is_noop`, `stereo_downmix_matches_mono`.
- [x] 2.5 `tests/no_alloc.rs`: wrap `push_samples`/`push_stereo` in `assert_no_alloc::assert_no_alloc(|| …)` over 5 s of an A0 sine and 5 s of A4 (both window modes exercised). `#[global_allocator] static A: AllocDisabler = AllocDisabler;` lives in this test file only.
- [x] 2.6 `perf_budget` (`#[ignore]`) per `design.md`; run it with `cargo test -p notefy-dsp --release -- --ignored` and report the measured real-time factor.

## 3. WAV CLI

- [x] 3.1 Implement `analyze_wav.rs` (formats, CSV output, summary, exit code 2 on errors, `--gate-db`).
- [x] 3.2 Add a test (in `pitch.rs` tests or `tests/`) that writes a generated WAV to a temp dir, runs the same code path as the CLI (factor the core into a function in the example file is not testable → instead duplicate minimal logic in the test or invoke the example binary via `std::process::Command` with `env!("CARGO")`), and checks the summary.

## 4. Checkpoint 1A — Verification

- [x] 4.1 `cargo fmt --check`, `cargo clippy -p notefy-dsp --all-targets -- -D warnings`, `cargo test -p notefy-dsp` (all pass; includes `no_alloc`).
- [x] 4.2 **[AGENT]** Generate `e2` (pluck, 82.41 Hz), `a0` (piano, 27.5 Hz), `a4` (saw, 440 Hz), `c7` (sine, 2093 Hz) at 48 kHz and run `cargo run -p notefy-dsp --example analyze_wav -- <file>`; paste the four summary lines in the final report.
- [ ] 4.3 **[USER, optional]** Run `analyze_wav` on a real recording of your instrument and sanity-check the printed Hz (compare with a tuner app).

## 5. Definition of Done

- [x] 5.1 Only owned files changed (`git diff --stat checkpoint-0` shows nothing else). Final report per `PLAN.md` protocol item 5, including the measured performance factor and any deviation from `design.md` constants.
