# Proposal: P1C — Note Visualizer UI

- **Read first:** `openspec/PLAN.md`, `openspec/CONTRACTS.md` (§3 conventions, §4 types, §5.5 UI contract)
- **Depends on:** `p0-bootstrap-and-contracts`
- **Parallelizable with:** `p1a-pitch-detection-dsp`, `p1b-note-tracker-dsp`
- **Owned Crates / Files:** `crates/notefy-ui/src/{lib,theme,hud,timeline}.rs` (bodies; **public signatures in `lib.rs` are frozen by p0**), `crates/notefy-ui/examples/preview.rs`. No `Cargo.toml`/`Cargo.lock` edits (`egui 0.31`, `eframe 0.31` pre-declared).

## Why
The graphical note visualizer (HUD + scrolling piano-roll timeline) only depends on `VisualizerSnapshot` and `notefy-dsp::types` from p0. An agent can build, unit-test, and visually preview the whole UI using synthetic `NoteEvent` data in parallel with `p1a`/`p1b`. Labels use `midi_to_label` from `types.rs` (p0), so p1c needs nothing from p1b.

## What Changes
- Dark theme (`theme.rs`: `apply_theme(ctx)`, palette and layout constants).
- HUD (`hud.rs`): large active-note readout + Hz, `-50c…+50c` tuning bar, signal level/confidence indicator, Freeze, Clear, `#`/`b` buttons. Empty state `--`.
- Scrolling timeline (`timeline.rs`): left pitch-axis gutter, semitone/octave grid, `NoteEvent` blocks with labels, live active-note extension to the playhead, hover tooltips, smooth auto-framing of the visible pitch range + mouse-wheel vertical override.
- Pure, unit-tested geometry/state functions (time→x, midi→y, auto-framing, hit-testing, cents→bar position, freeze/clear state) — see `design.md` for exact signatures and constants.
- `examples/preview.rs`: `eframe 0.31` app that plays a synthetic looping melody into `NotefyUi::show`, with keyboard hooks to test edge cases.

**Out of Scope:**
- Real audio/DSP (`p1a`, `p1b`), DAW parameter persistence and the Settings panel (`p3a`; the panel is built in `notefy-plugin`, not here).
- Guitar tab / fretboard panel (Iteration 2). Keep `show()` layout modular (HUD / timeline as separate functions) so a panel can be added later.

## Capabilities

### New Capabilities
- `note-timeline-ui`: Scrolling piano-roll timeline with pitch axis, active-note extension, hover inspection and auto-framing.
- `live-note-hud`: Current-note readout, cents tuning meter, signal indicator, and Freeze/Clear/`#`/`b` controls.

## Impact
- Modifies only `crates/notefy-ui/`.
