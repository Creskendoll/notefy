# Proposal: Settings Panel UX (`ui-settings-panel-ux`)

## Why
The collapsible Settings drawer currently exposes a redundant "Show Guitar Tab" toggle (already present as a top-bar button), leaves "Silence Auto-Stop" interactive even when "Follow Host" is active (where it has no effect), lacks a pointing-hand hover cursor on clickable controls, and cannot be resized vertically when expanded. Cleaning up these controls and making the expanded drawer resizable improves clarity and ergonomics in DAW windows of varying heights.

## What Changes
- Remove the `"Show Guitar Tab"` label and checkbox row from the Settings panel (`settings::show`), while keeping `NotefyParams::show_tab` for DAW automation and the top-bar `Tab` button.
- Disable the `"Silence Auto-Stop"` row (label and `ParamSlider`) whenever `params.sync_transport.value()` (`Follow Host`) is `true`.
- Show `egui::CursorIcon::PointingHand` on hover for the Settings collapsing header and checkboxes (`Show Confidence Meter`).
- Make `egui::TopBottomPanel::bottom("notefy_settings")` resizable via dragging its top border only when the Settings drawer is expanded, wrapping its contents in `egui::ScrollArea::vertical()` and clamping height; when collapsed, lock height to the header bar.
- Categorise the plugin as `Fx|Tools|Analyzer` (VST3) and `audio-effect|analyzer|utility` (CLAP) so FL Studio lists it under `Misc` (its `Tools`/utility bucket for tuners like Tuner/Edison); bare `Analyzer` is not selectable as insert and alone misses `Misc`.

## Capabilities

### New Capabilities
- `settings-panel-ux`: Conditional disabling of `"Silence Auto-Stop"` under `Follow Host`, removal of redundant `"Show Guitar Tab"` setting, hover cursor feedback on Settings controls, vertical resizing of the expanded Settings drawer, and FL Studio `Misc` plugin categorisation.

### Modified Capabilities
- None (no existing spec under `openspec/specs/`).

## Dependencies & Ownership
- **Dependencies**: None — can be implemented in parallel with `ui-topbar-and-panel-layout` and `ui-guitar-tab-ux`.
- **Owned files**:
  - `crates/notefy-plugin/src/settings.rs`
  - `crates/notefy-plugin/src/editor.rs`
  - `crates/notefy-plugin/src/lib.rs` (plugin categories for FL Studio `Misc`)
- **Out of scope**:
  - Top menu bar dividers and hover cursors (owned by `ui-topbar-and-panel-layout`).
  - Guitar tab panel resizing, margin, and gestures (owned by `ui-topbar-and-panel-layout` and `ui-guitar-tab-ux`).
  - Removing `show_tab` from `NotefyParams` (kept for host automation and top-bar `Tab` button).

## Impact
- `crates/notefy-plugin`: `settings::show` signature/return (returns whether header is open or manages panel state via egui memory) and `editor.rs` `TopBottomPanel::bottom("notefy_settings")` configuration.
- No changes to `notefy-dsp`, `notefy-ui`, or real-time audio `process()`.
