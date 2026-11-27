# Spec Delta: timeline-navigation

## Purpose

Provides full horizontal and vertical navigation (pan, zoom, zoom-to-fit, scrollbar, and live-follow) on a continuously growing timeline using FL Studio's default Piano Roll shortcuts.

## ADDED Requirements

### Requirement: Growing timeline span retains full captured range
The timeline SHALL compute `total_duration_sec` as `max(render_now, max_event_end_sec, view_span_sec)` and SHALL allow panning across `[0.0, total_duration_sec]` without clipping notes outside the live `[now - window_sec, now]` window.

#### Scenario: Panning back reveals older notes
- **WHEN** `total_duration_sec` is `120.0 s` with a note at `5.0..6.0 s` and `view_span_sec` is `10.0 s`
- **THEN** panning `view_start_sec` to `0.0 s` SHALL render the `5.0..6.0 s` note on the canvas

### Requirement: FL Studio default mouse and keyboard navigation
The timeline SHALL respond to FL Studio Piano Roll navigation bindings when the pointer is over the timeline canvas.

#### Scenario: Shift+Wheel pans horizontally and pauses follow_live
- **WHEN** the user scrolls `Shift + Mouse Wheel` while `follow_live` is `true`
- **THEN** `view_start_sec` SHALL shift by `±10%` of `view_span_sec` per scroll notch (clamped to `[0.0, max_start]`) and `follow_live` SHALL become `false`

#### Scenario: Ctrl+Wheel compresses / zooms horizontally around the pointer (Playlist-style)
- **WHEN** the user scrolls `Ctrl + Mouse Wheel` **down** over the timeline at pointer X (timestamp `t_cursor`)
- **THEN** the timeline SHALL compress horizontally: `view_span_sec` SHALL grow (more seconds visible, narrower note blocks), anchored at `t_cursor`
- **WHEN** the user scrolls `Ctrl + Mouse Wheel` **up**
- **THEN** the timeline SHALL zoom back in: `view_span_sec` SHALL shrink (fewer seconds, wider blocks), anchored at `t_cursor`
- **AND** in both directions the span SHALL stay clamped to `[0.5, 3600.0]` s, `view_start_sec` SHALL stay clamped to `[0.0, max_start]`, and `follow_live` SHALL become `false`
- **AND** the input SHALL come from egui's Ctrl+wheel zoom channel (`InputState::zoom_delta`), not `smooth_scroll_delta`, without changing global UI zoom or the persisted `window_sec` parameter

#### Scenario: Alt+Wheel zooms vertically around the pointer
- **WHEN** the user scrolls `Alt + Mouse Wheel` over the timeline
- **THEN** the visible semitone span SHALL scale within `[8.0, 87.0]` semitones and `manual_view` SHALL become `true`

#### Scenario: Middle-mouse drag pans in 2D
- **WHEN** the user drags with the middle mouse button across the timeline by `(dx, dy)` pixels
- **THEN** `view_start_sec` SHALL shift by `-dx / canvas_width * view_span_sec` and the vertical MIDI range SHALL shift proportionally to `dy`

#### Scenario: Ctrl+Right-Click zooms to fit captured notes
- **WHEN** the user presses `Ctrl + Right-Click` on a timeline containing notes spanning `[2.0, 45.0] s` and MIDI `48..=72`
- **THEN** the viewport SHALL frame `[2.0, 45.0] s` (with small horizontal padding) and `[46.0, 74.0]` MIDI

#### Scenario: Home and End keys jump to start or live edge
- **WHEN** the user presses `Home`
- **THEN** `view_start_sec` SHALL jump to `0.0` and `follow_live` SHALL become `false`
- **WHEN** the user presses `End`
- **THEN** `follow_live` SHALL become `true` and the viewport SHALL snap to `[render_now - view_span_sec, render_now]`

### Requirement: Horizontal scrollbar and Live toggle
The timeline SHALL display a draggable horizontal scrollbar representing `[view_start_sec, view_end_sec]` within `[0.0, total_duration_sec]` and a `Live` button to re-enable live-edge tracking.

#### Scenario: Dragging the scrollbar scrubs time
- **WHEN** `total_duration_sec` is `60.0 s` and the user drags the scrollbar thumb to the midpoint
- **THEN** `view_start_sec` SHALL update to the corresponding timestamp and `follow_live` SHALL become `false`

#### Scenario: Clicking Live re-attaches to playhead
- **WHEN** `follow_live` is `false` and the user clicks the `Live` control
- **THEN** `follow_live` SHALL become `true` and `view_end_sec` SHALL track `render_now`

### Requirement: Ctrl+Wheel compression is covered by real input regression
The timeline SHALL be covered by a regression test that drives real `egui::Event::MouseWheel` (Ctrl) events through the widget (not only the pure zoom helper), in both directions.

#### Scenario: Real Ctrl+wheel events compress and zoom through the widget
- **WHEN** the regression test sends a real Ctrl+wheel-down event then Ctrl+wheel-up over the canvas
- **THEN** the first SHALL grow `view_span_sec` (compress) and the second SHALL shrink it (zoom in), with the anchored live-edge timestamp preserved and vertical scale unchanged

### Requirement: External freeze control
`NotefyUi` SHALL expose `set_frozen(&mut self, frozen: bool, now_sec: f64)` so host transport sync can control freeze state without mutating `VisualizerSnapshot`.

#### Scenario: External freeze locks and unlocks render_now
- **WHEN** `set_frozen(true, 12.5)` is called while `snapshot.now_sec` advances to `20.0`
- **THEN** `is_frozen()` SHALL be `true` and `render_now` SHALL remain `12.5` until `set_frozen(false, 20.0)` is called
