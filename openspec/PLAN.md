# Notefy — Parallel OpenSpec Execution Plan

This document maps the dependency tree for **Iteration 1** (real-time note detection & visualization of monophonic material — piano, guitar, voice, bass; range A0–C7; guitar tabs are out of scope until Iteration 2).

> **Every agent reads, in this order:** this file → [`CONTRACTS.md`](CONTRACTS.md) (types, signatures, conventions, pins) → its own change (`proposal.md`, `design.md`, `specs/*/spec.md`, `tasks.md`).
> `CONTRACTS.md` wins over any change document if they disagree.

## Dependency Tree

```mermaid
flowchart TD
    P0["p0-bootstrap-and-contracts<br/>(Sequential Root — Checkpoint 0)"]
    P1A["p1a-pitch-detection-dsp<br/>(Agent 1: pitch.rs + WAV CLI)"]
    P1B["p1b-note-tracker-dsp<br/>(Agent 2: note.rs + tracker.rs + history.rs)"]
    P1C["p1c-visualizer-ui<br/>(Agent 3: notefy-ui + preview)"]
    P2["p2-plugin-integration<br/>(Sync Checkpoint 2: Wire DSP + UI)"]
    P2F["p2-fixes<br/>(Checkpoint 2 hardening + tag)"]
    P3A["p3a-host-parameters<br/>(Agent 1: NotefyParams + settings panel)"]
    P3B["p3b-docs-and-packaging<br/>(Agent 2: README + CI)"]
    P4A["p4a-permanent-history<br/>(Agent 1: notefy-dsp/history.rs)"]
    P4B["p4b-timeline-navigation<br/>(Agent 2: notefy-ui FL navigation)"]
    P4C["p4c-transport-sync<br/>(Sync Checkpoint 4: Host transport sync)"]
    P5A["p5a-midi-export<br/>(Agent 1: notefy-dsp/midi.rs)"]
    P5B["p5b-drag-drop-export-ui<br/>(Agent 2: notefy-ui drop + HUD)"]
    P5C["p5c-clip-import-and-midi-io<br/>(Sync Checkpoint 5: symphonia + rfd)"]
    P6A["p6a-note-click-ui<br/>(Agent 1: notefy-ui click hit-test)"]
    P6B["p6b-audition-ring-and-mixer<br/>(Agent 2: audition.rs + lib.rs)"]
    P6C["p6c-audition-wiring<br/>(Sync Checkpoint 6: End-to-end playback)"]
    P7A["p7a-hud-menus-and-seekbar-ui<br/>(Agent 1: notefy-ui menus, meter, seek bar)"]
    P7B["p7b-params-and-history-punchin<br/>(Agent 2: history.rs + params/settings)"]
    P7C["p7c-seek-recording-and-mute-wiring<br/>(Sync Checkpoint 7: Seek record + mute persistence)"]

    P0 --> P1A
    P0 --> P1B
    P0 --> P1C
    P1A --> P2
    P1B --> P2
    P1C --> P2
    P2 --> P2F
    P2F --> P3A
    P2F --> P3B
    P3A --> P4A
    P3A --> P4B
    P3B --> P4A
    P3B --> P4B
    P4A --> P4C
    P4B --> P4C
    P4C --> P5A
    P4C --> P5B
    P5A --> P5C
    P5B --> P5C
    P5C --> P6A
    P5C --> P6B
    P6A --> P6C
    P6B --> P6C
    P6C --> P7A
    P6C --> P7B
    P7A --> P7C
    P7B --> P7C
```

## Phase & File Ownership Matrix

All paths are relative to the repo root (crates live under `crates/`).

