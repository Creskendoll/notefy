# Top Bar & Panel Layout

## ADDED Requirements

### Requirement: Dividers between every top-bar button
`draw_menu_bar` SHALL place a vertical `ui.separator()` between every adjacent top-bar button in the order: `File` | `Follow Host` | `Auto-Focus` | `Clear` | `#`/`b`.

#### Scenario: Separators present between all five top-bar buttons
- **WHEN** the top menu bar is rendered at width `>= 480.0` px
- **THEN** there SHALL be a horizontal gap containing a `ui.separator()` between `File` and `Follow Host`, `Follow Host` and `Auto-Focus`, `Auto-Focus` and `Clear`, and `Clear` and `#`/`b` (`4` separators total)

#### Scenario: Narrow width clipping edge case
- **WHEN** the window is at minimum width (`480.0` px)
- **THEN** all five buttons and four separators SHALL remain within the menu bar height (`24.0` px) without wrapping onto a second line

### Requirement: Pointing-hand cursor on top-bar buttons and menu items
Hovering any top-bar button (`File`, `Follow Host`, `Auto-Focus`, `Clear`, `#`/`b`) or any enabled `File` submenu item (`Open Audio...`, `Export MIDI...`, `Copy MIDI`) SHALL set the cursor icon to `egui::CursorIcon::PointingHand`.

#### Scenario: Hovering top-bar button sets PointingHand
- **WHEN** the pointer hovers over any of `File`, `Follow Host`, `Auto-Focus`, `Clear`, or `#`/`b`
- **THEN** `ui.ctx()` cursor icon SHALL be `egui::CursorIcon::PointingHand`

#### Scenario: Hovering disabled Export/Copy MIDI does not set PointingHand
- **WHEN** `snapshot.events` is empty, the `File` menu is open, and the pointer hovers over disabled `Export MIDI...` or `Copy MIDI`
- **THEN** the cursor icon SHALL NOT be set to `egui::CursorIcon::PointingHand`

### Requirement: Collapsible Guitar Tab panel
`NotefyUi::show` SHALL always reserve a Guitar Tab header bar of `theme::TAB_HEADER_HEIGHT` (`24.0` px) plus the `1.0` px top border below the timeline, so the panel can be expanded even though the top bar has no `Tab` button. The bar SHALL render an `egui::CollapsingHeader` labelled `Guitar Tab` — the same widget, icon and label style as the Settings panel — and SHALL set `CursorIcon::PointingHand` while its header row is hovered. Clicking the header SHALL emit the one-frame `UiActions::toggle_tab` pulse, and the host flips `show_tab`. When `show_tab` is `false` the panel SHALL be collapsed to the header bar only: no staff, no tab variant buttons, no splitter. When `show_tab` is `true` the panel SHALL show the header and the tablature staff, with the `1`/`2`/`3` variant buttons and the omitted-note badge right-aligned in the header bar beside the collapsing header.

#### Scenario: Collapsed by default shows only the header bar
- **WHEN** `show_tab` is `false`
- **THEN** the Guitar Tab area SHALL be `theme::TAB_HEADER_HEIGHT + 1.0` px tall, flush with the bottom of `NotefyUi`, and SHALL contain no tab badges, variant buttons, or splitter

#### Scenario: Header matches the Settings collapsing header style
- **WHEN** the Guitar Tab header bar is rendered
- **THEN** it SHALL use `egui::CollapsingHeader::new("Guitar Tab")` (content-sized row, default collapsing icon) and the cursor SHALL be `egui::CursorIcon::PointingHand` while the header row is hovered

#### Scenario: Header click toggles the panel
- **WHEN** the user clicks the collapsing header while the panel is collapsed
- **THEN** `UiActions::toggle_tab` SHALL be `true` for exactly that frame and `NotefyUi` SHALL NOT change `show_tab` itself (the host owns it)

#### Scenario: Variant buttons share one line with a gap before the omitted label
- **WHEN** the panel is expanded and the arrangement has variants (and omitted notes)
- **THEN** every variant button rect SHALL share the same `top()` and `center().y` on the same centre line as the collapsing header, and the `N omitted` label SHALL keep at least `8.0` px of horizontal space from the right-most variant button

#### Scenario: No Tab button in the top bar
- **WHEN** the top menu bar is rendered
- **THEN** it SHALL contain `File`, `Follow Host`, `Auto-Focus`, `Clear`, and `#`/`b` only, with no `Tab` toggle

### Requirement: Resizable Guitar Tab panel when expanded
When `state.show_tab` is `true` and the panel is taller than its header bar, the Guitar Tab panel SHALL be vertically resizable by dragging its top border splitter handle (`6.0` px hit strip centered on the top border), showing `egui::CursorIcon::ResizeVertical` on hover. Its height SHALL be clamped to `[theme::TAB_MIN_PANEL_HEIGHT, avail_y * theme::TAB_MAX_HEIGHT_FRAC]` where `TAB_MIN_PANEL_HEIGHT = 48.0` and `TAB_MAX_HEIGHT_FRAC = 0.60`. While collapsed the splitter SHALL NOT be interactive.

#### Scenario: Dragging tab panel top border resizes height
- **WHEN** `show_tab` is `true` and the user drags the top-border splitter upward by `40.0` px within a `600.0` px tall area
- **THEN** `state.tab_height` SHALL increase by `40.0` px (clamped to `<= 360.0` px) and the timeline height SHALL decrease correspondingly

#### Scenario: Clamping at minimum and maximum bounds
- **WHEN** the user drags the splitter past the top or bottom limit
- **THEN** the tab panel height SHALL clamp to `[48.0, avail_y * 0.60]` without becoming negative or overlapping the HUD

#### Scenario: Too little vertical space collapses the body
- **WHEN** the available height leaves no room for the `48.0` px minimum body (`avail_y * 0.60 < 48.0`)
- **THEN** only the header bar SHALL be shown and the timeline SHALL receive the remaining height

### Requirement: Panels sit flush with no vertical margin
The Guitar Tab panel SHALL sit flush against the bottom of `NotefyUi`'s allocated area, directly above the Settings panel, with no vertical margin, in both the collapsed and expanded states. The MIDI timeline's bottom scrollbar strip SHALL end exactly where the Guitar Tab panel starts, leaving no empty strip between the two panels.

#### Scenario: Zero gap below the Guitar Tab panel
- **WHEN** the panel is collapsed or expanded
- **THEN** `tab_rect.bottom()` SHALL equal the bottom edge of `NotefyUi`'s allocated area (`0.0` px margin) and `timeline_rect.bottom()` SHALL equal `tab_rect.top()`

#### Scenario: MIDI scrollbar touches the Guitar Tab panel
- **WHEN** the timeline is rendered above the Guitar Tab panel
- **THEN** the bottom scrollbar rect SHALL end at `tab_rect.top()` (no blank strip between the MIDI panel and the tab panel)
