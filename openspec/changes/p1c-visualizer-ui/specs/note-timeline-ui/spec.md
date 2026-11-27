# Spec Delta

## Purpose
Defines the scrolling real-time piano-roll note timeline canvas in `notefy-ui`.

## ADDED Requirements

### Requirement: Real-Time Scrolling Note Timeline
`NotefyUi::show` SHALL render a time-vs-pitch canvas whose right edge is `snapshot.now_sec` and whose width spans `snapshot.window_sec` seconds (default 10), displaying completed and active `NoteEvent`s as labeled rounded horizontal blocks positioned by `midi` and time, with the active event extending continuously to the playhead, and SHALL paint only events inside the visible time window.

#### Scenario: Sequence and active note rendering
- **WHEN** `VisualizerSnapshot` contains completed notes (`E2`, `G2`) and an active note (`A2`)
- **THEN** three distinct labeled blocks appear at their pitch rows, the active block (active-note colour `#FFB74D`, `theme::ACTIVE_NOTE`) ends exactly at the playhead edge, and `time_to_x(now, now, w, rect) == rect.right()`

#### Scenario: Events outside the window and tiny events
- **WHEN** events end more than `window_sec` before `now_sec`, or an event lasts 5 ms
- **THEN** old events are not painted (`visible_events` excludes them) and the 5 ms event is still drawn at ≥ 2 px width

### Requirement: Readable Pitch Axis and Auto-Framing
The timeline SHALL render a left gutter with note-name labels (per `snapshot.accidental_style`), semitone grid lines with emphasized octave (C) lines, and SHALL smoothly auto-frame the visible pitch range (minimum 24 semitones, 2-semitone padding, time constant 0.15 s, clamped to A0–C8) around the visible notes, with mouse-wheel vertical scroll as manual override and double-click to re-enable auto-framing.

#### Scenario: Pitch range shifts from bass to treble
- **WHEN** notes move from `E2` up to `E5` over several seconds
- **THEN** `auto_frame` converges (within 0.5 semitone after 1 s of simulated frames at dt = 1/60) so both the old and new active notes stay inside the range, and the span never drops below 24 semitones

#### Scenario: Manual scroll override
- **WHEN** the user scrolls the wheel over the timeline
- **THEN** auto-framing stops, the range shifts and stays within A0–C8, and a double-click restores auto-framing

### Requirement: Hover Inspection and Robust Rendering
Hovering a block SHALL show a tooltip with label, start/end relative to now, duration in ms, signed average cents and confidence percent; `show()` SHALL NOT panic for empty events, NaN/inf times, `end_sec < start_sec`, out-of-range MIDI, `window_sec <= 0`, zero-size rects or 100 000 events.

#### Scenario: Hit testing
- **WHEN** the pointer is inside the rectangle of the second of three overlapping-in-time but different-pitch events
- **THEN** `hit_test` returns that event's index, and `None` over empty space

#### Scenario: Hostile snapshot
- **WHEN** a headless `egui::Context::run` renders a snapshot with NaN times and 100 000 events
- **THEN** it completes without panic in under 100 ms (release) and paints at most the visible events
