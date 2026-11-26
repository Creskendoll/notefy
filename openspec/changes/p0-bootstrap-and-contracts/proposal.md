# Proposal: P0 — Bootstrap and Shared Contracts

- **Read first:** `openspec/PLAN.md`, `openspec/CONTRACTS.md`
- **Depends on:** None (Sequential Root)
- **Blocks:** `p1a-pitch-detection-dsp`, `p1b-note-tracker-dsp`, `p1c-visualizer-ui`
- **Owned Crates / Files:** root `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `bundler.toml`, `.cargo/config.toml`, `LICENSE`, `.gitignore`, `scripts/check-isolation.sh`, `xtask/`, `crates/notefy-dsp/{Cargo.toml, src/lib.rs, src/types.rs}` + stub files `pitch.rs note.rs tracker.rs history.rs` + `examples/{analyze_wav,gen_test_wav}.rs` stubs, `crates/notefy-ui/{Cargo.toml, src/lib.rs, src/{theme,hud,timeline}.rs stubs, examples/preview.rs stub}`, `crates/notefy-plugin/` (everything)

## Why
Before three agents can build pitch detection, note tracking and the visualizer in parallel, Notefy needs: a Cargo workspace that builds on this machine (the installed Rust 1.74 is too old), **every dependency pre-declared and locked** (so Phase 1 never touches `Cargo.toml`/`Cargo.lock`), a working `nih-plug` VST3/CLAP/standalone passthrough, a git repository with worktree-friendly structure, and the **frozen contracts** of `CONTRACTS.md` implemented as compiling code with stubs.

## What Changes
- Toolchain: `rust-toolchain.toml` (stable ≥ 1.85), documented system packages (Windows primary; Linux for CI).
- `.gitignore`, `LICENSE` (GPL-3.0-or-later), commit, and tag `checkpoint-0` at the end.
- Workspace with 3 crates + `xtask`, exactly as laid out in `CONTRACTS.md §2`:
  - `notefy-dsp`: `types.rs` (types **and** the pure helpers `midi_octave/midi_to_name/midi_to_label/midi_to_hz`, fully unit-tested), compiling no-op stubs for `PitchDetector`, `note::freq_to_note`, `NoteTracker`, `TrackerConfig`, `NoteHistory` with the **exact signatures** of `CONTRACTS.md §5`, and stub examples (`fn main() {}`).
  - `notefy-ui`: `VisualizerSnapshot`, `UiActions`, `NotefyUi` (placeholder `show()` that draws "Notefy v0.1 — Ready"), `apply_theme`, stub `examples/preview.rs` (a minimal `eframe` app).
  - `notefy-plugin`: `nih-plug` VST3 + CLAP + standalone wrapper, transparent passthrough, minimal `NotefyParams` with the persisted `editor_state`, `create_egui_editor` rendering `NotefyUi`.
  - `xtask` + `.cargo/config.toml` alias + `bundler.toml` (`Notefy` display name) producing `target/bundled/Notefy.vst3` and `Notefy.clap`.
- `scripts/check-isolation.sh` asserting the dependency-isolation rules of `CONTRACTS.md §1`.

**Out of Scope:**
- Pitch detection math (`p1a`), tracking state machine (`p1b`), real HUD/timeline (`p1c`), real params (`p3a`).
- Guitar tab / fretboard mapping (Iteration 2).
- Code signing / installers.

## Capabilities

### New Capabilities
- `workspace-and-contracts`: Buildable, pinned, license-compliant 3-crate workspace with frozen shared types/signatures and enforced dependency isolation.
- `audio-passthrough`: Real-time-safe VST3/CLAP/standalone passthrough plugin with a placeholder `egui` window and correct bundle naming.

## Impact
- Creates the initial repository; unlocks 3 parallel agents.
- The spec of every later change relies on names and signatures defined here — mistakes are expensive, so p0 must be reviewed against `CONTRACTS.md` line by line before tagging `checkpoint-0`.
