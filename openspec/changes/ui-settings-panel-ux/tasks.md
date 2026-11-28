# Tasks: Settings Panel UX (`ui-settings-panel-ux`)

## 1. Settings Drawer Controls (`crates/notefy-plugin/src/settings.rs`)

- [x] 1.1 Remove the `"Show Guitar Tab"` label and checkbox row from `settings::show` while keeping `NotefyParams::show_tab` in `crates/notefy-plugin/src/params.rs` untouched; verify `cargo test -p notefy-plugin params` passes.
- [x] 1.2 Wrap the `"Silence Auto-Stop"` label and `ParamSlider` cells in `ui.add_enabled_ui(!params.sync_transport.value(), ...)` with `.on_disabled_hover_text("Disabled while Follow Host is active")`; add unit test `settings::tests::silence_auto_stop_disabled_when_follow_host_active` and verify `cargo test -p notefy-plugin settings` passes.
- [x] 1.3 Set `egui::CursorIcon::PointingHand` on hover for the `"Settings"` `CollapsingHeader::header_response` and the `Show Confidence Meter` checkbox; add unit test `settings::tests::hovering_settings_controls_sets_pointing_hand` and verify `cargo test -p notefy-plugin settings` passes.

## 2. Resizable Expanded Settings Panel (`crates/notefy-plugin/src/settings.rs`, `crates/notefy-plugin/src/editor.rs`)

- [x] 2.1 Add `MIN_EXPANDED_HEIGHT` (`80.0`), `DEFAULT_EXPANDED_HEIGHT` (`220.0`), `MAX_EXPANDED_HEIGHT_FRAC` (`0.60`), and `is_open(ctx: &egui::Context) -> bool` helper in `crates/notefy-plugin/src/settings.rs`, and wrap the `egui::Grid` in `egui::ScrollArea::vertical().auto_shrink([false, true])`.
- [x] 2.2 In `crates/notefy-plugin/src/editor.rs`, configure `egui::TopBottomPanel::bottom("notefy_settings")` with `.resizable(true).default_height(settings::DEFAULT_EXPANDED_HEIGHT).height_range(settings::MIN_EXPANDED_HEIGHT..=max_h)` when `settings::is_open(ctx)` is `true` and `.resizable(false)` when collapsed; add unit test `settings::tests::expanded_panel_is_resizable_and_collapsed_locks_height` and verify `cargo test -p notefy-plugin` passes.

## 3. Verification & Manual Validation Checkpoint

- [x] 3.1 `[AGENT]` Run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `scripts/check-isolation.ps1`.
- [ ] 3.2 `[USER]` Open standalone or FL Studio VST3: expand Settings, verify `"Show Guitar Tab"` is gone, verify `"Silence Auto-Stop"` is dimmed/disabled when `Follow Host` is on and enabled when off, verify hovering header/checkbox shows finger cursor, and verify dragging the top edge resizes Settings only when expanded.

## 4. FL Studio Category (`crates/notefy-plugin/src/lib.rs`)

- [x] 4.1 Set `VST3_SUBCATEGORIES` to `[Fx, Tools, Analyzer]` and add `ClapFeature::Utility` so the plugin appears under FL Studio `Misc`; add unit test `lib::tests::plugin_categories_map_to_fl_studio_misc` and verify `cargo test -p notefy-plugin` passes.

## Definition of Done

All checkboxes above are ticked and every root `AGENTS.md` check passes:
- `cargo fmt --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `scripts/check-isolation.ps1`