| Phase | Change | Depends On | Owned Files | Validation Checkpoint |
| :--- | :--- | :--- | :--- | :--- |
| **0 (Root)** | `p0-bootstrap-and-contracts` | — | Root `Cargo.toml`/`Cargo.lock`/`rust-toolchain.toml`/`bundler.toml`/`.cargo/`/`LICENSE`/`.gitignore`, `scripts/`, `xtask/`, `crates/notefy-dsp/{Cargo.toml,src/{lib,types}.rs}` + stub files, `crates/notefy-ui/{Cargo.toml,src/lib.rs,examples/preview.rs}` stubs, `crates/notefy-plugin/` (all) | Automated + standalone window; FL Studio passthrough on the **user's Windows/macOS machine** |
| **1 (Parallel x3)** | `p1a-pitch-detection-dsp` | `p0` | `crates/notefy-dsp/src/pitch.rs`, `crates/notefy-dsp/examples/{analyze_wav,gen_test_wav}.rs`, `crates/notefy-dsp/tests/no_alloc.rs` | `cargo test -p notefy-dsp` + WAV CLI Hz readout |
| **1 (Parallel x3)** | `p1b-note-tracker-dsp` | `p0` | `crates/notefy-dsp/src/{note,tracker,history}.rs` | `cargo test -p notefy-dsp` on synthetic note sequences |
| **1 (Parallel x3)** | `p1c-visualizer-ui` | `p0` | `crates/notefy-ui/src/*` (bodies only; keep `lib.rs` public signatures), `crates/notefy-ui/examples/preview.rs` | `cargo test -p notefy-ui` + interactive `eframe` preview |
| **2 (Sync)** | `p2-plugin-integration` | `p1a`, `p1b`, `p1c` | `crates/notefy-plugin/src/{lib,editor,pipeline}.rs`, `crates/notefy-dsp/examples/analyze_wav.rs` (extend), `crates/notefy-dsp/tests/pipeline.rs`; may touch any file to fix interface mismatches (and must list each such fix) | Automated e2e test + end-to-end in FL Studio (user machine) |
| **2 (Sync fixes)** | `p2-fixes` | `p2` | `crates/notefy-plugin/src/{lib,pipeline}.rs`, `crates/notefy-plugin/Cargo.toml` (dev-dep only), `crates/notefy-ui/src/lib.rs` (tests only), `scripts/check-isolation.ps1` (new), `docs/manual-testing.md`, OpenSpec docs; no DSP/UI behaviour change | All gates + `assert_no_alloc` proof + FL Studio sign-off; tags `checkpoint-2` |
| **3 (Parallel x2)** | `p3a-host-parameters` | `p2-fixes` (tag `checkpoint-2`) | `crates/notefy-plugin/src/{params,settings,lib,editor}.rs` | `.flp` save/reload + resize persistence (user machine) |
| **3 (Parallel x2)** | `p3b-docs-and-packaging` | `p2-fixes` (tag `checkpoint-2`) | `README.md`, `.github/workflows/ci.yml` (**no Rust source changes**) | CI green on Windows (primary) + Linux/macOS; every README command verified |
| **4 (Parallel x2)** | `p4a-permanent-history` | `p3a`, `p3b` | `crates/notefy-dsp/src/history.rs` | `cargo test -p notefy-dsp` (no time pruning, >512 events retained) |
| **4 (Parallel x2)** | `p4b-timeline-navigation` | `p3a`, `p3b` | `crates/notefy-ui/src/{lib,timeline,hud,theme}.rs`, `crates/notefy-ui/examples/preview.rs` | `cargo test -p notefy-ui` + FL Studio navigation shortcuts in preview |
| **4 (Sync)** | `p4c-transport-sync` | `p4a`, `p4b` | `crates/notefy-plugin/src/{lib,pipeline,params,settings,editor}.rs` | Workspace checks + FL Studio Play/Pause sync & permanent board (`[USER]`) |
| **5 (Parallel x2)** | `p5a-midi-export` | `p4c` | `crates/notefy-dsp/src/{midi,lib}.rs`, `crates/notefy-dsp/tests/midi.rs` | `cargo test -p notefy-dsp` (valid SMF Format 0 bytes) |
| **5 (Parallel x2)** | `p5b-drag-drop-export-ui` | `p4c` | `crates/notefy-ui/src/{lib,hud,timeline,theme}.rs` | `cargo test -p notefy-ui` (drop overlay + Open/MIDI buttons) |
| **5 (Sync)** | `p5c-clip-import-and-midi-io` | `p5a`, `p5b` | `Cargo.{toml,lock}`, `crates/notefy-plugin/{Cargo.toml,src/{clip,pipeline,editor}.rs}` | Workspace checks + isolation + drop audio & export `.mid` (`[USER]`) |
| **6 (Parallel x2)** | `p6a-note-click-ui` | `p5c` | `crates/notefy-ui/src/{lib,timeline}.rs` | `cargo test -p notefy-ui` (note hit-testing & `audition_note`) |
| **6 (Parallel x2)** | `p6b-audition-ring-and-mixer` | `p5c` | `crates/notefy-plugin/src/{audition,lib}.rs` | `cargo test -p notefy-plugin` + `assert_no_alloc` |
| **6 (Sync)** | `p6c-audition-wiring` | `p6a`, `p6b` | `crates/notefy-plugin/src/{pipeline,editor}.rs` | Workspace checks + audible note click playback in standalone/FL Studio (`[USER]`) |
| **7 (Parallel x2)** | `p7a-hud-menus-and-seekbar-ui` | `p6c` | `crates/notefy-ui/src/{lib,hud,timeline,theme}.rs`, `crates/notefy-ui/examples/preview.rs` | `cargo test -p notefy-ui` (File menu, opt-in conf meter, seek bar, no Freeze/Live, tooltip cleanup) |
| **7 (Parallel x2)** | `p7b-params-and-history-punchin` | `p6c` | `crates/notefy-dsp/src/history.rs`, `crates/notefy-plugin/src/{params,settings}.rs` (+ test call sites in `lib.rs`) | `cargo test -p notefy-dsp -p notefy-plugin` (`truncate_from`, `show_confidence`, `sync_transport` default true, no `window_sec`) |
| **7 (Sync)** | `p7c-seek-recording-and-mute-wiring` | `p7a`, `p7b` | `crates/notefy-plugin/src/{lib,pipeline,editor}.rs`, `crates/notefy-ui/src/lib.rs` (shim cleanup) | Workspace checks + FL Studio seek-bar punch-in, left-anchored record & mute persistence (`[USER]`) |

## Parallel Execution Protocol (how agents avoid colliding)

