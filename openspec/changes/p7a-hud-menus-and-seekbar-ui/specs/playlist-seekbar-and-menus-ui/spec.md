# Delta Specification: P7A — HUD Menus, Confidence Meter Relocation, Hover Cleanup & Playlist Seek Bar UI

## ADDED Requirements

### Requirement: Traditional File Submenu for Open and MIDI Export
The visualizer UI MUST provide a top menu bar containing a `File` submenu with `Open Audio...` and `Export MIDI...` menu items, and MUST NOT render inline `Open` or `MIDI` buttons in the HUD control row.

#### Scenario: Open Audio menu item triggers open_audio action
- **WHEN** the user opens the `File` submenu and clicks `Open Audio...`
- **THEN** `UiActions::open_audio` is `true` for that single frame and `false` on the subsequent frame

#### Scenario: Export MIDI menu item disabled when history is empty
- **GIVEN** `snapshot.events` is empty
- **WHEN** the user opens the `File` submenu
- **THEN** `Export MIDI...` is rendered disabled and clicking it does NOT set `UiActions::export_midi`

#### Scenario: Export MIDI menu item triggers export_midi action when notes exist
- **GIVEN** `snapshot.events` contains at least 1 `NoteEvent`
- **WHEN** the user opens the `File` submenu and clicks `Export MIDI...`
- **THEN** `UiActions::export_midi` is `true` for that single frame and `false` on the subsequent frame

### Requirement: Opt-In Confidence Meter Under Note Pitch Bar
The visualizer UI MUST hide the confidence meter by default (`show_confidence_meter == false`) and MUST render it directly underneath the center note pitch (cents tuning) bar when enabled via `NotefyUi::set_show_confidence_meter(true)`.

#### Scenario: Confidence meter hidden by default
- **GIVEN** a newly constructed `NotefyUi::new()`
- **WHEN** `NotefyUi::show` renders a voiced `VisualizerSnapshot` with `confidence = 0.92`
- **THEN** no confidence meter bar or `"CONF"` label is painted anywhere in the HUD

#### Scenario: Confidence meter rendered under pitch bar when enabled
- **GIVEN** `NotefyUi::set_show_confidence_meter(true)` has been called
- **WHEN** `NotefyUi::show` renders a voiced `VisualizerSnapshot` with `confidence = 0.85`
- **THEN** a compact confidence meter bar is painted inside the center tuning-bar region below the `-50c / 0 / +50c` scale labels, with fill width proportional to `0.85` (within `±1.0 px`)

#### Scenario: Non-finite confidence sanitized when enabled
- **GIVEN** `NotefyUi::set_show_confidence_meter(true)`
- **WHEN** `snapshot.current_pitch` has `confidence = f32::NAN` or `f32::INFINITY`
- **THEN** `NotefyUi::show` does not panic and clamps the rendered fill fraction to `[0.0, 1.0]`

### Requirement: Removal of Freeze and Live HUD Toggles
The HUD MUST NOT display `Freeze` or `Live` toggle buttons; only `Clear` and `#`/`b` remain in the HUD right-hand control row.

#### Scenario: HUD right controls contain only Clear and accidental toggle
- **WHEN** `NotefyUi::show` renders at any width `>= 480 px`
- **THEN** `Clear` emits `UiActions::clear_history`, `#`/`b` emits `UiActions::toggle_accidental_style`, and no `Freeze` or `Live` buttons are allocated or clickable

### Requirement: Note Hover Tooltip Without Time Information
Hovering over a rendered note block MUST display a tooltip containing the note name, average cents deviation, and confidence percentage, and MUST NOT display relative timestamps or note duration.

#### Scenario: Hover tooltip omits time and duration text
- **GIVEN** a visible note block (`A4`, `start_sec = 1.0`, `end_sec = 2.5`, `avg_cents = +3.0`, `confidence = 0.90`)
- **WHEN** the pointer hovers over the note block
- **THEN** the tooltip displays `"A4"` and `"Cents: +3.0 c | Conf: 90%"` and contains no `"->"`, `"ms"`, or relative second range

### Requirement: FL Studio Playlist-Style Seek Bar and Left-Anchored Playback Viewport
The timeline MUST display an interactive top time-ruler / seek bar (`height = 22.0 px`) above the piano-roll canvas with a playhead handle and vertical playhead line positioned at `time_to_x(snapshot.now_sec)`, MUST start the viewport at `0.0 s`, and MUST emit `UiActions::seek_to_sec` when clicked or dragged.

#### Scenario: Playback from 0.0 s starts at the left edge of the timeline
- **GIVEN** a newly constructed `NotefyUi::new()` with initial `view_span_sec = 10.0`
- **WHEN** `snapshot.now_sec` advances from `0.0` to `2.0` with a note in `[0.0, 2.0]`
- **THEN** `view_start_sec` remains `0.0`, the note renders starting at `canvas_rect.left()`, and the vertical playhead line renders at `20%` across `canvas_rect` (not pinned to `canvas_rect.right()`)

#### Scenario: Advancing playhead past right edge auto-scrolls viewport
- **GIVEN** `view_start_sec = 0.0` and `view_span_sec = 10.0` with auto-follow active
- **WHEN** `snapshot.now_sec` advances to `12.5`
- **THEN** `view_start_sec` advances to `2.5` so the playhead stays visible at the right edge of `canvas_rect`

#### Scenario: Clicking or dragging the seek bar emits seek_to_sec
- **GIVEN** `view_start_sec = 4.0` and `view_span_sec = 10.0`
- **WHEN** the user clicks or drags at the horizontal midpoint (`50%`) of the seek bar
- **THEN** `UiActions::seek_to_sec` is `Some(t)` with `|t - 9.0| < 0.05` (and clamped `>= 0.0` for negative/left-edge positions)

#### Scenario: Non-finite playhead or zero-size canvas handled safely
- **WHEN** `snapshot.now_sec` is `f64::NAN` or the available rect is `0 x 0`
- **THEN** `NotefyUi::show` does not panic and emits `seek_to_sec = None`

### Requirement: Unbounded Horizontal Zoom Without Fixed Finite Window
The timeline MUST NOT enforce a fixed finite window from `snapshot.window_sec` and MUST allow horizontal zoom out up to the full board duration `max(total_duration_sec, 3600.0)` while preserving `MIN_WINDOW_SEC = 0.5 s`.

#### Scenario: Changing snapshot.window_sec does not override user zoom
- **GIVEN** the user zoomed horizontally to `view_span_sec = 4.0`
- **WHEN** subsequent frames pass `snapshot.window_sec = 10.0` or `20.0`
- **THEN** `view_span_sec` remains `4.0`

#### Scenario: Zooming out fits recordings longer than 30 seconds
- **GIVEN** captured notes spanning `[0.0, 600.0]` seconds
- **WHEN** the user triggers `Ctrl + Right-Click` (zoom-to-fit) or zooms out with `Ctrl + Wheel`
- **THEN** `view_span_sec` expands past `30.0` s to frame the full `600.0` s span
