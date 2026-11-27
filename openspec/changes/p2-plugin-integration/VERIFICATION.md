# Verification Report: p2-plugin-integration

Verified on 2026-11-27 against `main @ ac539a1` (merge of PR #8) with the working tree clean.
Evidence commands were run on the Windows development machine: `cargo fmt --check`,
`cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`,
`scripts/check-isolation.sh` (Git Bash), `cargo xtask bundle notefy-plugin --release`,
`gen_test_wav --kind melody …` + `analyze_wav -- --notes …`.

## Summary

| Dimension    | Status |
|--------------|--------|
| Completeness | 11/15 tasks; 3/3 ADDED requirements present |
| Correctness  | 3/3 requirements implemented; 3/7 scenarios fully automated, 3/7 partial, 1 manual-only |
| Coherence    | Design followed overall; 4 recorded deviations and 1 missing p3a seam |

All workspace checks ran clean:

- `cargo fmt --check` — passed (no output).
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `cargo test --workspace` — dsp unit tests 44 passed / 1 ignored (`perf_budget`), `no_alloc` 1 passed, `pipeline` e2e 1 passed, plugin 12 passed, ui 13 passed; 0 failed.
- `scripts/check-isolation.sh` — `crate isolation OK (egui 0.31.1 only)`.
- `cargo xtask bundle notefy-plugin --release` — rebuilt from p2 sources; `Notefy.vst3` and `Notefy.clap` written at 2026-11-27 10:00.
- `analyze_wav -- --notes` on the scripted melody — exactly 6 events, correct labels/cents:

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

## Completeness

- Tasks complete: **11/15**. Incomplete: `2.3` (the existing test does not actually run under `assert_process_allocs`; see C3), `4.2` (standalone, optional), `4.3` (`[USER]` FL Studio), `5.1` (tag `checkpoint-2` + final report).
- The spec delta contains 3 ADDED requirements and 7 scenarios; there are no REMOVED or RENAMED requirements.
- Task `4.1` is ticked and its output was reproduced above. Task `3.2` was originally signed off against a **stale** bundle (built 2026-11-26 22:31, before the p2 commit at 2026-11-27 09:43); it has now been re-run successfully, but the merge record does not say so.
- The Phase-1 final reports referenced by task `0.2` are not stored in the repository (only the PRs), so “resolve every workaround” cannot be audited from artifacts. The only visible cross-crate change is the `pitch.rs` cutoff below.

## Correctness

| Requirement | Implementation | Evidence |
| :--- | :--- | :--- |
| Lock-Free Audio-to-UI Streaming | `crates/notefy-plugin/src/lib.rs:46-71,136-145`, `pipeline.rs:12-16` | `editor_closed_skips_detection_and_reopen_bumps_epoch`, `process_block_10s_passthrough_and_rt_safe`, `full_ring_drops_and_counts` |
| End-to-End Real-Time Note Visualization | `editor.rs:36-61`, `pipeline.rs:99-153` | `crates/notefy-dsp/tests/pipeline.rs:142`, `epoch_change_clears_state_and_updates_sample_rate`, `analyze_wav --notes` |
| Lifecycle Handling (reset, sample rate, stall) | `lib.rs:118-133`, `pipeline.rs:103-128` | `epoch_change_clears_state_and_updates_sample_rate`, `stall_closes_active_note_after_250ms`, `reopen_discards_stale_frames` |

Scenario evidence:

- *Editor closed during audio playback* — closed-editor skip is implemented and tested; the “debug `assert_process_allocs` stays silent” half is **not actually asserted** (see C3). **Partial.**
- *Ring buffer full* — covered by `full_ring_drops_and_counts`. **Covered.**
- *Live instrument track in a host* — only manual (`4.3`), still open. **Manual only.**
- *Automated end-to-end melody* — covered by `tests/pipeline.rs` (44.1/48 kHz × 64/512 blocks). **Covered.**
- *Host reset mid-note* — the epoch path is covered, but `Plugin::reset()` itself has no direct test. **Partial.**
- *Stalled processing* — covered, including preserving audio-time playhead. **Covered.**
- *Sample-rate change* — tracker/snapshot follow `sample_rate_bits`; detector re-`prepare()` is only exercised indirectly through `initialize()`. **Partial.**

## Coherence

The implementation follows `design.md` for the ring, atomics, epoch handling, `just_opened`, stall rule, snapshot and `UiActions`. Deviations found:

1. The test seam is `process_block(&mut [f32], &mut [f32])` (`lib.rs:73-77`) instead of the `process_buffer(&mut Buffer)` seam promised by `p1-fixes`. `p1-fixes` was merged without its implementation, so the promised seam never existed; the current helper cannot drive a `Buffer`/mono/empty-block test.
2. `UiPipeline` gained a `sample_rate` field and the stall rule also clears `current_pitch` when no active note exists (`pipeline.rs:69,122-127`). Behaviourally an improvement, but not written back into `design.md`.
3. p2 changed `SHORT_ACCEPT_MIN_HZ` from 110 Hz to 75 Hz (`crates/notefy-dsp/src/pitch.rs:13-16`) — a cross-crate DSP behaviour change. It is justified by the p2 spec (`±60 ms` for notes ≥ 75 Hz) and the e2e test, but it is not listed in any report and `p1a/design.md` still says 110 Hz.
4. `pipeline.rs` exposes no way for `p3a` to read/update `TrackerConfig` or `window_sec`, and `pipeline.rs` is not in p3a's ownership row. p3a's design assumes `UiPipeline::config` and a parameter-driven `VisualizerSnapshot.window_sec`.
5. No p2 final report exists in the repository, so the “list every cross-crate fix” requirement from `proposal.md`/`tasks.md 5.1` is unmet (the `pitch.rs` change is the concrete case).

## Issues

### CRITICAL

1. **Incomplete tasks block archive:** `2.3`, `4.2`, `4.3`, `5.1` are open and `checkpoint-2` does not exist (`git tag` lists only `checkpoint-0`). p3a/p3b are specified to branch from that tag. This also covers the missing final report and the pre-p2 bundle sign-off (rebuilt during this verification, see Summary) and the unrecorded `4.1` evidence.
   - Recommendation: execute `p2-fixes` tasks 2.x, 6.2 and 7.x; tag `checkpoint-2` only after the `[USER]` FL Studio sign-off.
2. **p3a cannot wire parameters through `UiPipeline`:** `config`/`window_sec` are private and `pipeline.rs` is outside p3a's ownership (`PLAN.md` row 3).
   - Recommendation: add `config()/set_config()` and `window_sec()/set_window_sec()` in `p2-fixes`, freeze them in `CONTRACTS.md §5.6`, and add a unit test.
3. **The real-time no-allocation claim is not verified:** task `2.3` says `assert_process_allocs` is active, but that feature only wraps nih-plug's host-facing `Plugin::process` (`nih-plug/src/wrapper/util.rs:189-200`, `wrapper/vst3/wrapper.rs:936`). The test calls `process_block` directly, outside that wrapper, so it proves “no panic / samples unchanged”, not “no allocation”.
   - Recommendation: add `assert_no_alloc` as a dev-dependency of `notefy-plugin` **from the same git source/spec nih_plug pins** (its `AllocDisabler` is already the active global allocator in debug; the crates.io copy used by `notefy-dsp` is a different instance) and wrap the 10 s block loop (and the closed-editor path) in `assert_no_alloc(...)`; prove it by temporarily allocating and observing the abort.
4. **`p1-fixes` is unimplemented but merged:** it is 0/14, yet PR #7 merged its planning/docs. Its `process_buffer` seam, passthrough/mono/empty/4096 tests, double-click test and `scripts/check-isolation.ps1` do not exist.
   - Recommendation: carry the tasks into `p2-fixes` (tasks 1.x/5.x) and mark `p1-fixes` superseded in its own artifacts (done in this pass).

### WARNING

1. **No allocation proof for the editor-closed path:** the “ring could hold > 1.4 s” scenario asserts neither allocation freedom nor that the closed path stays cheap (only `samples_processed() == 0`).
   - Recommendation: include the closed path in the `assert_no_alloc` test.
2. **Mono processing is untested:** `process_channels` handles `[mono]` (`lib.rs:68`) but every plugin test uses two channels (or calls `process_block` stereo).
   - Recommendation: add `mono_passthrough_is_bit_exact` and an empty-block test via the new `process_buffer` seam.
3. **Lifecycle only tested at the pipeline level:** no test calls `NotefyPlugin::reset()` and asserts the detector epoch/timestamp reset, and detector re-preparation on a sample-rate change is not asserted.
   - Recommendation: add one plugin-level lifecycle test around `reset()` and a second `PitchDetector::prepare()`.
4. **Live scenario threshold unmeasured:** the `< 200 ms` display-latency target for notes ≥ 110 Hz has no automated measurement (start-time errors in `tests/pipeline.rs` are the closest proxy).
   - Recommendation: record the measured start-error table in the runbook as the stand-in, and keep the host check manual.
5. **The 75 Hz cutoff was undocumented:** the only cross-crate DSP change had no report entry, and `p1a/design.md` still said 110 Hz.
   - Recommendation: documentation is corrected in this pass (`p1a/design.md`, `CONTRACTS.md §7`); keep it in the `p2-fixes` final report.

### SUGGESTION

1. Rename/reshape the test helper to `process_buffer` when implementing `p2-fixes` so the code, `p1-fixes` and the final report use one name.
2. Update `p2-plugin-integration/design.md` for the `sample_rate` field, the `current_pitch` stall branch and the `75 Hz` cutoff so the design matches the shipped code (done in this pass).
3. `dropped_frames` is a monotonically growing `u32` diagnostic, never reset; document that it is cumulative or reset it with the epoch (no user impact).
4. When `p3a` lands, convert `DEFAULT_WINDOW_SEC` (`pipeline.rs:13`) into the parameter-backed value rather than adding a second source of truth.
5. `README.md` still says “specification and planning stage” although p2 is merged; leave it to `p3b` (already in scope).

### Resolved during this verification pass (docs only)

- `docs/manual-testing.md` now has a runnable M0 (Git Bash direct), an M5 section with the verified `--notes` command/output, the FL Studio p2 checklist, and result rows. The PowerShell wrapper landed in `p2-fixes` 5.1.
- `p1a/design.md`, `CONTRACTS.md §7` and the p2 design record the 75 Hz cutoff.
- `p1-fixes` artifacts carry a superseded banner; `PLAN.md` routes p3 through `p2-fixes`.

## Final Assessment

**4 critical issue(s) found. Fix before archiving.** No check was skipped; the open items are missing test proof, the p3a seam and the unimplemented `p1-fixes` leftovers, not unreadable artifacts.
The follow-up plan is `openspec/changes/p2-fixes/`.
