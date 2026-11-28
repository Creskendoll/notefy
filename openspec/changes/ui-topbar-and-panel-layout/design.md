# Design: Top Bar & Panel Layout (`ui-topbar-and-panel-layout`)

## Overview
Changes are scoped to `crates/notefy-ui/src/lib.rs`, `crates/notefy-ui/src/tab.rs`,
`crates/notefy-ui/src/theme.rs`, and `crates/notefy-ui/src/tests.rs`.

## Decisions

### 1. Top-bar dividers (`crates/notefy-ui/src/lib.rs`)
- In `draw_menu_bar`, insert `ui.separator();` between every adjacent button:
  `File` | `Follow Host` | `Auto-Focus` | `Clear` | `#`/`b` (`4` separators, no trailing one).
- `item_spacing` is `vec2(4.0, 0.0)` inside `egui::menu::bar` so the four separators fit at `480.0` px.

### 2. Pointing-hand hover cursor (`crates/notefy-ui/src/lib.rs`)
- `fn with_hand_cursor(ui: &egui::Ui, resp: egui::Response) -> egui::Response` sets
  `CursorIcon::PointingHand` only when `resp.enabled() && resp.hovered()`, so disabled
  `Export MIDI...` / `Copy MIDI` keep the default cursor.
- Wraps `file.response`, `open`, `export`, `copy`, `fh`, `auto_focus`, `clear`, and `acc`.

### 3. No top-bar `Tab` button
- The `Tab` toggle is removed from `draw_menu_bar`; `MenuRects.tab` is deleted.
  `UiActions::toggle_tab` survives and is now emitted by the Guitar Tab header arrow.

### 4. Collapsible Guitar Tab panel (`crates/notefy-ui/src/tab.rs`, `crates/notefy-ui/src/lib.rs`)
- `NotefyUi::show` always reserves a header bar below the timeline:
  - collapsed (`show_tab == false`): `TAB_HEADER_HEIGHT + 1.0` px (`24.0` + `1.0` top border);
  - expanded (`show_tab == true`): `clamped_tab_height(state.tab_height, avail.y)`, at least the
    header height.
  - The tab area is clamped to `avail.y` so a tiny window never overflows.
- `tab::show` paints the panel border and header bar first, then treats
  `panel.height() > TAB_HEADER_HEIGHT + 2.0` as "expanded":
  - header row = `egui::CollapsingHeader::new("Guitar Tab").open(Some(expanded))` with a stable
    `id_salt`, i.e. the exact widget/icon/label style of the Settings panel, plus
    `CursorIcon::PointingHand` on header hover. Header clicks set `actions.toggle_tab`.
  - the `1`/`2`/`3` variant buttons and the omitted-note badge are right-aligned in the same
    header bar with explicit rects (no flow layout), so every button shares one exact centre
    line; the badge is painted after a `10.0` px gap from the right-most button.
  - collapsed: returns right after the header, before `tab_cache.update`, so no solver work,
    no staff, no badges and no variant buttons.
- `clamped_tab_height(requested, avail_y)`:
  `max_h = avail_y.max(0.0) * TAB_MAX_HEIGHT_FRAC`; return `0.0` when
  `!avail_y.is_finite()` or `max_h < TAB_MIN_PANEL_HEIGHT`; otherwise
  `requested.clamp(TAB_MIN_PANEL_HEIGHT, max_h)`.
- The top-border `Sense::drag()` splitter (`Id::new("tab_panel_splitter")`) is only registered
  while the panel is expanded (`tab_h > collapsed header height`), so a collapsed bar never shows
  `CursorIcon::ResizeVertical`.

### 5. Panels sit flush
- `TAB_BOTTOM_MARGIN` is removed: the tab area ends at the bottom of `NotefyUi`'s allocated area,
  directly above the plugin's Settings panel, and `timeline_rect.bottom()` equals `tab_rect.top()`.
- The reset-to-start button (`|<`) is rendered at the very end of `timeline::show`: its
  `scope_builder` sits at an out-of-flow rect and egui 0.31 rewinds the layout cursor to that
  rect, which used to leave a blank strip above the tab panel and place the scrollbar over the
  canvas. Rendering it last keeps the scrollbar strip flush against the tab panel.

## Testing Strategy
- In `crates/notefy-ui/src/tests.rs`:
  - Verify `MenuRects` has non-overlapping rects with `> 0.0` gaps between all five top-bar buttons.
  - Verify hovering top-bar buttons (and enabled menu items) sets `CursorIcon::PointingHand`, and
    disabled menu items do not.
  - Verify the collapsed panel is just the header bar, its `CollapsingHeader` row is content-sized
    with the same row height as Settings, its click emits a one-frame `toggle_tab`, the splitter is
    inert while collapsed, and `set_show_tab(true)` grows the panel.
  - Verify dragging `tab_rect.top()` changes `tab_height` and clamps to
    `[48.0, avail_y * 0.60]`.
  - Verify `tab_rect.bottom()` is flush with the bottom edge when collapsed and expanded.
