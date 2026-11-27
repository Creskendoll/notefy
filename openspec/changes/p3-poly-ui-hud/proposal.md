# Proposal: p3 — Polyphonic UI HUD & Timeline

## Why

`notefy-ui` currently displays only a single `active_note: Option<NoteInfo>` in the live HUD, and `timeline::max_event_end` assumes `events.last()` is always the latest/active event. To visualize polyphonic chords cleanly on both the HUD and the piano roll, `notefy-ui` must render multiple simultaneous active notes and compute timeline bounds across all active events.

## What Changes

- Extend `VisualizerSnapshot<'a>` in `crates/notefy-ui/src/lib.rs` with `pub active_notes: &'a [NoteInfo]` (keeping `active_note: Option<NoteInfo>` for primary-note cents/Hz readout; `active_notes` holds all active voices sorted by MIDI ascending).
- Update `crates/notefy-ui/src/hud.rs` to display all active notes when `active_notes.len() > 1` (primary note + cents meter, plus compact note badges/chips for all sounding voices), while keeping the single-note HUD layout identical when `<= 1` note is active.
- Update `crates/notefy-ui/src/timeline.rs` (`max_event_end` and `visible_events`) to handle overlapping concurrent active/long notes rather than assuming `events.last()` is the sole active event or that `end_sec` is monotonic.
- Update `crates/notefy-ui/examples/preview.rs` with a chord/polyphonic toggle (`P` key and `--poly` CLI flag) to preview multi-note HUD and overlapping piano-roll blocks.
- Update the `VisualizerSnapshot` struct literal in `crates/notefy-plugin/src/pipeline.rs` to supply `active_notes: &[]` so the workspace compiles cleanly at this checkpoint (full wiring happens in `p4-plugin-integration`).

## Dependencies & Ownership

- **Depends on:** `p1-poly-dsp-types`, `p2-b-poly-tracker-history`.
- **Owned crates/files:**
  - `crates/notefy-ui/src/lib.rs`
  - `crates/notefy-ui/src/hud.rs`
  - `crates/notefy-ui/src/timeline.rs`
  - `crates/notefy-ui/examples/preview.rs`
  - `crates/notefy-plugin/src/pipeline.rs` (only the `VisualizerSnapshot` struct literal `active_notes: &[]` so workspace builds)
- **Out of scope:**
  - `notefy-plugin` `max_voices` parameter, `rtrb` `PitchFrame` wiring, and clip analysis (`p4-plugin-integration`).
  - Guitar tab / fretboard mapping.

## Capabilities

### New Capabilities
- `poly-ui-visualization`: Multi-note live HUD badge display and overlapping active-event timeline bounds in `notefy-ui`.

### Modified Capabilities
- None.

## Impact

- `notefy-ui` remains free of `nih_plug` (`egui 0.31` + `notefy-dsp` only; `eframe 0.31` dev-dep for `preview.rs`).
- Single-note HUD and timeline behavior remain visually unchanged when `<= 1` voice is active.
