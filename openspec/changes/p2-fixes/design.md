# Design: P2-FIXES — Checkpoint 2 Hardening

## Context

`p2-plugin-integration` is merged (`main @ ac539a1`) and the automated gate is green, but
`p2-plugin-integration/VERIFICATION.md` found that the checkpoint claim is not yet earned and that
`p3a` cannot start. This change closes those gaps without changing detection or UI behaviour.

## Goals / Non-Goals

**Goals:**

- Make the real-time no-allocation guarantee an executed assertion, not an assumption.
- Give `p3a` the `UiPipeline` accessors its design already assumes.
- Finish the tests/tooling that `p1-fixes` planned but merged without implementing.
- Make the manual runbook cover p2 and carry the reproduced evidence.
- Produce `checkpoint-2` for p3a/p3b.

**Non-Goals:**

- Re-tuning the detector (the shipped 75 Hz cutoff stays).
- Host parameters, Settings panel, README/CI (p3a/p3b).
- New user-visible behaviour or spec deltas.

## Decisions

### 1. One production seam, two test helpers

`process()` becomes a one-line delegate; the seam keeps the `p1-fixes` name:

```rust
impl NotefyPlugin {
    /// Production seam. Reads the editor state and performs analysis without writing samples.
    fn process_buffer(&mut self, buffer: &mut Buffer) -> ProcessStatus {
        let is_open = self.params.editor_state.is_open();
        self.process_channels(buffer.as_slice_immutable(), is_open);
        ProcessStatus::Normal
    }

    /// Test-only detection path (the editor cannot be marked open from a unit test).
    #[cfg(test)]
    fn process_block(&mut self, l: &mut [f32], r: &mut [f32]) {
        self.process_channels(&[l, r], true);
    }
}
```

`Plugin::process` is exactly `self.process_buffer(buffer)`.

Buffer tests use `Buffer::default()` + `unsafe set_slices` (same construction nih-plug uses in its
own unit tests). With the default `EguiState` the editor is closed, so `process_buffer` exercises
the skip path — which is also the path the passthrough tests need (`4.1`):

| Test | Assertion |
| :--- | :--- |
| `stereo_passthrough_is_bit_exact` | 2 ch × 128 non-zero samples: every `f32::to_bits` unchanged, returns `Normal` |
| `mono_passthrough_is_bit_exact` | 1 ch × 128 samples (covers the 1→1 layout) |
| `empty_block_is_noop` | `set_slices(0, …)`: `Normal`, `buffer.is_empty()`, no panic |
| `large_block_is_noop` | 2 ch × 4096: `Normal`, unchanged, no panic |
| `write_into_output_fails_passthrough` | temporary `output[0][0] = 1.0` makes `stereo_passthrough_is_bit_exact` fail; revert and record the failure |

The write test is a manual mutation check (like `p1-fixes` 1.3), not a committed test.

### 2. Allocation proof uses `assert_no_alloc`, not `assert_process_allocs`

`nih_plug`'s `assert_process_allocs` only wraps the host-facing entry points
(`nih-plug/src/wrapper/util.rs:189-200`); a unit test calling `process_buffer` never enters it.
It does, however, already install the global allocator in debug builds
(`nih-plug/src/wrapper/util.rs:35-37`), so the test must use **the same crate instance**:

- Add to `notefy-plugin`:
  ```toml
  [dev-dependencies]
  assert_no_alloc = { git = "https://github.com/robbert-vdh/rust-assert-no-alloc.git", branch = "feature/nested-permit-forbid", features = ["backtrace", "log"] }
  ```
  This is the exact source spec `nih_plug` uses (`Cargo.lock` resolves it to
  `a6fb4f62b9624715291e320ea5f0f70e73b035cf`). The workspace's crates.io `assert_no_alloc = "1.1"`
  (used by `notefy-dsp`) is a **different package instance**: its thread-local flag is not read by
  nih_plug's allocator, so it would silently prove nothing here.
- Do **not** add a second `#[global_allocator]` in `lib.rs`; nih_plug already defines one under
  `debug_assertions + assert_process_allocs`, and a second would fail to compile.
- `process_block_10s_passthrough_and_rt_safe` preallocates all buffers, then wraps the whole block
  loop in `assert_no_alloc(|| { … })`; assertions stay outside the closure.
- Add `editor_closed_process_allocates_nothing`: call `process_buffer` on a default plugin inside
  `assert_no_alloc` and assert `detector.samples_processed() == 0`.
- Prove the guard: put `let _ = vec![0u8; 1];` in the seam temporarily and observe the abort, then
  revert. Record the output in the final report.
- This only proves anything in debug builds (`disable_release` is on by default): the gate is
  `cargo test -p notefy-plugin` (debug), never `--release`.

### 3. `p3a` seam (contract bump)

