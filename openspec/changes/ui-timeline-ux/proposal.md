# Proposal: ui-timeline-ux — Seek Bar Drag/Reset, Active Row Color, Off-Screen Indicators & Auto-Focus Camera

## Parallelization & Dependencies

- **Wave:** `Wave 1` (`[PARALLEL]`)
- **Can run in parallel with:** `ui-hud-stability`, `clip-streaming-worker`
- **Depends on:** None
- **Owned crates/files:**
  - `crates/notefy-ui/src/timeline.rs`
  - `crates/notefy-ui/src/theme.rs`
  - `crates/notefy-ui/src/lib.rs` (only `NotefyViewState`, `NotefyUi` accessors, `draw_menu_bar` Auto-Focus button, and tests — NO breaking changes to `VisualizerSnapshot` or `UiActions`)
- **Out of scope:**
  - `crates/notefy-ui/src/hud.rs` (owned by `ui-hud-stability`).
  - `Follow Host` top-bar toggle, auto-record / 5s silence stop, and Settings reorder (owned by Wave 2 `plugin-follow-host-and-settings`).
  - Async audio clip loading and progress bar (owned by `clip-streaming-worker` + Wave 3 `clip-progressive-ui`).
  - Guitar tab / fretboard mapping.

## Why

Four related UX issues live in the piano-roll timeline (`crates/notefy-ui/src/timeline.rs`):
1. Dragging the seek bar stops responding the moment the mouse pointer leaves the 22 px time-ruler row vertically, and there is no quick button to reset the playhead to `0:00`.
2. The full-width background highlight for the currently played note row uses amber (`theme::ACTIVE_NOTE` at 10% alpha), which reads as light brown on the dark canvas instead of matching the sky-blue seek bar (`theme::ACCENT`).
3. When a played note falls outside the current panned/zoomed viewport (above, below, left, or right), there is no on-canvas indicator showing where it is being drawn.
4. There is no user-facing **Auto-Focus** toggle to automatically pan and zoom the camera to keep the seekbar and newly created notes framed in view.

## What Changes

- **Seek bar drag & reset button:** Keep scrubbing `seek_to_sec` using pointer X throughout a primary drag started on `ruler_canvas` even when pointer Y leaves the 22 px ruler strip. Add a compact `|<` reset button in the `48×22` px ruler gutter corner that emits `seek_to_sec = Some(0.0)` and jumps the view to `0:00`.
- **Active note row highlight color:** Change `paint_active_row` in `timeline.rs` from `theme::ACTIVE_NOTE` (light brown wash) to `theme::ACCENT` (seek-bar blue wash at 10% alpha, edge strokes at 25% alpha), while keeping the active note block itself `theme::ACTIVE_NOTE`.
- **Off-screen active note indicators:** When any sounding/active note lies outside the visible MIDI range `[lo, hi]` or time range `[view_start_sec, view_end_sec]`, render compact directional edge badges (`▲ <note>`, `▼ <note>`, `◀`, `▶`) on the corresponding canvas edge; clicking a badge jumps the camera to reveal the off-screen note(s).
- **Auto-Focus camera option:** Add an `"Auto-Focus"` toggle button in the top bar (`draw_menu_bar` in `lib.rs`, default `true` or `false` — pinned to `true` in `design.md` with clear manual-override behavior) backed by `NotefyViewState.auto_focus` (`NotefyUi::auto_focus()` / `set_auto_focus(bool)`). When enabled and notes are being created, smoothly pan & zoom pitch vertically to fit recent/active notes and keep the playhead + recent notes horizontally framed (auto-zooming out if needed).

## Capabilities

### New Capabilities
- `timeline-seek-and-reset`: Pointer-Y-independent seek bar dragging and one-click reset-to-start button in the ruler gutter.
- `timeline-active-row-and-offscreen-indicators`: Seek-bar-colored active row highlight and directional off-screen active note edge indicators.
- `timeline-auto-focus-camera`: Top-bar `"Auto-Focus"` camera mode that smoothly pans and zooms vertically and horizontally to frame the playhead and newly created notes.

### Modified Capabilities
- None.

## Impact

- Self-contained inside `crates/notefy-ui` (`timeline.rs`, `theme.rs`, `lib.rs`); `VisualizerSnapshot` and `UiActions` signatures remain unchanged so `notefy-plugin` and `preview.rs` compile without edits during Wave 1.
