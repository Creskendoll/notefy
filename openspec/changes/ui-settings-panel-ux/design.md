# Design: Settings Panel UX (`ui-settings-panel-ux`)

## Overview
All behavior changes are confined to `crates/notefy-plugin/src/settings.rs` and `crates/notefy-plugin/src/editor.rs`, plus plugin categorisation in `crates/notefy-plugin/src/lib.rs`. No new parameters or DSP changes are introduced.

## Decisions

### 1. Remove `"Show Guitar Tab"` from `settings::show`
- Delete the `"Show Guitar Tab"` `ui.label(...)` + `ui.checkbox(...)` + `ui.end_row()` block in `crates/notefy-plugin/src/settings.rs`.
- Keep `NotefyParams::show_tab` in `crates/notefy-plugin/src/params.rs` untouched so DAW automation and the top-bar `Tab` button in `editor.rs` continue to function identically.

### 2. Disable `"Silence Auto-Stop"` when `Follow Host` is active
- In `settings::show`, read `let follow_host = params.sync_transport.value();`.
- Wrap the `"Silence Auto-Stop"` row in `ui.add_enabled_ui(!follow_host, |ui| { ... })` (inside the `egui::Grid` cell pair, or two separate `ui.add_enabled_ui(!follow_host, ...)` calls for the label cell and slider cell so `egui::Grid` column alignment is preserved!).
  - Specifically, using `ui.add_enabled_ui(!follow_host, |ui| { ui.label("Silence Auto-Stop").on_hover_text(...); });` and `ui.add_enabled_ui(!follow_host, |ui| { ui.add(ParamSlider::for_param(&params.silence_stop_sec, setter)); });` guarantees `egui::Grid` receives exactly two direct cell closures per row.
  - Also attach `.on_disabled_hover_text("Disabled while Follow Host is active")` on the slider/label so users know why it is dimmed.

### 3. Pointing-hand cursor on Settings header & checkboxes
- Replace `egui::CollapsingHeader::new("Settings").default_open(false).show(ui, ...)` with `let collapsing = egui::CollapsingHeader::new("Settings").default_open(false).show(ui, ...);` and call `if collapsing.header_response.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }`.
- For the `Show Confidence Meter` checkbox, capture `let cb = ui.checkbox(&mut show_confidence, "");` and call `if cb.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }`.

### 4. Resizable Settings panel when expanded
- Define constants in `crates/notefy-plugin/src/settings.rs`:
  - `pub const MIN_EXPANDED_HEIGHT: f32 = 80.0;`
  - `pub const DEFAULT_EXPANDED_HEIGHT: f32 = 220.0;`
  - `pub const MAX_EXPANDED_HEIGHT_FRAC: f32 = 0.60;`
- Track whether the `CollapsingHeader` is open across frames using `egui::Id::new("notefy_settings_open")` in `ui.ctx().data_mut(|d| d.get_temp::<bool>(id).unwrap_or(false))` (and update it from `collapsing.openness > 0.0` or `collapsing.body_returned.is_some()`).
- In `crates/notefy-plugin/src/editor.rs`, configure `egui::TopBottomPanel::bottom("notefy_settings")`:
  - When `is_open` is `true`:
    - `let max_h = (ui.available_height() * settings::MAX_EXPANDED_HEIGHT_FRAC).max(settings::MIN_EXPANDED_HEIGHT);`
    - `.resizable(true).default_height(settings::DEFAULT_EXPANDED_HEIGHT).height_range(settings::MIN_EXPANDED_HEIGHT..=max_h)`
  - When `is_open` is `false`:
    - `.resizable(false)` (egui auto-sizes the panel to the collapsed header height).
- Inside `settings::show`, wrap the `egui::Grid` inside `egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| { ... })` so shrinking the expanded panel below the grid's natural height scrolls cleanly.

### 5. FL Studio `Misc` categorisation
- In `crates/notefy-plugin/src/lib.rs`, set `VST3_SUBCATEGORIES` to `[Fx, Tools, Analyzer]` (joined as `Fx|Tools|Analyzer`) and add `ClapFeature::Utility` to `CLAP_FEATURES`.
- Rationale: FL Studio's `Misc` bucket holds utility/tuner tools (Tuner, Edison, Spectroman); Steinberg maps `Tools` to "Volume, Mixer, Tuner" while bare `Analyzer` alone is documented as not selectable as insert and lands outside `Misc`. `Tools` precedes `Analyzer` so folder-picking hosts prefer `Misc`/`Tools`.
- Unit test `lib::tests::plugin_categories_map_to_fl_studio_misc` asserts both category sets.

## Testing Strategy
- Unit tests in `crates/notefy-plugin/src/settings.rs` using `egui::Context` headless `run`:
  - Verify `"Show Guitar Tab"` is absent from the rendered Settings panel.
  - Verify `"Silence Auto-Stop"` slider is disabled when `sync_transport` is `true` and enabled when `false`.
  - Verify `is_settings_open` state transitions and `TopBottomPanel` height bounds (`[80.0, max_h]`) when expanded vs collapsed (`<= 32.0`).
