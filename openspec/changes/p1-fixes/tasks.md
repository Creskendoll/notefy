# Tasks

> **Status 2026-11-27: implemented in PR #10 on top of `p2`.** This change originally merged as
> planning/docs only (PR #7), and `p2-fixes` was planned to carry the implementation. PR #10 now
> contains the `process_buffer` seam/tests, double-click test, `scripts/check-isolation.ps1`, and
> delta wording, so `p2-fixes` should verify/reuse this work instead of duplicating it. Tasks
> 4.3/4.4 remain gated on the `[USER]` FL Studio and scaling checks.

## 1. Passthrough Regression Coverage

- [x] 1.1 In `crates/notefy-plugin/src/lib.rs`, add `fn process_buffer(&mut self, _buffer: &mut Buffer) -> ProcessStatus` returning `ProcessStatus::Normal`, and make `process()` delegate to it; verify `cargo check -p notefy-plugin` and that the diff touches no other production code.
- [x] 1.2 Add the `#[cfg(test)]` buffer builder and tests `stereo_passthrough_is_bit_exact`, `mono_passthrough_is_bit_exact`, `empty_block_is_noop`, `large_block_is_noop` as specified in `design.md` §1; verify `cargo test -p notefy-plugin` passes and each test compares `f32::to_bits` (not float equality).
- [x] 1.3 Verify the no-write contract is enforced: temporarily write `buffer.as_slice()[0][0] = 1.0;` inside `process_buffer`, confirm `cargo test -p notefy-plugin` fails, then revert. Record the observed failure in the final report.

## 2. UI Interaction Test and Windows Isolation Gate

- [x] 2.1 In `crates/notefy-ui/src/lib.rs` tests, add `double_click_restores_auto_framing` exactly as specified in `design.md` §3 (manual state → two synthetic click cycles with `RawInput.time` 1.0/1.1/1.2/1.3 → `!manual_view` → 60 frames converge within 0.5 semitones); verify `cargo test -p notefy-ui double_click_restores_auto_framing`.
- [x] 2.2 Add `scripts/check-isolation.ps1` with the Git Bash search order and exit-code forwarding from `design.md` §2; verify `pwsh -File scripts/check-isolation.ps1` (or `powershell -File …`) prints `crate isolation OK` and exits 0 on this machine, and that the script fails with the documented message when `bash.exe` is unavailable (test with a temporary empty `PATH` override).
- [x] 2.3 Confirm the existing `scripts/check-isolation.sh` is unchanged and still passes under Git Bash (`& "C:\Program Files\Git\bin\bash.exe" scripts/check-isolation.sh`).

## 3. Manual Runbook and Pre-Archive Spec Corrections

- [x] 3.1 Finalize `docs/manual-testing.md` (drafted during this planning pass): run every command it lists on this machine, correct stale paths/flags, and confirm M0–M4 are each self-contained and map to the source tasks listed in `design.md` §4.
- [x] 3.2 Amend `openspec/changes/p1b-note-tracker-dsp/specs/note-event-tracking/spec.md` so the `avg_cents`/`confidence` wording matches `NoteStats::push_if_consistent` (`crates/notefy-dsp/src/tracker.rs:136`); verify the requirement text names the hysteresis-band exclusion.
- [x] 3.3 Amend `openspec/changes/p1c-visualizer-ui/specs/note-timeline-ui/spec.md` so the active block is described as the active-note colour `#FFB74D` (`theme::ACTIVE_NOTE`), not the accent colour; verify the edit is wording-only (no scenario added or removed).

## 4. Verification

- [x] 4.1 Run the full gate: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `scripts/check-isolation.ps1`, and `cargo test -p notefy-dsp --release -- --ignored`; all must pass.
- [x] 4.2 **[AGENT]** Execute runbook checks M2, M4 and the M3 automated stand-in (`gen_test_wav` + `analyze_wav` for E2/A0/A4/C7); record the observed results in `docs/manual-testing.md` and attach the preview screenshot or state "no display available".
- [ ] 4.3 **[USER]** Execute runbook checks M1 (FL Studio install/scan/mixer insert/null test/resize/close-reopen ×5), M3 real-recording sanity check and M4 100 %/200 % scaling review; record pass/fail and evidence in the runbook results table.
- [ ] 4.4 After 4.2 and 4.3 pass, tick the source tasks: `p0` 4.3, `p1a` 4.3 (optional — tick or explicitly drop), `p1c` 3.4 and `p1c` 3.5. Do not tick any task that did not pass; open a new change instead.
- [x] 4.5 Write the final report per `PLAN.md` protocol item 5: files changed, deviations from `CONTRACTS.md` (expected: none), workarounds for `p2` (p2 merged first; `process_buffer` now wraps its `process_channels` analysis and must stay write-free), and remaining `[USER]` items.

## Manual Validation Checkpoint

Run `docs/manual-testing.md` top to bottom on the Windows development machine after 4.1 passes. The change is not complete until M0–M4 have a recorded result and the source manual tasks are updated per 4.4.

## Definition of Done

Reference `openspec/PLAN.md` §"Parallel Execution Protocol" item 5. In addition:

- Every checkbox above is ticked.
- `p1-fixes` has no spec deltas (`skip_specs: true`) and no production behavior change.
- `crates/notefy-plugin/src/lib.rs` still has a no-op `process_buffer`; `p2` is responsible for keeping it write-free when it adds analysis.
- The runbook is the single source for manual checks; `p3b` links to it from `README.md` rather than duplicating it.
