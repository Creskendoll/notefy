# Tasks: p2-plugin-integration

> Read `openspec/PLAN.md` and `openspec/CONTRACTS.md` first. Start from the merge of p1a + p1b + p1c. First step: read the three Phase-1 reports (deviations / workarounds) and fix them.

## 0. Merge & Reconcile

- [x] 0.1 Merge `p1a`, `p1b`, `p1c` into main; `cargo test --workspace` must be green before any new code.
- [x] 0.2 Resolve every workaround/deviation listed in the Phase-1 reports; if a signature changed, update `CONTRACTS.md` in the same commit and list it in the final report.

## 1. Wire Audio Thread → Ring Buffer → UI

- [x] 1.1 Create `crates/notefy-plugin/src/pipeline.rs` (`AudioShared`, `UiPipeline`, ring capacity 256) per `design.md`.
- [x] 1.2 `lib.rs`: channel creation in `default()`; `initialize()` (prepare + publish sample rate + bump epoch); `reset()`; `process()` (skip when editor closed; `push_stereo`/`push_samples`; drop-and-count on full; never touch samples).
- [x] 1.3 `editor.rs`: epoch/re-open handling, drain loop, stall rule (250 ms), snapshot construction, `NotefyUi::show`, apply `UiActions`; `apply_theme` in the `build` closure; keep the `ResizableWindow` (min 480×300).
- [x] 1.4 `analyze_wav.rs`: add `--notes` (design.md). Keep the p1a CSV mode as default.

## 2. Automated Tests

- [x] 2.1 `crates/notefy-dsp/tests/pipeline.rs`: the scripted-melody e2e test at 44.1/48 kHz × block sizes 64/512 (design.md).
- [x] 2.2 Unit tests in `notefy-plugin`: `UiPipeline` with a hand-fed ring — epoch change clears state; stale frames discarded on re-open; stall closes active note; full ring drops and counts; `clear_history` keeps active note; style toggle flips names.
- [ ] 2.3 Real-time safety: run `cargo test -p notefy-plugin` in debug (assert_process_allocs active) with a test that calls the processing helper (factor `process` body into `fn process_block(&mut self, l:&mut [f32], r:&mut [f32])` so it is testable without a host) on 10 s of audio, verifying samples unchanged and no abort. **Reopened 2026-11-27:** the test exists but calls the helper outside nih-plug's `process_wrapper`, so `assert_process_allocs` never runs; `p2-fixes` 2.x adds an explicit `assert_no_alloc` proof.

## 3. Checkpoint 2 — Automated Validation

- [x] 3.1 `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `scripts/check-isolation.sh`.
- [x] 3.2 `cargo xtask bundle notefy-plugin --release` → `Notefy.vst3` / `Notefy.clap` exist.

## 4. Checkpoint 2 — Manual Validation

- [x] 4.1 **[AGENT]** Generate with `gen_test_wav` a melody WAV and run `analyze_wav -- --notes <wav>`; paste the printed events (expect the scripted notes).
- [ ] 4.2 **[AGENT, needs a display + audio loopback, optional]** Standalone: `cargo run -p notefy-plugin --release` with a working backend, play a melody WAV through it (or use JACK/ALSA loopback) and verify HUD + timeline react.
- [ ] 4.3 **[USER, FL Studio on Windows/macOS]** Load `Notefy.vst3` on a mixer insert with a plain instrument track and verify: live note readout and cents bar, scrolling timeline, Freeze/Clear/`#`/`b`, **no audio glitches** (play at 64-sample and 1024-sample buffer sizes), close/reopen window during playback (no stale burst), transport stop/start (no stuck active note), project sample rate 44.1 vs 48 kHz. Report anything odd including CPU usage.

## 5. Definition of Done

- [ ] 5.1 Tag `checkpoint-2`. Final report per `PLAN.md` protocol item 5, including list of cross-crate fixes and user test results/notes.

## 6. Verification Addendum (2026-11-27)

`VERIFICATION.md` records the re-run of the gate on `main @ ac539a1`. Summary:

- 11/15 tasks; `2.3`, `4.2`, `4.3`, `5.1` remain open and `checkpoint-2` is not tagged.
- `3.2` had been signed off against a bundle built before the p2 commit; it was re-run successfully (`Notefy.vst3` / `Notefy.clap` rebuilt 2026-11-27 10:00).
- `4.1` was reproduced: the scripted melody yields exactly 6 events (E2, G2, A2, A0, A4, C6) with the expected cents.
- The real-time test (`2.3`) runs outside nih-plug's `process_wrapper`, so it does not prove allocation freedom; see `p2-fixes` task 2.x.
- The p2-to-p3a seam (`UiPipeline` config / `window_sec`) is missing; see `p2-fixes` task 3.x.
- The `pitch.rs` short-window cutoff change (110 → 75 Hz) is a cross-crate fix that must be listed in the final report and reflected in `p1a/design.md`.

Remaining work is planned in `openspec/changes/p2-fixes/`; do not archive this change or tag `checkpoint-2` before it lands.
