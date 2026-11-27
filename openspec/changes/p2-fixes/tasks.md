# Tasks: p2-fixes

> Read `openspec/PLAN.md`, `openspec/CONTRACTS.md` (§5.6, §6, §7) and
> `openspec/changes/p2-plugin-integration/VERIFICATION.md` first.
> Start from `main` (p2 merged). Do not edit `notefy-dsp` algorithms, `types.rs` or `Cargo.lock`
> beyond the dev-dependency edge recorded in 2.1.

## 0. Reconcile the Records

- [x] 0.1 Update `openspec/changes/p1a-pitch-detection-dsp/design.md` (lines about the dual-window cutoff): 110 → 75 Hz with the p2 rationale, and add the “Short-window accept cutoff | 75 Hz” row to `openspec/CONTRACTS.md §7`.
- [x] 0.2 Add a “superseded for implementation” banner to `openspec/changes/p1-fixes/{proposal,tasks}.md` pointing at this change; leave its boxes unticked and do not archive it.

## 1. Production Seam and Passthrough Tests (carried from p1-fixes 1.x)

- [x] 1.1 `crates/notefy-plugin/src/lib.rs`: add `fn process_buffer(&mut self, buffer: &mut Buffer) -> ProcessStatus` that reads `params.editor_state.is_open()`, calls `process_channels(buffer.as_slice_immutable(), is_open)` and returns `Normal`; make `Plugin::process` a one-line delegate. Keep `#[cfg(test)] process_block` for the detection path.
- [x] 1.2 Add the `Buffer::default()` + `unsafe set_slices` builder and tests `stereo_passthrough_is_bit_exact`, `mono_passthrough_is_bit_exact`, `empty_block_is_noop`, `large_block_is_noop`; compare `f32::to_bits`, assert `ProcessStatus::Normal`.
- [x] 1.3 Mutation check: temporarily write `output[0][0] = 1.0` inside `process_buffer`, run `cargo test -p notefy-plugin`, confirm `stereo_passthrough_is_bit_exact` fails, revert; paste the failure in `REPORT.md`.

## 2. Real-Time Allocation Proof

