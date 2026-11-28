# Proposal: Top Bar & Panel Layout (`ui-topbar-and-panel-layout`)

## Why
The top menu bar currently has only a single separator between `Follow Host` and `Auto-Focus`, none of its buttons change the cursor to a pointing hand on hover, and the Guitar Tab panel has a fixed height with a 6 px margin separating it from the Settings panel below. Consistent button dividers, hover cursors, a collapsible panel header, and an edge-to-edge panel stack improve visual separation and workspace flexibility.

## What Changes
- Insert `ui.separator()` between every top-bar button in `draw_menu_bar`: `File | Follow Host | Auto-Focus | Clear | #/b`.
- Show `egui::CursorIcon::PointingHand` on hover for all top-bar buttons (`File`, `Follow Host`, `Auto-Focus`, `Clear`, `#`/`b`) and `File` submenu items (`Open Audio...`, `Export MIDI...`, `Copy MIDI` when enabled).
- Remove the top-bar `Tab` button; the Guitar Tab panel gets its own collapsing header bar.
- Make the Guitar Tab panel collapsible: a `24.0` px header bar (collapse arrow + `Guitar Tab` label) is always visible below the timeline and toggles the host-owned `show_tab` param; when expanded the panel is vertically resizable by dragging its top border splitter (`CursorIcon::ResizeVertical` on hover), persisting `tab_height: f32` in `NotefyViewState` (default `theme::TAB_PANEL_HEIGHT = 148.0`, clamped to `[theme::TAB_MIN_PANEL_HEIGHT, avail_y * theme::TAB_MAX_HEIGHT_FRAC]`, with `TAB_MAX_HEIGHT_FRAC` updated from `0.45` to `0.60`).
- Remove the `6.0` px bottom margin (`theme::TAB_BOTTOM_MARGIN`) so the Guitar Tab panel sits flush above the Settings panel.

## Capabilities

### New Capabilities
- `topbar-and-panel-layout`: Top-bar button dividers, pointing-hand hover cursors for top-bar/menu buttons, collapsible Guitar Tab panel with an expanded-state splitter, and a flush zero-margin panel stack.

### Modified Capabilities
- None (no existing spec under `openspec/specs/`).

## Dependencies & Ownership
- **Dependencies**: None — can be implemented in parallel with `ui-settings-panel-ux` and `ui-guitar-tab-ux`.
- **Owned files**:
  - `crates/notefy-ui/src/lib.rs`
  - `crates/notefy-ui/src/tab.rs`
  - `crates/notefy-ui/src/theme.rs`
  - `crates/notefy-ui/src/tests.rs`
- **Out of scope**:
  - Settings panel controls and resizing (owned by `ui-settings-panel-ux`).
  - Guitar tab internal rendering, tooltips, note duration bars, and timeline gestures (owned by `ui-guitar-tab-ux`).

## Impact
- `crates/notefy-ui`: `draw_menu_bar`, `MenuRects`, `NotefyViewState`, `NotefyUi::show`, `tab::show`, `theme` constants, and layout/menu tests in `tests.rs`.
- No changes to `notefy-dsp` or `notefy-plugin` (the existing `toggle_tab` action and `show_tab` param wiring are reused).
