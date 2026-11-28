# Proposal

## Why

Notefy's tablature panel is currently locked to a hardcoded 6-string standard guitar (`E2 A2 D3 G3 B3 E4`, 24 frets), even though `InstrumentProfile` and the tab solver were designed to be instrument-agnostic. Musicians working with extended-range guitars (7- and 8-string), bass guitars (4- and 5-string), ukuleles, mandolins, or alternate/custom tunings cannot select their instrument, customize string count or open-string notes, persist custom instruments, or recalculate tabs for their instrument's physical constraints.

## What Changes

- **Built-in Instrument Presets & Multi-Instrument Solver (`tab-instrument-presets`)**:
  - Add built-in `InstrumentProfile` constructors and a canonical `BUILTIN_INSTRUMENTS` registry in `notefy-dsp::tab` covering 7 built-in defaults:
    - Guitar (6-String Standard): `e B G D A E` (`[64, 59, 55, 50, 45, 40]`, 24 frets)
    - Guitar (7-String Standard): `e B G D A E B` (`[64, 59, 55, 50, 45, 40, 35]`, 24 frets)
    - Guitar (8-String Standard): `e B G D A E B F#` (`[64, 59, 55, 50, 45, 40, 35, 30]`, 24 frets)
    - Bass (4-String Standard): `G D A E` (`[43, 38, 33, 28]`, 24 frets)
    - Bass (5-String Standard): `G D A E B` (`[43, 38, 33, 28, 23]`, 24 frets)
    - Ukulele (4-String Standard): `A E C G` (`[69, 64, 60, 67]`, re-entrant G4–C4–E4–A4, 18 frets)
    - Mandolin (4-Course Standard): `E A D G` (`[76, 69, 62, 55]`, 20 frets)
  - Add a deterministic backtracking cap (`MAX_ENUMERATED_VOICINGS`) in `notefy-dsp::tab::solver` so polyphonic chords (up to 8 voices) on 7-, 8-, or up to 12-string instruments remain fast on the UI thread, and verify re-entrant tuning (Ukulele) and varying string counts/fret limits.
- **Custom Instrument Library & Persistence (`custom-instrument-library`)**:
  - Add `InstrumentEntry` (id, name, `InstrumentProfile`, `is_builtin`) and `InstrumentLibrary` in `notefy-dsp::tab::library` with pure-`std` JSON serialization/deserialization (no new crate dependencies).
  - Support saving customized tunings as a separate custom instrument in the list, editing an existing custom instrument's strings/notes, renaming a custom instrument, and deleting a custom instrument (built-in presets are immutable and cannot be overwritten or deleted).
  - Persist the user's custom instrument list and last-selected instrument ID globally to disk (`%APPDATA%\Notefy\instruments.json` on Windows, `$XDG_CONFIG_HOME/notefy/instruments.json` or `~/.config/notefy/instruments.json` on Linux) via `notefy-plugin::instruments`, and persist the active instrument in DAW project state via `#[persist = "tab-instrument"]` in `NotefyParams`.
- **Tab Instrument Selector, String Editor & Live Recalculation (`tab-instrument-controls`)**:
  - Add an instrument selector dropdown and a `Tune` (string settings) toggle/popover in the Tab panel header (`notefy-ui::tab`).
  - Selecting a built-in default sets the active strings to that instrument's standard tuning and immediately recalculates and repopulates the tablature.
  - Inside the string editor, users can add strings (up to 12), remove strings (down to 1), and change each string's open MIDI note (`A0..=C8`, MIDI `21..=108`), with live tab recalculation on every change.
  - When a built-in instrument is modified, the UI marks it as modified and offers **Save As...** (persisting as a new separate custom instrument with a user-chosen name) and **Reset** (restoring standard tuning). When a custom instrument is selected, users can **Save**, **Save As...**, **Rename**, and **Delete** it.
  - Wire `NotefyUi` actions (`UiActions`) to `notefy-plugin::editor` (disk + DAW state persistence) and `crates/notefy-ui/examples/preview.rs` (in-memory library).

## Capabilities

### New Capabilities
- `tab-instrument-presets`: Built-in fretted instrument profiles (6/7/8-string guitar, 4/5-string bass, ukulele, mandolin), open-string label formatting, and bounded multi-string / re-entrant tab solver behavior.
- `custom-instrument-library`: Pure-Rust custom instrument CRUD (save as new, edit, rename, delete, built-in immutability), zero-dependency JSON codec, user-global config file storage, and DAW project state persistence.
- `tab-instrument-controls`: Tab panel instrument selector, interactive string add/remove/tune editor, custom instrument management UI (save/save-as/rename/delete/reset), and automatic tab cache invalidation and recalculation.

### Modified Capabilities
<!-- None: openspec/specs/ currently has no existing capability specs. -->

## Impact

- **Dependencies**: Zero new external crates. `notefy-dsp` remains strictly `std` + `realfft`; `notefy-ui` remains `egui 0.31` + `notefy-dsp`; `notefy-plugin` uses existing `nih_plug`, `parking_lot`, and `std::fs`.
- **Owned Crates & Files**:
  - `crates/notefy-dsp/src/tab.rs`, `crates/notefy-dsp/src/tab/solver.rs`, `crates/notefy-dsp/src/tab/library.rs` (new), `crates/notefy-dsp/tests/tab_solver.rs`
  - `crates/notefy-ui/src/tab.rs`, `crates/notefy-ui/src/tab/editor.rs` (new), `crates/notefy-ui/src/tab/tests.rs`, `crates/notefy-ui/src/lib.rs`, `crates/notefy-ui/examples/preview.rs`
  - `crates/notefy-plugin/src/instruments.rs` (new), `crates/notefy-plugin/src/params.rs`, `crates/notefy-plugin/src/editor.rs`, `crates/notefy-plugin/src/lib.rs`
- **Real-Time Safety**: Zero changes to `process()` or audio-thread code. All instrument editing, solving, and disk I/O happen on the UI thread.
- **Out of Scope**:
  - Editing per-instrument `max_fret` in the UI (built-in fret counts are carried over when customizing; `max_fret` is stored in JSON for forward compatibility).
  - Capo offset, multiscale/fanned-fret compensation, or per-string partial capos.
  - MIDI/audio pitch-detection range filtering based on selected instrument (detection continues to cover A0–C7; out-of-range notes appear in the existing tab `omitted` counter).
  - Importing/exporting Guitar Pro or external tuning preset files.
