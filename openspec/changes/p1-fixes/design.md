# Design: P1-FIXES — Verification Hardening and Manual Runbook

## Context

See `proposal.md` for motivation. Current state after p0/p1:

- `NotefyPlugin::process` (`crates/notefy-plugin/src/lib.rs:90`) was a no-op returning `ProcessStatus::Normal` when this plan was written; p2 landed first and moved analysis into `process_channels`, so the `process_buffer` seam now wraps that body. `AUDIO_IO_LAYOUTS` is stereo 2→2 + mono 1→1.
- `notefy-ui` already has headless tests driving `egui::Context::run` with synthetic pointer clicks (`crates/notefy-ui/src/lib.rs:149-210`), but no test for `response.double_clicked()` in `timeline::show`.
- `scripts/check-isolation.sh` passes under Git Bash; the `bash` on `PATH` is `C:\WINDOWS\system32\bash.exe` (WSL, no distro installed).
- p1b's `NoteStats::push_if_consistent` (`crates/notefy-dsp/src/tracker.rs:136`) intentionally excludes frames outside the hysteresis band; p1c paints the active block with `theme::ACTIVE_NOTE` (amber).
- Pinned nih-plug `de42101`: `Buffer` can be constructed with `Buffer::default()` + `unsafe set_slices` (nih-plug's own tests do this), but `Transport` has private fields and no public constructor, so a mock `ProcessContext` cannot be implemented outside nih-plug.

## Goals / Non-Goals

**Goals:**
- Make the passthrough and double-click contracts regression-tested.
- Make the documented verification gate runnable on this Windows machine.
- Make every open manual task executable from one written runbook.

**Non-Goals:**
- Any behavior change to DSP, UI painting, plugin constants, or parameter handling.
- Mocking nih-plug's `ProcessContext` (not constructible with the pinned rev).
- Replacing the bash isolation script used by Linux CI.
- Editing `README.md` / CI (owned by `p3b`).

## Decisions

### 1. `process_buffer` seam and passthrough tests

Add to `impl NotefyPlugin`:

```rust
/// Called by `process()`. p2 extends the body with analysis; it must only read
/// `buffer` and never write to it (nih-plug has already copied input to output).
fn process_buffer(&mut self, buffer: &mut Buffer) -> ProcessStatus {
    let is_open = self.params.editor_state.is_open();
    self.process_channels(buffer.as_slice_immutable(), is_open);
    ProcessStatus::Normal
}
```

`process()` becomes a one-line delegate: `self.process_buffer(buffer)`. The analysis body is unchanged from p2; only the seam is new.

Tests live in the existing `#[cfg(test)] mod tests` in `crates/notefy-plugin/src/lib.rs`, using a local `Buffer` builder that mirrors nih-plug's `buffer.rs` test:

```rust
fn buffer_from(channels: &mut Vec<Vec<f32>>) -> Buffer<'_> { /* Buffer::default() + unsafe set_slices */ }
```

Test names and assertions:

| Test | Assertion |
| :--- | :--- |
| `stereo_passthrough_is_bit_exact` | 2 ch × 128 samples with distinct non-zero values: after `process_buffer`, every sample's `f32::to_bits` equals the pre-call value; returns `ProcessStatus::Normal` |
| `mono_passthrough_is_bit_exact` | same with 1 ch × 128 samples (covers the 1→1 layout) |
| `empty_block_is_noop` | `set_slices(0, …)`: returns `Normal`, `buffer.is_empty()`, no panic |
| `large_block_is_noop` | 2 ch × 4096 samples: returns `Normal`, unchanged, no panic |

Rationale: `process()` cannot be called in a unit test because `Transport` cannot be constructed outside nih-plug; testing the seam is the strongest achievable in-crate proof. Bit comparison (not `==` on floats) makes the check literal for `-0.0`/NaN inputs. The closed-editor path is covered here; p2's `process_block_10s_passthrough_and_rt_safe` covers the open-editor analysis path.

Alternative rejected: refactor the whole plugin into a trait-tested core — disproportionate for a no-op passthrough.

### 2. `scripts/check-isolation.ps1`

A thin Windows entry point that reuses the existing script (no duplicated assertions):

```powershell
#!/usr/bin/env pwsh
# Finds Git Bash (WSL bash has no distro on this machine) and runs check-isolation.sh.
```

Search order, first existing file wins:

1. `$env:ProgramFiles\Git\bin\bash.exe`
2. `${env:ProgramFiles(x86)}\Git\bin\bash.exe`
3. `$env:LOCALAPPDATA\Programs\Git\bin\bash.exe`
4. `(Get-Command git -ErrorAction SilentlyContinue).Source` → `<git>\..\bin\bash.exe`
5. `where.exe bash.exe`, skipping any path under `\Windows\System32\` or `\WindowsApps\`

If none exists: print `check-isolation.ps1: Git Bash not found; install Git for Windows or run scripts/check-isolation.sh from a Linux CI job` to stderr and `exit 1`. Otherwise `& $bash (Join-Path $PSScriptRoot 'check-isolation.sh')` and `exit $LASTEXITCODE`; stdout/stderr pass through unchanged.

Rationale: one implementation of the assertions, CI keeps the `.sh`, and the DoD command works from PowerShell. Alternative rejected: duplicate the `cargo tree` checks in PowerShell (drift risk).

### 3. `double_click_restores_auto_framing` test

Test-only change in `crates/notefy-ui/src/lib.rs`; no production refactor.

1. Run one frame with `base_snapshot(10.0)` on a 900×520 screen rect.
2. Set `ui.state.manual_view = true` and `ui.state.view = (21.0, 45.0)` directly (the wheel path itself is already covered by `manual_scroll_clamps_to_a0_c8`; driving `smooth_scroll_delta` in a headless context would test egui's smoothing, not Notefy's logic).
3. Send two click cycles inside the timeline (position `(500, 300)`; timeline starts at `y = HUD_HEIGHT + 1 = 121`) across four `ctx.run` frames, with `RawInput.time = Some(1.0)`, `1.1`, `1.2`, `1.3` respectively (all gaps < egui's default `max_double_click_delay = 0.3`).
4. Assert `!ui.state.manual_view`.
5. Run 60 more frames and assert `ui.state.view` is within 0.5 semitones of the `auto_frame` target for the snapshot's events and span ≥ 24 semitones.

Rationale: deterministic, uses the same event style as the existing passing click tests, and covers the wiring from `response.double_clicked()` to `NotefyViewState`.

### 4. `docs/manual-testing.md`

One runbook, no duplicate steps in `README.md` (p3b links to it later). Numbered checks:

| ID | Owner | Source task | Content |
| :--- | :--- | :--- | :--- |
| M1 | `[USER]` | p0 4.3 | FL Studio install/scan, mixer insert, bypass null-test, window 900×520 → min 480×300, close/reopen ×5 |
| M2 | `[AGENT]` | p0 4.1/4.2 | Standalone `--help`, `--backend wasapi` and `--backend dummy` launch; preview launch |
| M3 | `[USER]` (+ `[AGENT]` stand-in) | p1a 4.3 | `gen_test_wav`/`analyze_wav` for E2/A0/A4/C7 with expected Hz, then one real recording vs a tuner app |
| M4 | `[AGENT]` + `[USER]` | p1c 3.4/3.5 | Preview interaction: Freeze, Clear, `#`/`b`, tooltip, wheel, double-click, resize, `Space`/`L`/`E`; 100 %/200 % scaling readability |
| M0 | `[AGENT]` | p1-fixes | Pre-flight gate: fmt, clippy, tests, `scripts/check-isolation.ps1`, `perf_budget` |

The document also contains the exact commands, expected outputs (e.g. `median_freq_hz=82.41`), a results table (`Date / Machine / Build / Check / Result / Evidence`), and a failure template (steps, expected vs actual, screenshot/log, OS + FL version).

Manual checks are performed **after** M0 passes. Passing M1–M4 ticks the corresponding source tasks; a failure opens a new change instead of ticking.

### 5. Delta wording corrections (no code change)

- `openspec/changes/p1b-note-tracker-dsp/specs/note-event-tracking/spec.md`, requirement *Flicker-Free Note Stabilization and Lifecycle*: replace "`avg_cents` = mean ... over valid frames of the note" with "... over valid frames whose pitch lies inside the note's hysteresis band (frames outside the band are transition/glitch frames and are excluded from running statistics)". This is the shipped behavior (`NoteStats::push_if_consistent`).
- `openspec/changes/p1c-visualizer-ui/specs/note-timeline-ui/spec.md`, scenario *Sequence and active note rendering*: change "the active block (accent colour)" to "the active block (active-note colour `#FFB74D`, `theme::ACTIVE_NOTE`)". This matches `design.md`.

Both are pre-archive corrections because neither change has been synced to `openspec/specs/` yet.

## Risks / Trade-offs

- **Merge conflict with p2 on `crates/notefy-plugin/src/lib.rs`** → p2 merged first; this change rebased onto it and kept `process_channels` untouched behind the new `process_buffer` seam. Future work must keep `process_buffer` write-free.
- **Git Bash not installed on another Windows machine** → the wrapper fails fast with an actionable message; Linux CI is unaffected.
- **Headless double-click timing** → explicit `RawInput.time` values keep the two clicks inside egui's 0.3 s window; the test asserts state, not rendered pixels.
- **Tests allocate in setup** → acceptable; the audio-path no-allocation guarantee is already enforced by `crates/notefy-dsp/tests/no_alloc.rs` and `assert_process_allocs`.
- **Manual checks cannot be automated** → that is the point of the runbook; M1/M3/M4 remain user-gated and are recorded, not invented.