- [x] 2.1 `crates/notefy-plugin/Cargo.toml`: add `[dev-dependencies] assert_no_alloc = { git = "https://github.com/robbert-vdh/rust-assert-no-alloc.git", branch = "feature/nested-permit-forbid", features = ["backtrace", "log"] }` (the same source spec nih_plug uses; the lock already pins it to `a6fb4f62…`). Do **not** use the workspace crates.io version and do **not** add a second `#[global_allocator]` — nih_plug installs one in debug.
- [x] 2.2 In `lib.rs`, wrap the 10 s `process_block` loop in `assert_no_alloc(|| …)` and add `editor_closed_process_allocates_nothing` around `process_buffer`; run it with `cargo test -p notefy-plugin` (debug, where nih_plug's allocator is active).
- [x] 2.3 Mutation check: add `let _ = vec![0u8; 1];` inside `process_buffer`, run the test, confirm the `assert_no_alloc` abort, revert; record it in `REPORT.md`.

## 3. p3a Seam (Contract Bump)

- [x] 3.1 `crates/notefy-plugin/src/pipeline.rs`: add `window_sec` field (default 10.0) and `config()`, `set_config(TrackerConfig)`, `window_sec()`, `set_window_sec(f32)` (clamp 2.0..=30.0); `snapshot()` uses the field.
- [x] 3.2 Tests: `set_config_updates_snapshot_and_style` (labels flip with the passed style), `window_sec_is_clamped` (1.0 → 2.0, 99.0 → 30.0).
- [x] 3.3 Freeze the four accessors in `openspec/CONTRACTS.md §5.6` (already drafted; verify after implementation).

## 4. Lifecycle Coverage

- [x] 4.1 Plugin test: `reset_bumps_epoch_and_restarts_detector` — feed one block, call `NotefyPlugin::reset()`, assert `shared.epoch()` increased and `detector.samples_processed() == 0`.
- [x] 4.2 Sample-rate test: run 1 s at 48 kHz, call `detector.prepare(96_000.0)` + `shared.set_sample_rate(96_000.0)` + `bump_epoch`, feed 1 s at 96 kHz, assert the tracker snapshot reports 96 kHz and events are produced (no panic, no stale timestamp).

## 5. Carried p1-fixes Tooling and UI Test

- [x] 5.1 Add `scripts/check-isolation.ps1` exactly per `p1-fixes/design.md §2`; verify `powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1` prints `crate isolation OK` and exits 0, and exits 1 with the documented message when Git Bash cannot be found.
- [x] 5.2 Add `double_click_restores_auto_framing` to the `notefy-ui` tests per `p1-fixes/design.md §3`; `cargo test -p notefy-ui double_click_restores_auto_framing` passes.
- [x] 5.3 Apply the two wording-only delta corrections from `p1-fixes` 3.2/3.3 (`p1b` `avg_cents` hysteresis-band wording, `p1c` active-block colour `#FFB74D`); no scenario added or removed.

## 6. Documentation and Final Report

- [x] 6.1 `docs/manual-testing.md`: make M0 runnable today (Git Bash direct, note the PowerShell wrapper), add M5 (plugin pipeline: exact `gen_test_wav`/`analyze_wav --notes` commands + expected six rows, optional standalone, `[USER]` FL Studio checklist), and add result rows for the reproduced `--notes` run and the rebuilt bundle.
- [x] 6.2 Write `openspec/changes/p2-fixes/REPORT.md` per `PLAN.md` protocol item 5: files changed, the 75 Hz DSP fix, the four `UiPipeline` accessors, test evidence, workarounds left for p3, remaining `[USER]` checks.
- [x] 6.3 Re-read `p2-plugin-integration/{tasks,design,VERIFICATION}.md`, `PLAN.md`, `CONTRACTS.md` and `p1-fixes/*` after the code lands; correct any statement that no longer matches the shipped tree.

## 7. Checkpoint 2 — Verification

- [x] 7.1 Run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `scripts/check-isolation.sh`, `scripts/check-isolation.ps1`, `cargo xtask bundle notefy-plugin --release`; all pass and the bundle timestamps are after the last source change.
- [x] 7.2 **[AGENT]** Run the M5 `gen_test_wav` → `analyze_wav --notes` sequence and paste the output in `REPORT.md`; if a display exists, run `cargo run -p notefy-plugin --release -- --backend dummy` and record whether the window opens (otherwise “blocked: no display”).
- [ ] 7.3 **[USER, FL Studio on Windows]** Run M5 in FL Studio: live HUD + cents, scrolling timeline, Freeze/Clear/`#`/`b`, no audio glitches at 64 and 1024 samples, close/reopen during playback (no stale burst), transport stop/start (no stuck note), 44.1 vs 48 kHz project. Record pass/fail + evidence in `docs/manual-testing.md`.
- [ ] 7.4 After 7.3 passes: tick `p2-plugin-integration` 2.3/4.2/4.3/5.1, tag `checkpoint-2`, and record the tag hash in `REPORT.md`.
- [ ] 7.5 Archive `p2-plugin-integration` and this change with `openspec archive`, then run `openspec sync specs` (or the archive flow’s sync) so the p2 capability lands in `openspec/specs/`; verify `openspec list` shows both complete.

## Definition of Done

- Every checkbox above is ticked, or the unchecked `[USER]` items are documented as blocked.
- `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `scripts/check-isolation.sh`, `scripts/check-isolation.ps1` and `cargo xtask bundle notefy-plugin --release` pass on the branch.
- The allocation proof actually fails when the seam allocates (mutation recorded in `REPORT.md`).
- `checkpoint-2` exists and points at a commit containing this change.
- `REPORT.md` lists the single cross-crate DSP fix (75 Hz cutoff), the `p1-fixes` carry-over, deviations from `CONTRACTS.md` (only the additive §5.6 accessors) and the remaining `[USER]` checks.
