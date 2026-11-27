# Spec: timeline-ux-and-auto-focus

## ADDED Requirements

### Requirement: Seek bar dragging tracks cursor X outside the time ruler row
Once a primary-button drag starts on the time ruler (`ruler_canvas`), the timeline MUST continue emitting `UiActions.seek_to_sec` from the pointer's X coordinate even when the pointer's Y coordinate moves outside the `22.0` px ruler strip (above or below into the canvas/HUD) or past the left/right edges (clamped to `[view_start_sec, view_end_sec]`).

#### Scenario: Dragging below the ruler row keeps scrubbing the seek bar
- **WHEN** the user presses primary mouse button inside `ruler_canvas` at `x = 25%` of `ruler_canvas.width()` and drags to `x = 75%`, `y = ruler_canvas.bottom() + 120.0` (well inside the note canvas)
- **THEN** `UiActions.seek_to_sec` is `Some(t)` where `|t - (view_start_sec + 0.75 * view_span_sec)| <= 0.05` s.

#### Scenario: Dragging past the left edge clamps to view_start_sec (>= 0.0)
- **WHEN** a primary drag started on `ruler_canvas` moves to `x = ruler_canvas.left() - 40.0`, `y = ruler_canvas.bottom() + 80.0`
- **THEN** `UiActions.seek_to_sec` is `Some(t)` with `t == view_start_sec.max(0.0)` and is finite.

#### Scenario: Primary drag starting on the note canvas does NOT trigger seek
- **WHEN** the user presses primary mouse button inside `canvas_rect` (below the ruler) and drags horizontally
- **THEN** `UiActions.seek_to_sec` remains `None`.

### Requirement: Reset seek bar button in the ruler gutter corner
The timeline MUST render a compact button labeled `"|<"` inside the ruler's left gutter corner (`width = GUTTER_WIDTH = 48.0` px, `height = RULER_HEIGHT = 22.0` px) with tooltip `"Reset seek bar to start (0:00)"`. Clicking it MUST emit `UiActions.seek_to_sec = Some(0.0)` and set `view_start_sec = 0.0`.

#### Scenario: Clicking the reset button seeks to 0.0 and scrolls to start
- **WHEN** `now_sec == 25.0`, `view_start_sec == 15.0`, and the user clicks the `"|<"` button in the ruler gutter
- **THEN** `UiActions.seek_to_sec` equals `Some(0.0)` and `view_start_sec` equals `0.0`.

#### Scenario: Clicking reset button does not emit click on ruler_canvas
- **WHEN** the user clicks inside the `"|<"` button rect
- **THEN** only `Some(0.0)` is emitted and no non-zero seek timestamp is produced.

### Requirement: Active note row highlight uses seek-bar color
`paint_active_row` MUST paint the full-width semitone row highlight for currently sounding notes using `theme::ACCENT` (`#4FC3F7`, matching the seek bar/playhead): fill at `theme::ACCENT.gamma_multiply(0.10)` and top/bottom edge strokes at `1.0` px `theme::ACCENT.gamma_multiply(0.25)`. The active note block itself (`ev.is_active == true`) MUST remain `theme::ACTIVE_NOTE` (`#FFB74D`).

#### Scenario: Active row color matches seek-bar accent constant
- **WHEN** `timeline::active_row_colors()` is queried
- **THEN** the fill color equals `theme::ACCENT.gamma_multiply(0.10)` and the edge color equals `theme::ACCENT.gamma_multiply(0.25)`.

### Requirement: Off-screen active note directional indicators
Whenever one or more active notes lie outside the visible MIDI range `[lo, hi]` or time range `[view_start_sec, view_end_sec]`, the timeline MUST paint directional edge badges (`▲ <note>`, `▼ <note>`, `◀ Live`, `Live ▶`, appending ` +N` for extra notes) inside `canvas_rect`. Clicking a badge MUST pan the viewport to reveal the off-screen note(s).

#### Scenario: Active note above visible pitch range shows top indicator and click reveals it
- **WHEN** `state.manual_view == true`, `state.view == (48.0, 72.0)` (C3..C5), and an active note at MIDI `84` (C6) is sounding
- **THEN** a top-edge indicator badge with text `"▲ C6"` is painted inside `canvas_rect` near `canvas_rect.top()`
- **AND** clicking that badge shifts `state.view` so `84.0` lies inside `[state.view.0, state.view.1]`.

#### Scenario: Active note below visible pitch range shows bottom indicator
- **WHEN** `state.manual_view == true`, `state.view == (60.0, 84.0)` (C4..C6), and two active notes at MIDI `40` (E2) and MIDI `48` (C3) are sounding
- **THEN** a bottom-edge indicator badge with text `"▼ E2 +1"` is painted near `canvas_rect.bottom()`.

#### Scenario: Active note off-screen horizontally shows left or right edge indicator
- **WHEN** `state.follow_live == false`, `view_start_sec == 0.0`, `view_span_sec == 10.0`, `now_sec == 25.0`, and an active note is sounding at `t = 25.0`
- **THEN** a right-edge indicator badge (`"▶"`) is painted near `canvas_rect.right()`
- **AND** clicking it re-enables `state.follow_live = true` and brings `now_sec` into `[view_start_sec, view_end_sec]`.

#### Scenario: All active notes in view produces no indicators
- **WHEN** all active notes have `midi` within `[lo, hi]` and `now_sec` within `[view_start_sec, view_end_sec]` (or no notes are active)
- **THEN** no off-screen indicator badges are painted.

### Requirement: Top-bar Auto-Focus camera toggle and smooth framing
The top menu bar MUST include a toggle button labeled `"Auto-Focus"` (default `true`). When enabled, the camera MUST smoothly pan and zoom vertically (`AUTO_FRAME_TAU = 0.15` s, `±2` semitones, clamped `MIDI_MIN..=MIDI_MAX`) and horizontally (following `now_sec` and expanding `view_span_sec` when an active note exceeds `80%` of the span). Manual pan or zoom MUST disable `"Auto-Focus"`.

#### Scenario: Auto-Focus button toggles state and re-engages framing
- **WHEN** the user pans manually (disabling `auto_focus`), then clicks the `"Auto-Focus"` button in the top bar
- **THEN** `ui.auto_focus()` becomes `true`, `state.manual_view` becomes `false`, and `state.follow_live` becomes `true`.

#### Scenario: Manual scroll disables Auto-Focus
- **WHEN** `ui.auto_focus()` is `true` and the user scrolls the mouse wheel over the canvas
- **THEN** `ui.auto_focus()` becomes `false` and the camera stays at the user's chosen range.

#### Scenario: Long active note auto-zooms horizontal span when Auto-Focus is on
- **WHEN** `ui.auto_focus()` is `true`, `view_span_sec == 5.0`, and an active note starts at `t = 0.0` and grows to `now_sec = 8.0`
- **THEN** `view_span_sec` expands smoothly so both `start_sec = 0.0` and `now_sec = 8.0` remain inside `[view_start_sec, view_end_sec]` (within `<= 0.5` s after 60 frames at 60 Hz).
