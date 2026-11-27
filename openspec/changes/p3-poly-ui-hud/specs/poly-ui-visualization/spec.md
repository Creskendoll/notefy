# Spec: poly-ui-visualization

## ADDED Requirements

### Requirement: Multi-note live HUD display
When `VisualizerSnapshot.active_notes` contains 2 or more `NoteInfo` entries, the HUD MUST display all active note labels (ordered by MIDI pitch ascending) alongside the primary note's tuning/cents readout without clipping or overflowing the 900x520 default window.

#### Scenario: Render three-note chord in HUD
- **WHEN** `NotefyUi::show` renders a snapshot with `active_notes` = `[C4, E4, G4]`
- **THEN** the HUD displays `"C4"`, `"E4"`, and `"G4"` labels and renders without panicking

#### Scenario: Single-note fallback preserves monophonic HUD
- **WHEN** `active_notes` has 0 or 1 entries
- **THEN** the HUD renders identically to the monophonic layout using `active_note`

### Requirement: Timeline end-time calculation with concurrent active events
`timeline::max_event_end` MUST return the maximum end time across all events in `events`, treating every `is_active == true` event as ending at `render_now`.

#### Scenario: Earlier active event outlives later completed event
- **WHEN** `events` contains `[NoteEvent { start_sec: 0.0, end_sec: 1.0, is_active: true }, NoteEvent { start_sec: 0.5, end_sec: 0.8, is_active: false }]` and `render_now = 2.5`
- **THEN** `max_event_end(events, 2.5)` returns `2.5` (not `0.8`)

### Requirement: Timeline visibility retains overlapping sustained notes
`timeline::visible_events` MUST include any event whose `[start_sec, end_sec]` (or active span) overlaps `[view_end_sec - view_span_sec, view_end_sec]`, even when shorter completed notes appear after it in the slice.

#### Scenario: Sustained bass note precedes shorter completed melody notes
- **WHEN** `events` contains `[C2 (0.0..=20.0), E4 (1.0..=2.0), G4 (3.0..=4.0)]` and `visible_events(events, 15.0, 5.0)` is called (window `[10.0, 15.0]`)
- **THEN** the returned slice contains C2 (index `0`) rather than skipping it via binary search on non-monotonic `end_sec`
