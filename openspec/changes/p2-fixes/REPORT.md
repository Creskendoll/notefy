# Final Report: p2-fixes

Date: 2026-11-27. Branch `p2-fixes`, started from `origin/main @ 68bd3f7`.
Gate: Windows 10 x86_64-msvc, rustc/cargo 1.100.0, debug profile for all tests.

## Result

Automated work for Checkpoint 2 is complete: the real-time allocation proof now executes, the
`p3a` pipeline seam exists and is frozen, the carried `p1-fixes` tests/tooling are present and
green, the runbook has p2 evidence, and every automated gate passes. `checkpoint-2` is **not yet
tagged**: `PLAN.md` D11 / task 7.4 require the `[USER]` FL Studio sign-off, which is still open.

## Files changed

| File | Change |
| :--- | :--- |
| `crates/notefy-plugin/Cargo.toml` | Dev-dependency `assert_no_alloc` from the same git source spec `nih_plug` pins (not the crates.io copy). |
| `Cargo.lock` | Only the new `notefy-plugin → assert_no_alloc (git)` edge. |
| `crates/notefy-plugin/src/lib.rs` | 10 s block loop wrapped in `assert_no_alloc`; added `editor_closed_process_allocates_nothing`, `reset_bumps_epoch_and_restarts_detector`, `sample_rate_change_reinitializes_snapshot`; passthrough loop reports mismatches without asserting inside the guard. |
| `crates/notefy-plugin/src/pipeline.rs` | `window_sec` field + `config()/set_config()/window_sec()/set_window_sec()` (clamped 2…30); snapshot reads the field; tests `set_config_updates_snapshot_and_style`, `window_sec_is_clamped`. |
| `openspec/changes/p2-fixes/tasks.md` | Ticked completed tasks; 7.3–7.5 remain open (user sign-off/tag/archive). |
| `openspec/changes/p2-fixes/REPORT.md` | This report. |
| `docs/manual-testing.md` | Result rows for this branch's M0/M5 runs. |
| `openspec/changes/p2-plugin-integration/VERIFICATION.md` | Noted that the PowerShell isolation wrapper now exists. |

No DSP or UI behaviour changed. The only cross-crate DSP change in the shipped tree is the p2
75 Hz short-window cutoff, documented below.

## Real-time allocation proof

`Editor::process` is still a one-line delegate to `process_buffer`. The 10 s passthrough test and
the closed-editor path are wrapped in `assert_no_alloc` from
`assert_no_alloc 1.1.2 (git+…nested-permit-forbid#a6fb4f62)`, i.e. the package instance whose
allocator `nih_plug` installs in debug builds. Assertions stay outside the guard.

Mutation checks (temporary code, reverted; `cargo test -p notefy-plugin`, debug):

1. `output[0][0] = 1.0` inside `process_buffer` →
   `stereo_passthrough_is_bit_exact` failed with `left: [1065353216, …]` vs
   `right: [3206797066, …]` (first sample changed).
2. `let _ = vec![0u8; 1];` inside `process_buffer` →
   `editor_closed_process_allocates_nothing` aborted:

   ```text
   memory allocation of 1 bytes failed
   memory allocation of 30 bytes failed
   skipping backtrace printing to avoid potential recursion
   error: test failed … (exit code: 0xc0000409, STATUS_STACK_BUFFER_OVERRUN)
   ```

Both mutations were reverted; the committed tests pass.

## p3a seam (additive contract bump)

`CONTRACTS.md §5.6` freezes:

```rust
pub fn config(&self) -> TrackerConfig;
pub fn set_config(&mut self, config: TrackerConfig); // forwards to NoteTracker::set_config
pub fn window_sec(&self) -> f32;
pub fn set_window_sec(&mut self, sec: f32);          // clamped 2.0..=30.0
```

`snapshot()` now reads the `window_sec` field; `set_config` updates the snapshot style and the
tracker without splitting the active note.

## 75 Hz short-window cutoff (only cross-crate DSP change)

`SHORT_ACCEPT_MIN_HZ = 75.0` in `crates/notefy-dsp/src/pitch.rs` (p2 lowered it from p1a's
110 Hz) is kept: the p2 e2e tolerances (±60 ms for notes ≥ 75 Hz) and the shipped tests depend on
it. Already documented in `p1a/design.md` and `CONTRACTS.md §7`; no code change here.

## Carried `p1-fixes` work (landed via PR #10)

`process_buffer` seam, stereo/mono/empty/4096 passthrough tests,
`double_click_restores_auto_framing`, `scripts/check-isolation.ps1`, and the two delta wording
corrections are all present on `main` and pass. `check-isolation.ps1` was re-verified on this
branch: exit 0 prints `crate isolation OK (egui 0.31.1 only)`; with Git Bash hidden it prints the
documented error and exits 1.

## Gate evidence (7.1, 7.2)

| Check | Result |
| :--- | :--- |
| `cargo fmt --check` | pass |
| `cargo clippy --workspace --all-targets -- -D warnings` | pass |
| `cargo test --workspace` | pass: dsp 44 + 1 ignored (`perf_budget`), `no_alloc` 1, `pipeline` 1, plugin 21, ui 14, 0 failed |
| `scripts/check-isolation.ps1` | pass, exit 0 |
| `cargo xtask bundle notefy-plugin --release` | pass; `Notefy.vst3` (dll) and `Notefy.clap` written 2026-11-27 11:26, after the last source change |
| M5 `gen_test_wav` → `analyze_wav --notes` | pass, `count=6` (identical to the p2 reference output) |
| M5 standalone `--backend dummy` | window opened, title `Notefy`, no panic (killed after 6 s) |

M5 output:

```text
start_sec end_sec label cents confidence
0.0427 0.5387 E2 -0.0 0.99
0.5440 1.0293 G2 -0.0 0.99
1.0347 1.5413 A2 +0.3 0.99
1.8720 2.6187 A0 +0.6 0.97
2.6240 3.1253 A4 +0.0 1.00
3.1413 3.4987 C6 -0.1 1.00
count=6
```

## Deviations from `CONTRACTS.md`

None beyond the additive §5.6 accessors already drafted there.

## Workarounds / notes for `p3a` and `p3b`

- `DEFAULT_WINDOW_SEC` remains the initial value only (`UiPipeline::new`); p3a must drive
  `set_window_sec()` from the parameter and must not add a second source of truth.
- The plugin graph intentionally contains two `assert_no_alloc` package instances (crates.io for
  `notefy-dsp`, nih_plug's git fork for `notefy-plugin`). Keep the dev-dependency source spec
  identical to `nih_plug`'s; `cargo tree -d` is the check.
- `dropped_frames` is cumulative and never reset; it is a debug-only diagnostic.
- `p1-fixes` remains an unarchived planning record (its implementation lives in PR #10 and this
  change).

## Remaining `[USER]` checks

- **7.3 FL Studio (Windows)**: M5 checklist — live HUD + cents, scrolling timeline,
  Freeze/Clear/`#`/`b`, no glitches at 64 and 1024 samples, close/reopen during playback (no stale
  burst), transport stop/start (no stuck note), 44.1 vs 48 kHz. Record in
  `docs/manual-testing.md`.
- **7.4** Tick `p2-plugin-integration` 2.3/4.2/4.3/5.1 and tag `checkpoint-2` only after 7.3
  passes.
- **7.5** Archive `p2-plugin-integration` and `p2-fixes`, then sync specs.
