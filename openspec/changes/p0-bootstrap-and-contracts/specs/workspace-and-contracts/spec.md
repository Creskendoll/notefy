# Spec Delta

## Purpose
Defines the Cargo workspace layout, DAW-agnostic crate boundaries, pinned dependencies, and shared data contracts that enable parallel development across DSP and UI branches.

## ADDED Requirements

### Requirement: Separated 3-Crate Workspace Architecture
The workspace SHALL separate `notefy-dsp` (no `nih_plug`, no `egui`, no `baseview` in its dependency tree), `notefy-ui` (depends on `notefy-dsp` and `egui` 0.31 only; no `nih_plug`), and `notefy-plugin` (depends on `notefy-dsp`, `notefy-ui`, `nih_plug`, `nih_plug_egui`). The whole workspace SHALL use exactly one `egui` version, SHALL pin all `nih_plug*` git dependencies to the same `rev`, and SHALL be licensed GPL-3.0-or-later.

#### Scenario: Independent compilation of DSP and UI crates
- **WHEN** running `cargo check -p notefy-dsp` or `cargo check -p notefy-ui`, and then `scripts/check-isolation.sh`
- **THEN** each crate compiles without pulling in `nih_plug` or VST3/CLAP host bindings, and the script exits 0

#### Scenario: Duplicate egui versions are rejected
- **WHEN** `cargo tree -d` lists two different `egui` versions
- **THEN** `scripts/check-isolation.sh` exits non-zero

### Requirement: Shared Data Contracts and Signatures for Parallel Branches
`crates/notefy-dsp/src/types.rs` SHALL define `PitchEstimate`, `NoteInfo`, `NoteEvent`, `AccidentalStyle` and the pure helpers `midi_octave`, `midi_to_name`, `midi_to_label`, `midi_to_hz`; `crates/notefy-ui/src/lib.rs` SHALL define `VisualizerSnapshot`, `UiActions`, `NotefyUi`, `apply_theme`; stubs for `PitchDetector`, `freq_to_note`, `NoteTracker`, `TrackerConfig`, `NoteHistory` SHALL exist with exactly the signatures in `openspec/CONTRACTS.md`, so `p1a`, `p1b`, and `p1c` compile independently without editing any shared file.

#### Scenario: Mock snapshot construction in UI tests
- **WHEN** `p1c-visualizer-ui` constructs synthetic `PitchEstimate` and `NoteEvent` values and a `VisualizerSnapshot`
- **THEN** they match the exact field names and types of `CONTRACTS.md` and compile with no change to any `types.rs`/`Cargo.toml`

#### Scenario: Music helper correctness
- **WHEN** `midi_to_label(61, Sharps)`, `midi_to_label(61, Flats)`, `midi_to_label(21, Sharps)`, `midi_to_label(60, Sharps)` are called
- **THEN** they return `"C#4"`, `"Db4"`, `"A0"`, `"C4"` and `midi_to_hz(69.0, 432.0)` returns `432.0`

#### Scenario: Stubs are inert, not panicking
- **WHEN** a stub `PitchDetector::push_samples`, `NoteTracker::process` or `NoteHistory::events` is called before its owning change lands
- **THEN** it returns without panicking and without emitting data
