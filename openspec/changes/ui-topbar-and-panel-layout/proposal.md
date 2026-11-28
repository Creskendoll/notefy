# Proposal: Top Bar & Panel Layout (`ui-topbar-and-panel-layout`)

## Why
The top menu bar currently has only a single separator between `Follow Host` and `Auto-Focus`, none of its buttons change the cursor to a pointing hand on hover, and the Guitar Tab panel has a fixed height with zero margin separating it from the Settings panel below. Adding consistent button dividers, hover cursors, a draggable top-border splitter for the Guitar Tab panel, and a 6 px bottom margin improves visual separation and workspace flexibility.

## What Changes
- Insert `ui.separator()` between every top-bar button in `draw_menu_bar`: `File | Follow Host | Auto-Focus | Tab | Clear | #/b`.
- Show `egui::CursorIcon::PointingHand` on hover for all top-bar buttons (`File`, `Follow Host`, `Auto-Focus`, `Tab`, `Clear`, `#`/`b`) and `File` submenu items (`Open Audio...`, `Export MIDI...`, `Copy MIDI` when enabled).
- Make the Guitar Tab panel vertically resizable by dragging its top border splitter handle (`CursorIcon::ResizeVertical` on hover), persisting `tab_height: f32` in `NotefyViewState` (default `theme::TAB_PANEL_HEIGHT = 148.0`, clamped to `[theme::TAB_MIN_PANEL_HEIGHT, avail_y * theme::TAB_MAX_HEIGHT_FRAC]`, with `TAB_MAX_HEIGHT_FRAC` updated from `0.45` to `0.60`).
- Reserve a `6.0` px bottom margin (`theme::TAB_BOTTOM_MARGIN`) below the Guitar Tab panel whenever `show_tab` is active so there is visible breathing room above the Settings panel.

## Capabilities

### New Capabilities
- `topbar-and-panel-layout`: Top-bar button dividers, pointing-hand hover cursors for top-bar/menu buttons, resizable Guitar Tab panel splitter, and bottom margin above Settings when the tab panel is visible.

### Modified Capabilities
- None (no existing spec under `openspec/specs/`).

## Dependencies & Ownership
- **Dependencies**: None — can be implemented in parallel with `ui-settings-panel-ux` and `ui-guitar-tab-ux`.
- **Owned files**:
  - `crates/notefy-ui/src/lib.rs`
  - `crates/notefy-ui/src/theme.rs`
  - `crates/notefy-ui/src/tests.rs`
- **Out of scope**:
  - Settings panel controls and resizing (owned by `ui-settings-panel-ux`).
  - Guitar tab internal rendering, tooltips, note duration bars, and timeline gestures (owned by `ui-guitar-tab-ux`).

## Impact
- `crates/notefy-ui`: `draw_menu_bar`, `NotefyViewState`, `NotefyUi::show`, `theme` constants, and layout/menu tests in `tests.rs`.
- No changes to `notefy-dsp` or `notefy-plugin`.
