# Spec Delta

## Purpose

Adds a collapsible Piano Roll header below the time ruler, matching Guitar Tab and Settings, so users can hide the piano-roll grid while keeping the ruler, Play/Stop control, and horizontal scrollbar accessible, and let Guitar Tab reclaim the freed vertical space.

## ADDED Requirements

### Requirement: Piano Roll panel collapses via a header matching Guitar Tab and Settings
The UI SHALL render the time ruler (`22.0 px`) as the topmost timeline strip, then a `24.0 px` `"Piano Roll"` header bar (`PIANO_HEADER_HEIGHT = 24.0`, plus a `1.0 px` separator line) directly below it and above the piano-roll grid, containing an egui `CollapsingHeader` labeled `"Piano Roll"`. Clicking the header SHALL emit a one-frame `toggle_piano` action that flips the persisted host boolean parameter with ID `"show_piano"` (display name `"Show Piano Roll"`, default `true`). Hovering the header SHALL set `CursorIcon::PointingHand`.

#### Scenario: Piano Roll defaults to expanded
- **WHEN** the plugin is instantiated with default parameters
- **THEN** `"show_piano"` is `true` and the `"Piano Roll"` header and the pitch gutter + note-grid canvas render with positive height

#### Scenario: Clicking Piano Roll header collapses the piano grid
- **WHEN** `"show_piano"` is `true` and the user clicks the `"Piano Roll"` collapsing header
- **THEN** `toggle_piano` is emitted for 1 frame, the host flips `"show_piano"` to `false`, and on the next frame the piano-roll note canvas is not painted (`height == 0.0 px`)

#### Scenario: Collapsing header remains clickable when collapsed
- **WHEN** `"show_piano"` is `false` and the user clicks the `"Piano Roll"` header again
- **THEN** `toggle_piano` is emitted for 1 frame and the host restores `"show_piano"` to `true`

### Requirement: Time ruler and horizontal scrollbar remain visible when Piano Roll is collapsed
The time ruler (`height == 22.0 px`, including the `|<` and Play/Stop icon buttons and clickable/draggable seek bar) and the `"Piano Roll"` header SHALL remain visible when `"show_piano"` is `false`, with the ruler above the header. The horizontal scrollbar (`height == 12.0 px`) SHALL remain visible and pinned to the bottom of the window, below the Guitar Tab panel, in both expanded and collapsed states, so playback, seeking, and horizontal scrolling continue to work for either note view.

#### Scenario: Ruler and scrollbar stay interactive while Piano Roll is collapsed
- **WHEN** `"show_piano"` is `false` and `"show_tab"` is `true` in a 900×520 viewport with notes spanning 20 s
- **THEN** the time ruler (`height == 22.0 px`), the Play/Stop icon button, and the horizontal scrollbar (`height == 12.0 px`) render with positive bounds, the ruler is above the `"Piano Roll"` header, and clicking the ruler emits `seek_to_sec`

#### Scenario: Horizontal scrollbar sits below the Guitar Tab panel
- **WHEN** the UI renders in a 900×520 viewport with the scrollbar visible
- **THEN** `scrollbar.top() >= GuitarTab.bottom() - 0.5 px` and `scrollbar.bottom()` meets the window bottom, so the scrollbar never sits between the Piano Roll and Guitar Tab panels

#### Scenario: Degenerate tiny viewport does not panic when Piano Roll is collapsed
- **WHEN** `"show_piano"` is `false` and available height below the HUD is `<= 25.0 px`
- **THEN** layout clamps all heights to `>= 0.0 px` without panics or `NaN` geometry

### Requirement: Expanded Guitar Tab reclaims freed height when Piano Roll is collapsed
When `"show_piano"` is `false` and `"show_tab"` is `true`, the Guitar Tab panel SHALL expand to fill all vertical space between the `"Piano Roll"` header and the bottom scrollbar (not capped at `60%` of available height), and the vertical resize splitter between Piano Roll and Guitar Tab MUST NOT be active. When `"show_piano"` is `true` and `"show_tab"` is `true`, Guitar Tab SHALL retain its existing clamped height (`[48.0 px, body_avail_y * 0.60]`) and vertical drag splitter.

#### Scenario: Guitar Tab fills available height when Piano Roll is collapsed
- **WHEN** `"show_piano"` is `false` and `"show_tab"` is `true` in a 900×520 viewport (Settings closed)
- **THEN** the Guitar Tab panel height exceeds `60%` of the post-HUD area and equals the remaining vertical space between the `"Piano Roll"` header and the bottom scrollbar (within `<= 1.0 px`)

#### Scenario: Both Piano Roll and Guitar Tab collapsed leaves only headers, ruler, and scrollbar
- **WHEN** `"show_piano"` is `false` and `"show_tab"` is `false` in a 900×520 viewport
- **THEN** the time ruler (`22.0 px`), the `"Piano Roll"` header (`24.0 px` plus separator), the `"Guitar Tab"` header (`25.0 px` including separator), and the bottom horizontal scrollbar (`12.0 px`) all render cleanly with zero overlap