Add to `UiPipeline`:

```rust
pub fn config(&self) -> TrackerConfig;
pub fn set_config(&mut self, config: TrackerConfig); // self.config = config; tracker.set_config(config)
pub fn window_sec(&self) -> f32;
pub fn set_window_sec(&mut self, sec: f32);          // clamp to 2.0..=30.0
```

`window_sec` becomes a field (default `10.0`); `snapshot()` reads it instead of
`DEFAULT_WINDOW_SEC`. `set_config` never splits the active note (it forwards to the tracker, whose
contract says so). These four accessors are frozen for `p3a` in `CONTRACTS.md §5.6`.

Tests: `set_config_updates_snapshot_and_style`, `window_sec_is_clamped`.

### 4. Keep the 75 Hz short-window cutoff

The p2 e2e tolerances (`±60 ms` for notes ≥ 75 Hz) and the shipped tests depend on
`SHORT_ACCEPT_MIN_HZ = 75.0`. Reverting to 110 Hz would fail the gate or force a worse tolerance,
so keep the code and fix the documentation:

- `openspec/changes/p1a-pitch-detection-dsp/design.md`: 110 → 75 Hz, with the reason (E2 82.4 Hz
  has ~3.5 short-window cycles; the 0.5 short-mode clarity threshold still rejects unreliable
  frames; A0–D2 stay on the long window).
- `CONTRACTS.md §7`: add a “Short-window accept cutoff | 75 Hz” row.
- List it as the only DSP cross-crate change in the final report.

### 5. Carry over `p1-fixes`

`p1-fixes` was merged as planning/docs only. Its remaining tasks move here verbatim (no new
design): `process_buffer` + passthrough tests (1.1–1.3 → this change 1.x), `assert_no_alloc`
overlap, `scripts/check-isolation.ps1` (2.2), `double_click_restores_auto_framing` (2.1), and the
`p1b`/`p1c` wording corrections (3.2/3.3). `p1-fixes` gets a banner pointing here; its boxes are
not ticked and the change is not archived.

`scripts/check-isolation.ps1` follows the `p1-fixes/design.md §2` search order (Program Files →
Program Files (x86) → LocalAppData → `git`'s `..\bin` → `where.exe`, skipping System32/WindowsApps),
prints the documented error and exits 1 when Git Bash is missing, otherwise forwards the exit code
of `scripts/check-isolation.sh`.

### 6. Runbook and checkpoint

`docs/manual-testing.md`:

- M0 uses the command that actually works today (Git Bash direct); a note says the PowerShell
  wrapper lands in this change (5.1), after which M0 switches to it.
- New **M5 — Plugin pipeline (p2)**: `[AGENT]` `gen_test_wav` melody + `analyze_wav --notes` (exact
  command and expected six rows below), optional standalone launch, and the `[USER]` FL Studio
  checklist (live HUD/cents, timeline, Freeze/Clear/`#`/`b`, 64/1024-sample buffers, close/reopen,
  transport stop/start, 44.1/48 kHz).
- Results rows for the reproduced `--notes` run and the rebuilt bundle.

Verified command:

```powershell
cargo run -p notefy-dsp --example gen_test_wav -- --kind melody --freq 440 --dur 2 --rate 48000 `
  --melody "E2:0.5,G2:0.5,A2:0.5,R:0.3,A0:0.8,A4:0.5,C6:0.4" --out "$env:TEMP\notefy-melody.wav"
cargo run -p notefy-dsp --example analyze_wav -- --notes "$env:TEMP\notefy-melody.wav"
```

Expected: `E2, G2, A2, A0, A4, C6`, each within ±0.1 s of the script, `count=6` (reference output is
in `p2-plugin-integration/VERIFICATION.md`).

**Tag policy:** `checkpoint-2` is tagged only after 7.1–7.3 pass, including the `[USER]` FL Studio
sign-off, matching `PLAN.md` protocol item 6. `p3a`/`p3b` branch from the tag. If the user cannot
run FL Studio yet, 7.3 stays blocked and no tag is created — do not tag on automated evidence alone.

## Risks / Trade-offs

- **Two `assert_no_alloc` instances** exist in the graph (crates.io for dsp, nih_plug's git fork for the plugin). The plugin dev-dependency must match nih_plug's git source spec exactly or the test silently proves nothing; `cargo tree -d` is the check.
- **`process_buffer` reads `is_open()`** so the detection path still needs the `cfg(test)` helper;
  that is deliberate, not duplicated production logic.
- **Tagging after manual sign-off** keeps p3 blocked until the user acts; that is the checkpoint’s
  purpose. The user may tag manually to unblock p3 early and accept the risk.
- **`p1-fixes` stays open forever** (0/14) as a planning record; its remaining scope is explicitly
  owned here.
