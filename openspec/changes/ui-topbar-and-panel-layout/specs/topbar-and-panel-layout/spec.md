# Top Bar & Panel Layout

## ADDED Requirements

### Requirement: Dividers between every top-bar button
`draw_menu_bar` SHALL place a vertical `ui.separator()` between every adjacent top-bar button in the order: `File` | `Follow Host` | `Auto-Focus` | `Tab` | `Clear` | `#`/`b`.

#### Scenario: Separators present between all six top-bar buttons
- **WHEN** the top menu bar is rendered at width `>= 480.0` px
- **THEN** there SHALL be a horizontal gap containing a `ui.separator()` between `File` and `Follow Host`, `Follow Host` and `Auto-Focus`, `Auto-Focus` and `Tab`, `Tab` and `Clear`, and `Clear` and `#`/`b` (`5` separators total)

#### Scenario: Narrow width clipping edge case
- **WHEN** the window is at minimum width (`480.0` px)
- **THEN** all six buttons and five separators SHALL remain within the menu bar height (`24.0` px) without wrapping onto a second line

### Requirement: Pointing-hand cursor on top-bar buttons and menu items
Hovering any top-bar button (`File`, `Follow Host`, `Auto-Focus`, `Tab`, `Clear`, `#`/`b`) or any enabled `File` submenu item (`Open Audio...`, `Export MIDI...`, `Copy MIDI`) SHALL set the cursor icon to `egui::CursorIcon::PointingHand`.

#### Scenario: Hovering top-bar button sets PointingHand
- **WHEN** the pointer hovers over any of `File`, `Follow Host`, `Auto-Focus`, `Tab`, `Clear`, or `#`/`b`
- **THEN** `ui.ctx()` cursor icon SHALL be `egui::CursorIcon::PointingHand`

#### Scenario: Hovering disabled Export/Copy MIDI does not set PointingHand
- **WHEN** `snapshot.events` is empty, the `File` menu is open, and the pointer hovers over disabled `Export MIDI...` or `Copy MIDI`
- **THEN** the cursor icon SHALL NOT be set to `egui::CursorIcon::PointingHand`

### Requirement: Resizable Guitar Tab panel
When `state.show_tab` is `true`, the Guitar Tab panel SHALL be vertically resizable by dragging its top border splitter handle (`6.0` px hit strip centered on the top border), showing `egui::CursorIcon::ResizeVertical` on hover. Its height SHALL be clamped to `[theme::TAB_MIN_PANEL_HEIGHT, avail_y * theme::TAB_MAX_HEIGHT_FRAC]` where `TAB_MIN_PANEL_HEIGHT = 48.0` and `TAB_MAX_HEIGHT_FRAC = 0.60`.

#### Scenario: Dragging tab panel top border resizes height
- **WHEN** `show_tab` is `true` and the user drags the top-border splitter upward by `40.0` px within a `600.0` px tall area
- **THEN** `state.tab_height` SHALL increase by `40.0` px (clamped to `<= 360.0` px) and the timeline height SHALL decrease correspondingly

#### Scenario: Clamping at minimum and maximum bounds
- **WHEN** the user drags the splitter past the top or bottom limit
- **THEN** the tab panel height SHALL clamp to `[48.0, avail_y * 0.60]` without becoming negative or overlapping the HUD

#### Scenario: Too little vertical space hides tab panel cleanly
- **WHEN** `avail_y * 0.60 < 48.0` (`avail_y < 80.0` px)
- **THEN** the effective tab panel height SHALL be `0.0` px and the timeline SHALL receive the remaining height

### Requirement: Margin between Guitar Tab panel and Settings panel
When `state.show_tab` is `true` and the effective tab panel height is `> 0.0`, `NotefyUi::show` SHALL reserve `theme::TAB_BOTTOM_MARGIN` (`6.0` px) of empty vertical space below `tab_rect` so the Guitar Tab panel has visible separation from the Settings panel below. When `state.show_tab` is `false`, no extra bottom margin SHALL be added.

#### Scenario: 6 px gap below Guitar Tab panel when shown
- **WHEN** `show_tab` is `true` and `tab_h > 0.0`
- **THEN** `tab_rect.bottom()` SHALL be `6.0` px above the bottom edge of `NotefyUi`'s allocated area

#### Scenario: No extra bottom margin when Guitar Tab is hidden
- **WHEN** `show_tab` is `false`
- **THEN** `timeline_rect.bottom()` SHALL extend to the bottom edge of `NotefyUi`'s allocated area (`0.0` px margin)
