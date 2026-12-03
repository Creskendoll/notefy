# Spec Delta

## Purpose

Places a compact Play/Stop icon button on the topmost time-ruler strip, next to the reset-to-start button and above the `"Piano Roll"` header, replacing the top menu bar Play/Stop text button.

## ADDED Requirements

### Requirement: Play/Stop icon button sits in the ruler gutter corner above the Piano Roll header
The top menu bar SHALL NOT render a `Play` or `Stop` button. Instead, the `56.0 × 22.0 px` time-ruler gutter corner (the topmost timeline strip, above the `"Piano Roll"` collapsing header) SHALL render two side-by-side `24.0 × max(ruler_h - 6.0, 12.0) px` icon buttons (`3.0 px` outer pad, `2.0 px` gap): reset-to-start (`|<`) on the left and Play/Stop (`▶` stopped, `■` playing) on the right.

#### Scenario: Play icon renders next to reset-to-start above the Piano Roll header
- **WHEN** the UI renders with at least 1 note event and `is_playing == false` in a 900×520 viewport
- **THEN** the Play button rect lies inside the `56.0 × 22.0 px` ruler gutter corner, to the right of the `|<` button rect with non-overlapping bounds, the ruler bottom is above the `"Piano Roll"` header top, displays the `▶` icon, and clicking it emits `toggle_playback == true`

#### Scenario: Stop icon renders while timeline playback is active
- **WHEN** the UI renders with `is_playing == true` and at least 1 note event
- **THEN** the ruler-corner button displays the `■` icon and hovering it sets the pointing-hand cursor

#### Scenario: Play button is disabled when the board has no notes
- **WHEN** the UI renders with 0 note events
- **THEN** the ruler-corner Play button is disabled, clicking it does not emit `toggle_playback`, and hovering it does not set the pointing-hand cursor

### Requirement: Widened gutter aligns ruler, piano roll, and guitar tab
The shared gutter width constant (`GUTTER_WIDTH`) SHALL be `56.0 px` so the time-ruler left corner, Piano Roll pitch-axis gutter, horizontal scrollbar left margin, and Guitar Tab string-label gutter share identical horizontal bounds (`x = panel.left()..panel.left() + 56.0`).

#### Scenario: Piano Roll and Guitar Tab canvases share the same left edge
- **WHEN** both Piano Roll and Guitar Tab are expanded in a 900×520 viewport
- **THEN** the Piano Roll note canvas left edge and the Guitar Tab staff canvas left edge are both offset by exactly `56.0 px` from the panel left edge (tolerance `<= 0.5 px`)

#### Scenario: Narrow viewport below minimum width degrades gracefully
- **WHEN** the timeline renders in a degenerate viewport of width `<= 56.0 px`
- **THEN** rendering completes without panics or `NaN` geometry
