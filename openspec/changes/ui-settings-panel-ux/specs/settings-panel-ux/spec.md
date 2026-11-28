# Settings Panel UX

## ADDED Requirements

### Requirement: Remove redundant Show Guitar Tab control
The Settings panel SHALL NOT render a `"Show Guitar Tab"` label or checkbox row. `NotefyParams::show_tab` SHALL remain in the plugin parameter schema so DAW automation and the top-bar `Tab` button continue to toggle tablature visibility.

#### Scenario: Settings grid omits Show Guitar Tab
- **WHEN** the Settings drawer is expanded
- **THEN** the settings grid SHALL NOT contain any widget or label titled `"Show Guitar Tab"`
- **AND** toggling the top-bar `Tab` button SHALL still update `NotefyParams::show_tab`

#### Scenario: Host automation of show_tab still works
- **WHEN** the DAW host sets the `show_tab` parameter to `true`
- **THEN** `NotefyUi::show_tab()` SHALL reflect `true` on the next editor frame

### Requirement: Disable Silence Auto-Stop when Follow Host is active
The `"Silence Auto-Stop"` label and its `ParamSlider` in the Settings panel SHALL be disabled (non-interactive and visually dimmed via `ui.add_enabled_ui(false, ...)`) whenever `params.sync_transport.value()` (`Follow Host`) is `true`.

#### Scenario: Follow Host active disables Silence Auto-Stop
- **WHEN** `params.sync_transport.value()` is `true` and the Settings drawer is expanded
- **THEN** the `"Silence Auto-Stop"` label and `ParamSlider` SHALL be rendered inside an `enabled = false` UI scope
- **AND** pointer clicks or drags on the `"Silence Auto-Stop"` slider SHALL NOT change `params.silence_stop_sec`

#### Scenario: Follow Host inactive enables Silence Auto-Stop
- **WHEN** `params.sync_transport.value()` is `false` and the Settings drawer is expanded
- **THEN** the `"Silence Auto-Stop"` label and `ParamSlider` SHALL be enabled and interactive

### Requirement: Pointing-hand cursor on Settings clickable controls
Hovering the Settings collapsing header or any Settings checkbox (`Show Confidence Meter`) SHALL set the egui cursor icon to `egui::CursorIcon::PointingHand`.

#### Scenario: Hovering Show Confidence Meter checkbox
- **WHEN** the pointer hovers over the `Show Confidence Meter` checkbox while Settings is expanded
- **THEN** `ui.ctx()` cursor icon SHALL be set to `egui::CursorIcon::PointingHand`

#### Scenario: Hovering Settings collapsing header
- **WHEN** the pointer hovers over the `"Settings"` collapsing header
- **THEN** `ui.ctx()` cursor icon SHALL be set to `egui::CursorIcon::PointingHand`

#### Scenario: Pointer away from Settings controls
- **WHEN** the pointer is not hovering the Settings header or checkboxes
- **THEN** the Settings panel SHALL NOT override the cursor icon to `PointingHand`

### Requirement: Resizable Settings panel when expanded
The bottom Settings panel (`egui::TopBottomPanel::bottom("notefy_settings")`) SHALL be vertically resizable by dragging its top border only when the Settings drawer is expanded. Its contents SHALL be wrapped in `egui::ScrollArea::vertical()` so shrinking the panel below the grid's natural height (`~220` px) remains usable without clipping. When collapsed, resizing SHALL be disabled and the panel height SHALL collapse to the header height (`<= 32` px).

#### Scenario: Expanded Settings panel is resizable within bounds
- **WHEN** the Settings drawer is expanded inside a window of height `H >= 300` px
- **THEN** `TopBottomPanel::bottom("notefy_settings")` SHALL enable `.resizable(true)` with `.min_height(80.0)` and `.max_height((H * 0.60).max(80.0))`
- **AND** dragging the top border SHALL resize the Settings panel height within `[80.0, (H * 0.60).max(80.0)]`

#### Scenario: Collapsed Settings panel locks to header height
- **WHEN** the Settings drawer is collapsed
- **THEN** `TopBottomPanel::bottom("notefy_settings")` SHALL set `.resizable(false)`
- **AND** the panel height SHALL not exceed `32.0` px

#### Scenario: Narrow or minimum window height edge case
- **WHEN** the editor window is at its minimum height (`300.0` px) and Settings is expanded
- **THEN** `.max_height` (`180.0` px) SHALL remain `>= .min_height` (`80.0` px) and the vertical `ScrollArea` SHALL allow scrolling to all Settings rows

### Requirement: FL Studio Misc categorisation
The plugin SHALL declare `Vst3SubCategory::Fx`, `Vst3SubCategory::Tools` (before `Analyzer`) and `ClapFeature::Utility` so FL Studio lists it under `Misc` (its utility/tuner bucket).

#### Scenario: Categories map to Misc
- **WHEN** FL Studio scans the VST3 (`Fx|Tools|Analyzer`) or CLAP (`audio-effect`, `analyzer`, `utility`) build
- **THEN** the plugin SHALL appear under `Misc` and remain selectable as an insert effect (not `Analyzer`-only)
