# Proposal: P1-FIXES — Close the Verification Gaps of P0/P1

> **Status 2026-11-27: implemented in PR #10 on top of `p2`.** This change originally merged as
> planning/docs only (PR #7); PR #10 adds the seam/tests/script and delta wording described below.
> `p2-fixes` should verify/reuse this work rather than duplicate it.

- **Read first:** `openspec/PLAN.md` (dependency DAG, ownership, execution protocol), `openspec/CONTRACTS.md` (§1 toolchain/tooling, §3 conventions, §5 signatures).
- **Depends on:** `p0`, `p1a`, `p1b`, `p1c` (all merged on `main`).
- **Merged after:** `p2-plugin-integration` (it landed on `main` first and already edits the same `crates/notefy-plugin/src/lib.rs`; this change rebased onto it and wraps p2's analysis in `process_buffer`).
- **Parallelizable with:** nothing in the DAG; the documentation part may overlap `p3b` read-only.
- **Owned Crates / Files:** `crates/notefy-plugin/src/lib.rs` (test module + one private helper), `crates/notefy-ui/src/lib.rs` (test module only), `scripts/check-isolation.ps1` (new), `docs/manual-testing.md` (new), and the pre-archive wording fixes in `openspec/changes/p1b-note-tracker-dsp/specs/note-event-tracking/spec.md` and `openspec/changes/p1c-visualizer-ui/specs/note-timeline-ui/spec.md`.
- **No spec-level behavior changes** (`.openspec.yaml` sets `skip_specs: true`): this change adds regression tests, a Windows-native isolation runner and the manual test runbook, and corrects two in-flight delta texts to match the already-shipped behavior.

## Why

The `p0`/`p1` verification found no behavioral defects but left gaps that block a clean archive:

| Verification issue | Resolution in this change |
| :--- | :--- |
| `process()` passthrough had no automated proof (bit-exact audio, 0/4096-sample blocks) | Add a testable `process_buffer` seam and plugin unit tests |
| `p1c` double-click → re-enable auto-framing had no automated test | Add a deterministic `egui` double-click test |
| `scripts/check-isolation.sh` cannot run on this Windows box (`bash` resolves to WSL with no distro) | Add `scripts/check-isolation.ps1`, which locates Git Bash and forwards the exit code |
| No written procedure for the `[USER]`/`[AGENT]` manual checks | Add `docs/manual-testing.md` with numbered, reproducible checks and a sign-off table |
| `p1b` spec says `avg_cents` averages all valid frames; code intentionally excludes out-of-band frames | Amend the delta wording to match the shipped behavior before archive |
| `p1c` spec says "accent colour" for the active block; implementation uses `ACTIVE_NOTE` (amber) per design | Amend the delta wording to match the design |
| Manual tasks remain open: `p0` 4.3, `p1a` 4.3, `p1c` 3.4/3.5 | Execute the runbook, record results, tick the source tasks |

## What Changes

- Extract the passthrough/analysis body of `NotefyPlugin::process` into a private `process_buffer(&mut self, &mut Buffer) -> ProcessStatus` seam (p2's existing `process_channels` analysis now sits behind it and must keep the no-write contract) and add unit tests:
  - stereo and mono buffers stay **bit-exact** (`f32::to_bits` comparison) and `ProcessStatus::Normal` is returned;
  - 0-sample and 4096-sample blocks do not panic.
- Add a `notefy-ui` test that sets manual panning, performs a synthetic double-click on the timeline, and asserts auto-framing is re-enabled and converges back.
- Add `scripts/check-isolation.ps1` as the Windows-native entry point for the existing isolation assertions. It reuses `check-isolation.sh` (no duplicated logic) by locating `bash.exe` (Git for Windows) and exiting with its status, with a readable error when Git Bash is missing.
- Add `docs/manual-testing.md`: prerequisites, automated pre-flight gate (M0), manual check matrix (M1–M4), expected results, failure-report template, sign-off table. Every manual task in `p0`/`p1a`/`p1c` maps to a numbered section.
- Amend two in-flight delta specs (wording only):
  - `p1b` `note-event-tracking`: state that `avg_cents`/`confidence` average valid frames whose pitch lies inside the note's hysteresis band.
  - `p1c` `note-timeline-ui`: state that the active block uses the active-note colour (`#FFB74D`), not the accent colour.
- Record the manual sign-off and tick `p0` 4.3, `p1a` 4.3, `p1c` 3.4 and 3.5 when the runbook passes.

**Out of Scope:** guitar tabs (Iteration 2), p2 DSP/UI wiring, p3a parameters, README/CI changes (`p3b`), any change to `types.rs`, `CONTRACTS.md`, `Cargo.toml`/`Cargo.lock`, or audio/UI behavior.

## Capabilities

### New Capabilities
None. This change adds tests, tooling and documentation only; it deliberately changes no observable behavior. Per the schema, `skip_specs: true` records that decision.

### Modified Capabilities
None at the system-spec level. The two text edits above correct in-flight change deltas before they are synced into `openspec/specs/`.

## Impact

- `crates/notefy-plugin`: one private seam plus tests; no dependency or behavior change. p2's existing analysis now flows through `process_buffer`.
- `crates/notefy-ui`: tests only.
- Tooling: new `scripts/check-isolation.ps1`; existing `check-isolation.sh` unchanged and still used by Linux CI.
- Docs: new `docs/manual-testing.md` (p3b may link it from `README.md`).
- Source changes `p0`, `p1a`, `p1c`: manual task checkboxes updated after a successful runbook pass.