The repo is initialized on `main` (remote `origin` = `Creskendoll/notefy`).

1. **Branches / worktrees:** each parallel agent works in its own `git worktree` on a branch named after the change (`p1a-pitch-detection-dsp`, …) created from tag `checkpoint-0`. Phase 3 branches are created from tag `checkpoint-2`.
2. **Tags:** p0 ends by tagging `checkpoint-0`; **`p2-fixes` (not p2) ends by tagging `checkpoint-2`** after the verification gaps in `p2-plugin-integration/VERIFICATION.md` are closed and the `[USER]` FL Studio sign-off is recorded; p3 merges to `checkpoint-final`.
3. **No shared-file edits in Phase 1:** `Cargo.toml`, `Cargo.lock`, `lib.rs` files and `types.rs` are frozen by p0 (all dependencies pre-declared, all `pub mod` pre-declared, all stubs pre-created). If a Phase 1 agent edits any file outside its ownership row, that is a bug in the plan — stop and use the Contract Bump Protocol in `CONTRACTS.md`.
4. **Merge order into main:** `p1a` → `p1b` → `p1c` (any order works because files are disjoint), then `p2`, then `p2-fixes`, then `p3a` and `p3b` (any order).
5. **Each change is "done" only when** (a) every task checkbox is ticked, (b) `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass **on the branch**, (c) the agent's final report lists: files changed, deviations from `CONTRACTS.md` (should be none), workarounds that the next sync step (`p2`/`p2-fixes`) must clean up, and which manual tests remain for the user.
6. **Manual tests are labelled `[USER]` or `[AGENT]`.** Agents on this Windows box can run `[AGENT]` tests (CLI, headless, standalone if a display exists). `[USER]` tests need FL Studio or ears and are handed back to the user with exact steps. Every `[USER]` test has an automated stand-in so the agent can still gate on something.

## Test Environment (decided)

- **Development machine:** Windows (this machine). Build/test/clippy/standalone/preview/WAV CLI all run here.
- **FL Studio acceptance:** FL Studio runs on Windows (this machine) and macOS. On Windows the user builds and tests natively here; macOS requires a separate machine/VM or the CI artifacts produced by `p3b`'s workflow. Checkpoints 0, 2 and final contain `[USER]` FL Studio steps. Linux has no FL Studio build and is kept only for CI/other hosts.
- **Cross-compiling bundles for a different OS is not a supported workflow** (OpenGL/baseview + system libs). Use CI or native builds; do not promise cross-compilation in docs.
- **Test audio:** no recordings are in the repo. `p1a` adds `gen_test_wav` (deterministic synthetic melodies: sine, sawtooth, Karplus-Strong pluck, piano-like decaying partials) so every test and manual check is reproducible. The user may additionally supply real recordings.

## Decision Log

| # | Decision | Source |
| :--- | :--- | :--- |
| D1 | FL Studio is tested on this Windows machine (and macOS via CI/separate machine); Windows is the dev box | user |
| D2 | Lowest required note **A0 (27.5 Hz)** → dual-window pitch detector (short 2048 + long 8192 @ 48 kHz) | user |
| D3 | License **GPL-3.0-or-later** (VST3 bindings are GPLv3) | user |
| D4 | CI workflow (Linux/Windows/macOS build+test+bundle+artifacts) is **required** in p3b | user |
| D5 | `nih_plug*` as git deps at one pinned rev; egui fixed at 0.31 by `nih_plug_egui` | research (not on crates.io) |
| D6 | All dependencies declared in p0; Phase 1 never edits `Cargo.toml`/`Cargo.lock` | merge-conflict avoidance |
| D7 | Pure music helpers (`midi_to_label`, …) live in `types.rs` (p0) so p1c does not depend on p1b | parallelism |
| D8 | Freeze is UI-local; `UiActions` = `clear_history`, `toggle_accidental_style` | consistency |
| D9 | Settings panel lives in `notefy-plugin` (needs `ParamSetter`); `notefy-ui` stays `nih_plug`-free | architecture |
| D10 | Audio thread skips detection while the editor is closed | CPU |
| D11 | `checkpoint-2` is tagged by `p2-fixes`, after the p2 verification gaps are closed and FL Studio signs off | p2 verification |
| D12 | Keep the shipped 75 Hz short-window cutoff (p2 lowered it from p1a's 110 Hz to meet the ±60 ms E2–A2 tolerance); docs follow the code | p2 verification |

## Known Limitations / Risks (accepted for Iteration 1)

- Polyphonic input (chords) is not supported; results are best-effort low-confidence/unvoiced.
- Fast repeated notes of the **same pitch without a silent gap** (re-plucks, trills on a sustaining piano) merge into one `NoteEvent`; re-attack detection from RMS rise is a stretch goal, not a requirement.
- Detection latency: up to ~85 ms visual lag for A0–C2 notes (long window), ~25 ms above ~110 Hz. Audio passthrough latency is 0.
- Timeline time is **audio time**: it pauses when the host stops calling `process()`.
- FL Studio behaviours (smart-disable, scale factor, resize) can only be verified by the user on their Windows/macOS machine.
