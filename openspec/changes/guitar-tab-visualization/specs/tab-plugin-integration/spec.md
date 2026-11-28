## ADDED Requirements

### Requirement: Persistent Host Parameters for Tab State

`NotefyParams` SHALL expose two new persisted DAW parameters while preserving all 9 existing parameter IDs, names, defaults, and ranges unchanged:
- `show_tab`: `BoolParam`, parameter ID `"show_tab"`, display name `"Show Guitar Tab"`, default `false`.
- `tab_variant`: `IntParam`, parameter ID `"tab_variant"`, display name `"Tab Variation"`, linear range `1..=3`, default `1`.

#### Scenario: Parameter count, IDs, defaults, and ranges are stable
- **WHEN** `NotefyParams::default()` is inspected via `param_map()`
- **THEN** it contains exactly `11` parameters, `"show_tab"` has default `0.0` (`false`), `"tab_variant"` has default `1.0` and range `1.0..=3.0`, and all 9 pre-existing parameters retain their exact IDs, names, units, defaults, and ranges

#### Scenario: Tab parameters round-trip through normalized and string APIs
- **WHEN** `"show_tab"` (`0.0`, `1.0`) and `"tab_variant"` (`1.0`, `2.0`, `3.0`) are converted through `ParamPtr::preview_normalized`, `preview_plain`, `normalized_value_to_string`, and `string_to_normalized_value`
- **THEN** every value round-trips within `1e-4`

---

### Requirement: Settings Drawer and Editor Action Wiring

`settings::show` SHALL add a `"Show Guitar Tab"` checkbox bound to `params.show_tab`. Each frame, `editor.rs` SHALL sync `params.show_tab` and `params.tab_variant` (`1..=3` mapped to `0..3`) into `NotefyUi`, and apply `UiActions::toggle_tab` and `UiActions::select_tab_variant` (clamped to `1..=3`) back via `ParamSetter`.

#### Scenario: Out-of-range variant action is clamped safely
- **WHEN** `editor.rs` receives `UiActions::select_tab_variant == Some(99)`
- **THEN** `params.tab_variant` is clamped to `3` without panicking

#### Scenario: Real-time audio thread remains isolated from tab state
- **WHEN** `show_tab` or `tab_variant` changes during audio processing
- **THEN** `process()` performs zero heap allocations, zero locks, and zero tab computations
