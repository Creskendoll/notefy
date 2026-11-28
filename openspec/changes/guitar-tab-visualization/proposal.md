# Proposal: Guitar Tab Visualization

## Why

Notefy already detects monophonic and polyphonic MIDI notes (`NoteEvent`) in real time and from loaded audio clips, displaying them on a piano-roll timeline. Guitarists learning or transcribing a passage from audio still have to manually translate piano-roll pitches into playable fretboard positions—a slow and ambiguous process because most pitches exist on multiple strings. Adding a time-aligned guitar tablature panel with up to three ergonomic, position-clustered fingering variations lets players immediately see how to play captured notes across the neck without leaving the plugin.

## What Changes

- **Open-ended fretted instrument model and multi-variant tab solver (`notefy-dsp`)**:
  - Add `InstrumentProfile` (open-string MIDI pitches, string labels, fret count) with a built-in `InstrumentProfile::guitar_6_standard()` (6-string standard tuning `e4 B3 G3 D3 A2 E2`, 24 frets), designed so future iterations can add mandolin, ukulele, bass, or >6-string profiles without changing solver or UI architecture.
  - Add a deterministic, pure-Rust tab arrangement solver (`generate_tab_variants`) that maps `&[NoteEvent]` to up to 3 playable variations clustered within a 5-fret hand span (allowing jumps >5 frets when required, with stronger clustering penalty on fast note transitions), ordered from the top of the fretboard (headstock / low frets) to the bottom (guitar body / high frets).
  - Omit notes outside the instrument's playable range (MIDI 40–88 for standard 6-string guitar) or exceeding simultaneous string capacity (>6 voices), returning an explicit `omitted_count` for UI feedback.
- **Time-aligned collapsible tab panel (`notefy-ui`)**:
  - Add a `Tab` toggle button to the top menu bar (hidden by default) and a bottom tab panel below the piano-roll scrollbar sharing the exact horizontal time axis (`view_start_sec`, `view_span_sec`), gutter width (`48 px`), and playhead (zoom, pan, and seek remain on the piano roll, ruler, and scrollbar).
  - Render a tab header bar with a variation selector (`1` / `2` / `3` for available variants) and a subtle `"{n} omitted"` counter badge when `omitted_count > 0`.
  - Render 6 horizontal string lines (`e`, `B`, `G`, `D`, `A`, `E`) with fret-number badges styled in Notefy's dark theme and pitch-class palette, supporting active-note playhead highlighting, hover tooltips (note name, string, fret, time), and left-click note auditioning.
  - Extend `examples/preview.rs` with a `T` toggle shortcut and `--tab` CLI flag for visual verification.
- **DAW parameter persistence and editor wiring (`notefy-plugin`)**:
  - Add two host parameters to `NotefyParams`: `show_tab` (`BoolParam`, default `false`) and `tab_variant` (`IntParam`, range `1..=3`, default `1`).
  - Wire `show_tab` and `tab_variant` between `NotefyParams`, `settings::show`, `NotefyUi`, and `UiActions` in `editor.rs`.

## Capabilities

### New Capabilities

- `tab-generation`: Pure-Rust fretted instrument profile model and deterministic dynamic-programming solver that converts `&[NoteEvent]` into up to 3 position-clustered tab variations ordered from headstock to body, with out-of-range and voice-overflow tracking.
- `tab-visualizer`: Time-aligned collapsible guitar tablature panel in `notefy-ui` with top-bar toggle, variation selector, out-of-range counter badge, playhead highlighting, hover tooltips, and left-click auditioning.
- `tab-plugin-integration`: DAW host parameter persistence (`show_tab`, `tab_variant`), Settings drawer toggle, and `editor.rs` action wiring for the tab panel.

### Modified Capabilities

<!-- None: no existing specs under openspec/specs/ are modified. -->

## Impact

- **Owned crates and files**:
  - `crates/notefy-dsp`: `src/lib.rs`, `src/tab.rs`, `src/tab/solver.rs`, `tests/tab_solver.rs`
  - `crates/notefy-ui`: `src/lib.rs`, `src/theme.rs`, `src/tab.rs`, `src/tests.rs`, `src/timeline.rs` (`CLICK_HIGHLIGHT` visibility), `examples/preview.rs`
  - `crates/notefy-plugin`: `src/params.rs`, `src/settings.rs`, `src/editor.rs`
- **Dependencies**: Zero new crate dependencies. Preserves all crate isolation invariants (`notefy-dsp` has no `nih_plug`/`egui`/`baseview`; `notefy-ui` has no `nih_plug`; single `egui 0.31` version).
- **Audio thread impact**: None. Tab generation runs exclusively on the UI thread (cached by event fingerprint) and never touches `process()`.
- **Out of scope for this iteration**:
  - Additional instrument presets or UI selector (mandolin, ukulele, bass, 7/8-string guitars, alternate tunings, capo) — only the extensible `InstrumentProfile` data model and 6-string standard 24-fret guitar preset ship now.
  - Playing technique annotations (bends, hammer-ons, pull-offs, slides, vibrato, palm mutes, harmonics).
  - Exporting tabs (ASCII tab, Guitar Pro, MusicXML, PDF).
  - Manual drag-and-drop editing of fret assignments.
  - Octave transposition of out-of-range notes.
