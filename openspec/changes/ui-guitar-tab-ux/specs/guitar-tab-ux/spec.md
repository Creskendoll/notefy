# Guitar Tab UX

## ADDED Requirements

### Requirement: Fret-range-only tooltip on variant buttons
Hovering a guitar tab variant button (`1`, `2`, `3`) SHALL display `"Frets {min}–{max}"` and SHALL NOT include `"avg"` or mean fret statistics.

#### Scenario: Variant tooltip shows fret range without avg
- **WHEN** variant `0` has notes spanning frets `3` through `7` and the pointer hovers button `1`
- **THEN** the tooltip text SHALL be `"Frets 3–7"` and SHALL NOT contain `"avg"`

#### Scenario: Empty variant edge case
- **WHEN** a variant has `0` notes
- **THEN** the tooltip text SHALL be `"Frets 0–0"`

### Requirement: Pointing-hand cursor on variant buttons
Hovering any guitar tab variant button (`1`, `2`, `3`) SHALL set the cursor icon to `egui::CursorIcon::PointingHand`.

#### Scenario: Hovering variant button sets PointingHand
- **WHEN** the pointer hovers over variant button `1`, `2`, or `3`
- **THEN** `ui.ctx()` cursor icon SHALL be `egui::CursorIcon::PointingHand`

### Requirement: Duration-scaled guitar tab note bars
Each guitar tab note badge SHALL extend horizontally from `start_sec` to `end_sec` (resolved from the matching `NoteEvent` in `snapshot.events`, using `snapshot.now_sec` while `ev.is_active`), with a minimum width of `theme::TAB_BADGE_MIN_WIDTH` (`18.0` px). The fret number SHALL be left-aligned inside the bar (with `4.0` px left padding) when wider than `TAB_BADGE_MIN_WIDTH` and centered when at minimum width.

#### Scenario: Long note extends horizontally across its duration
- **WHEN** a note has `start_sec = 1.0` and `end_sec = 3.0` within a `10.0` s viewport on a `500.0` px wide canvas (`50.0` px/s)
- **THEN** the rendered badge width SHALL be `100.0` px (within `1.0` px tolerance), starting at the `1.0` s X coordinate
- **AND** the fret label SHALL be left-aligned inside the badge

#### Scenario: Short or zero-duration note uses minimum width
- **WHEN** a note has duration `0.05` s (`2.5` px at `50.0` px/s)
- **THEN** the rendered badge width SHALL be `18.0` px (`theme::TAB_BADGE_MIN_WIDTH`)

#### Scenario: Active note grows with playhead
- **WHEN** a note has `is_active = true`, `start_sec = 1.0`, and `snapshot.now_sec = 2.5`
- **THEN** the badge right edge SHALL track `time_to_x(2.5, ...)`

### Requirement: Timeline navigation gestures on Guitar Tab panel
Hovering or interacting with the Guitar Tab staff canvas (`canvas_rect`) SHALL support the same horizontal and zoom-to-fit timeline navigation gestures as the MIDI piano-roll canvas:
- `Ctrl/Cmd + wheel`: cursor-anchored horizontal zoom (`apply_horizontal_zoom`)
- `Shift + wheel` or vertical wheel: horizontal pan (`apply_horizontal_scroll`)
- Middle-mouse drag: horizontal pan (`apply_horizontal_drag`)
- `Ctrl + Right-Click`: zoom to fit (`apply_zoom_to_fit`)

#### Scenario: Ctrl+wheel over Guitar Tab canvas zooms horizontally
- **WHEN** the pointer hovers over the Guitar Tab `canvas_rect` and `Ctrl+wheel` is scrolled
- **THEN** `state.view_span_sec` and `state.view_start_sec` SHALL update identically to scrolling over the MIDI timeline canvas, keeping the timestamp under the pointer anchored

#### Scenario: Middle-mouse drag over Guitar Tab canvas pans horizontally
- **WHEN** the user middle-drags horizontally across the Guitar Tab `canvas_rect` by `dx` pixels
- **THEN** `state.view_start_sec` SHALL pan horizontally by `-dx / canvas_w * view_span_sec` (clamped to `[0.0, max_start]`) and `state.auto_focus` SHALL be set to `false`

#### Scenario: Ctrl+Right-Click over Guitar Tab canvas zooms to fit
- **WHEN** the user performs `Ctrl+Right-Click` inside the Guitar Tab `canvas_rect` with non-empty `snapshot.events`
- **THEN** `apply_zoom_to_fit` SHALL frame all finite events horizontally and vertically

#### Scenario: Clicking a fret badge still auditions without starting a pan
- **WHEN** the user primary-clicks a fret badge inside the Guitar Tab `canvas_rect`
- **THEN** `actions.audition_note` SHALL be emitted for that note's `NoteEvent`

### Requirement: Offscreen Live indicators only while the playhead moves
The timeline SHALL show the `"◀ Live"` or `"Live ▶"` offscreen indicator only while `snapshot.now_sec` advances as playback or recording runs. A stationary playhead SHALL hide both indicators.

#### Scenario: Stationary playhead hides Live indicators
- **WHEN** the playhead is outside the visible time range and `snapshot.now_sec` remains stationary
- **THEN** neither Live indicator SHALL be rendered

#### Scenario: Moving playhead shows the relevant Live indicator
- **WHEN** playback or recording advances `snapshot.now_sec` and the playhead is outside the visible time range
- **THEN** the corresponding left or right Live indicator SHALL be rendered

### Requirement: Concise note hover metrics
Hovering a timeline note SHALL show note label, cents, and confidence on one line, separated by `" · "`, without the standalone `"c"` suffix.

#### Scenario: Note hover uses middot-separated metrics
- **WHEN** the pointer hovers over a timeline note
- **THEN** the tooltip SHALL show `"{label} · Cents: {cents:+.1} · Conf: {conf_pct:.0}%"` on one line

### Requirement: Concise tab badge hover tooltip
Hovering a tab badge SHALL retain note name, string position, and fret without showing the note's timestamp.

#### Scenario: Tab badge tooltip omits timestamp
- **WHEN** the pointer hovers over a tab badge
- **THEN** the tooltip SHALL show note name, `"String N (label)"`, and fret, and SHALL NOT show a trailing timestamp
