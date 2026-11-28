# Proposal: Guitar Tab UX (`ui-guitar-tab-ux`)

## Why
The Guitar Tab panel currently renders fret badges as fixed 18 px squares rather than duration bars, shows an unhelpful `avg` fret number in variant tooltips, lacks pointing-hand hover cursors on variant buttons, and ignores timeline pan/zoom gestures that work on the MIDI piano-roll canvas. Aligning tab note widths, tooltips, hover cursors, and timeline gestures with the MIDI panel makes both views feel cohesive and directly navigable.

## What Changes
- Remove `· avg {:.1}` from tab variant button tooltips in `tab.rs`, keeping only `"Frets {min}–{max}"`.
- Show `egui::CursorIcon::PointingHand` on hover for tab variant buttons (`1`, `2`, `3`).
- Extend tab note badges horizontally across `[start_sec, end_sec]` (using the matching `NoteEvent`'s `end_sec`, or `snapshot.now_sec` while `ev.is_active`), with a minimum width of `theme::TAB_BADGE_MIN_WIDTH` (`18.0` px) and the fret number left-aligned inside the bar (matching MIDI note blocks).
- Support timeline navigation gestures on the Guitar Tab canvas (`Ctrl/Cmd+wheel` horizontal zoom, `Shift+wheel` / wheel horizontal pan, middle-mouse drag horizontal pan, `Ctrl+Right-Click` zoom-to-fit) via a shared gesture helper with `timeline.rs`.

## Capabilities

### New Capabilities
- `guitar-tab-ux`: Duration-scaled guitar tab note bars with left-aligned fret labels, fret-range-only variant tooltips, pointing-hand hover cursors on variant buttons, and shared timeline pan/zoom gestures on the tab canvas.

### Modified Capabilities
- None (no existing spec under `openspec/specs/`).

## Dependencies & Ownership
- **Dependencies**: None — can be implemented in parallel with `ui-settings-panel-ux` and `ui-topbar-and-panel-layout`.
- **Owned files**:
  - `crates/notefy-ui/src/tab.rs`
  - `crates/notefy-ui/src/timeline.rs`
  - `crates/notefy-ui/src/timeline/viewport.rs`
- **Out of scope**:
  - Top menu bar dividers and Guitar Tab panel vertical resizing/margin (owned by `ui-topbar-and-panel-layout`).
  - Settings panel controls and resizing (owned by `ui-settings-panel-ux`).
  - `notefy-dsp` tab solver changes (duration is read from `snapshot.events` via `note.event_id`).

## Impact
- `crates/notefy-ui`: `tab::show`, `tab::paint_badge`, and shared gesture handling extracted/reused from `timeline.rs` / `timeline/viewport.rs`.
- No changes to `notefy-dsp` or `notefy-plugin`.
