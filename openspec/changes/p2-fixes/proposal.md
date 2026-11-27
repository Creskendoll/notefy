# Proposal: P2-FIXES — Close Checkpoint 2 and Unblock P3

- **Read first:** `openspec/PLAN.md`, `openspec/CONTRACTS.md` (§5.6, §6, §7), `openspec/changes/p2-plugin-integration/VERIFICATION.md`.
- **Depends on:** `p2-plugin-integration` (merged on `main` as `ac539a1`; **not** tagged `checkpoint-2` yet).
- **Blocks:** `p3a-host-parameters`, `p3b-docs-and-packaging`. Both are specified to branch from `checkpoint-2`, which this change creates.
- **Owned Crates / Files:** `crates/notefy-plugin/src/{lib,pipeline}.rs`, `crates/notefy-plugin/Cargo.toml` (test dependency only), `crates/notefy-ui/src/lib.rs` (test module only), `scripts/check-isolation.ps1` (new), `docs/manual-testing.md`, and the OpenSpec docs listed in `tasks.md` §6. No DSP algorithm change, no UI behaviour change.
- **No spec-level behaviour change** (`.openspec.yaml` sets `skip_specs: true`): this change adds test seams/proofs, one internal API for `p3a`, carried-over `p1-fixes` tests/scripts, documentation and the Checkpoint 2 sign-off.

## Why

`p2-plugin-integration` is 11/15 and its verification (`VERIFICATION.md`) found gaps that make
"Checkpoint 2 passed" untrue and leave `p3a` unable to start:

| Verification finding | Resolution in this change |
| :--- | :--- |
| Task `2.3`/`4.2`/`4.3`/`5.1` open; `checkpoint-2` does not exist | Close the real-time proof, execute the runbook, write the final report and tag |
| The real-time test calls `process_block` outside nih-plug's `process_wrapper`; `assert_process_allocs` never runs | Wrap the 10 s block loop (and the closed-editor path) in `assert_no_alloc`; prove a write/alloc fails the test |
| `p3a` assumes `UiPipeline::config` and a parameter-driven `window_sec`, but both are private and `pipeline.rs` is outside p3a's ownership | Add `config()/set_config()` + `window_sec()/set_window_sec()`, test them, freeze them in `CONTRACTS.md` |
| `p1-fixes` merged as planning/docs only (0/14): no `process_buffer` seam, no passthrough/mono/empty tests, no double-click test, no `scripts/check-isolation.ps1` | Carry those tasks here and supersede `p1-fixes` explicitly |
| p2 lowered `SHORT_ACCEPT_MIN_HZ` 110 → 75 Hz without documenting it | Keep the shipped value (p2 spec tolerances assume it); update `p1a/design.md`, `CONTRACTS.md §7` and the final report |
| `3.2` was signed off against a pre-p2 bundle; no p2 final report / `4.1` evidence | Rebuild and record; write the report |

## What Changes

- **Process seam + passthrough tests** (carried from `p1-fixes`): `process()` delegates to `process_buffer(&mut Buffer) -> ProcessStatus`; `process_buffer` reads `editor_state.is_open()` and calls the existing `process_channels`. Tests cover stereo/mono bit-exactness, empty and 4096-sample blocks, and that writing to the buffer fails.
- **Real-time allocation proof:** `notefy-plugin` gains a dev-dependency on the same `assert_no_alloc` git source `nih_plug` uses (its allocator is already active in debug); a test wraps the 10 s processing helper and the editor-closed `process_buffer` path in `assert_no_alloc`.
- **p3a seam (contract bump):** `UiPipeline` exposes `config()`, `set_config(TrackerConfig)`, `window_sec()`, `set_window_sec(f32)` (clamped 2…30). `set_config` forwards to `NoteTracker::set_config`; both values feed `VisualizerSnapshot`. Frozen in `CONTRACTS.md §5.6`.
- **Lifecycle coverage:** plugin-level test for `NotefyPlugin::reset()` (detector reset + epoch bump) and for re-`prepare()` at a new sample rate.
- **Carried `p1-fixes` work:** `scripts/check-isolation.ps1` (locates Git Bash, forwards exit code), `double_click_restores_auto_framing` UI test, and the two pre-archive delta wording fixes (`p1b` `avg_cents`, `p1c` active-block colour).
- **Docs:** runbook gains M5 (plugin end-to-end + `--notes` evidence) and a working M0; `p2` artifacts gain the final report; `PLAN.md`, `CONTRACTS.md`, `p1a/design.md` and `p1-fixes` are reconciled.
- **Checkpoint:** tag `checkpoint-2` after automated + `[USER]` FL Studio sign-off; p3a/p3b branch from it.

**Out of Scope:**

- DSP algorithm changes (the 75 Hz cutoff is kept as shipped, not re-tuned).
- Host parameters / Settings panel (`p3a`), README/CI (`p3b`), guitar tabs (Iteration 2).
- Archiving `p1-fixes` (it stays a planning record; this change owns its remaining tasks).

## Capabilities

### New Capabilities

None. This change adds tests, internal API, tooling and documentation; no observable behaviour
changes, so `skip_specs: true` records that decision.

### Modified Capabilities

None at the system-spec level. `p1b`/`p1c` wording corrections are made inside their in-flight
deltas before sync, exactly as `p1-fixes` planned.

## Impact

- `crates/notefy-plugin`: one private seam, one test dependency, four pipeline accessors and tests.
- `crates/notefy-ui`: test module only.
- Tooling/docs: `scripts/check-isolation.ps1`, `docs/manual-testing.md`, OpenSpec docs.
- Unblocks `p3a`/`p3b` by producing the `checkpoint-2` tag.
