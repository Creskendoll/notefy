# Design: Top Bar & Panel Layout (`ui-topbar-and-panel-layout`)

## Overview
Changes are scoped to `crates/notefy-ui/src/lib.rs`, `crates/notefy-ui/src/theme.rs`, and `crates/notefy-ui/src/tests.rs`.

## Decisions

### 1. Top-bar dividers (`crates/notefy-ui/src/lib.rs`)
- In `draw_menu_bar`, insert `ui.separator();` after each button except the last:
  - `File` -> `ui.separator();`
  - `Follow Host` -> `ui.separator();`
  - `Auto-Focus` -> `ui.separator();`
  - `Tab` -> `ui.separator();`
  - `Clear` -> `ui.separator();`
  - `#`/`b` (no trailing separator)
- Tighten `ui.spacing_mut().item_spacing` from `vec2(8.0, 0.0)` to `vec2(4.0, 0.0)` inside `egui::menu::bar` if needed so all 6 buttons + 5 separators fit comfortably at `480.0` px width.

### 2. Pointing-hand hover cursor (`crates/notefy-ui/src/lib.rs`)
- Add a tiny helper `fn with_hand_cursor(ui: &egui::Ui, resp: egui::Response) -> egui::Response` that calls `if resp.hovered() && resp.enabled() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); } resp` (note: `resp.hovered()` in egui is only true when enabled unless `Sense` differs, checking `resp.enabled()` or `ui.is_enabled()` ensures disabled `Export MIDI...` / `Copy MIDI` never show a hand cursor).
- Wrap `file.response`, `open`, `export`, `copy`, `fh`, `auto_focus`, `tab_btn`, `clear`, and `acc` with this helper.

### 3. Resizable Guitar Tab panel + 6 px bottom margin (`crates/notefy-ui/src/theme.rs`, `crates/notefy-ui/src/lib.rs`)
- In `crates/notefy-ui/src/theme.rs`:
  - Update `pub const TAB_MAX_HEIGHT_FRAC: f32 = 0.60;` (was `0.45`).
  - Add `pub const TAB_BOTTOM_MARGIN: f32 = 6.0;`.
  - Add `pub const TAB_SPLITTER_HIT_HEIGHT: f32 = 6.0;`.
- In `NotefyViewState` (`crates/notefy-ui/src/lib.rs`):
  - Add `pub(crate) tab_height: f32,` initialized to `theme::TAB_PANEL_HEIGHT` (`148.0`).
- Replace `tab::panel_height(avail.y)` call in `NotefyUi::show` with a helper `clamped_tab_height(requested: f32, avail_y: f32) -> f32`:
  - Account for `TAB_BOTTOM_MARGIN`: `let max_h = ((avail_y - theme::TAB_BOTTOM_MARGIN).max(0.0)) * theme::TAB_MAX_HEIGHT_FRAC;`
  - If `!avail_y.is_finite() || max_h < theme::TAB_MIN_PANEL_HEIGHT`, return `0.0`.
  - Otherwise return `requested.clamp(theme::TAB_MIN_PANEL_HEIGHT, max_h)`.
- In `NotefyUi::show`:
  - When `self.state.show_tab` is `true`, compute `tab_h = clamped_tab_height(self.state.tab_height, avail.y)`.
  - `bottom_margin = if tab_h > 0.0 { theme::TAB_BOTTOM_MARGIN } else { 0.0 };`
  - `timeline_rect` height is `(avail.y - tab_h - bottom_margin).max(0.0)`.
  - `tab_rect` is `Rect::from_min_size(timeline_rect.left_bottom(), egui::vec2(avail.x, tab_h))`.
  - Allocate a `TAB_SPLITTER_HIT_HEIGHT` (`6.0` px) `Sense::drag()` interaction rect centered on `tab_rect.top()` (`Id::new("tab_panel_splitter")`):
    - If `splitter_resp.hovered() || splitter_resp.dragged()`, set `ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical)`.
    - If `splitter_resp.dragged()`, update `self.state.tab_height = clamped_tab_height(tab_h - splitter_resp.drag_delta().y, avail.y)`.
  - Fill the `bottom_margin` strip below `tab_rect` with `theme::BG` (and a 1 px `theme::GRID` top border if desired, or simply leave `theme::BG` panel fill).

## Testing Strategy
- In `crates/notefy-ui/src/tests.rs`:
  - Verify `MenuRects` has non-overlapping rects with `> 0.0` gaps between all 6 top-bar buttons.
  - Verify hovering top-bar buttons sets `CursorIcon::PointingHand`.
  - Verify dragging `tab_rect.top()` changes `tab_height` and clamps to `[48.0, (avail_y - 6.0) * 0.60]`.
  - Verify `tab_rect.bottom()` leaves `6.0` px margin below the tab panel when `show_tab` is `true` and `0.0` px when `false`.
