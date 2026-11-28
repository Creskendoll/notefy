# Tasks: Top Bar & Panel Layout (`ui-topbar-and-panel-layout`)

## 1. Top Menu Bar Dividers & Hover Cursors (`crates/notefy-ui/src/lib.rs`, `crates/notefy-ui/src/tests.rs`)

- [x] 1.1 In `draw_menu_bar` (`crates/notefy-ui/src/lib.rs`), add `ui.separator();` between every adjacent top-bar button (`File | Follow Host | Auto-Focus | Clear | #/b`) and set `item_spacing` to `egui::vec2(4.0, 0.0)` so all items fit cleanly at `480.0` px width; add test `tests::menu_bar_has_dividers_between_all_buttons` and verify `cargo test -p notefy-ui menu_bar` passes.
- [x] 1.2 Add `with_hand_cursor(ui, resp)` in `crates/notefy-ui/src/lib.rs` and apply it to all top-bar buttons (`File`, `Follow Host`, `Auto-Focus`, `Clear`, `#`/`b`) and `File` submenu items (`Open Audio...`, `Export MIDI...`, `Copy MIDI` only when enabled); add test `tests::hovering_top_bar_buttons_sets_pointing_hand` and verify `cargo test -p notefy-ui hovering_top_bar` passes.
- [x] 1.3 Remove the top-bar `Tab` button (and `MenuRects::tab`); `UiActions::toggle_tab` is now emitted by the Guitar Tab header bar. Test `tests::menu_bar_has_dividers_between_all_buttons` asserts exactly five buttons with four separator gaps.

## 2. Collapsible & Resizable Guitar Tab Panel (`crates/notefy-ui/src/theme.rs`, `crates/notefy-ui/src/tab.rs`, `crates/notefy-ui/src/lib.rs`, `crates/notefy-ui/src/tests.rs`)

- [x] 2.1 In `crates/notefy-ui/src/theme.rs`, set `TAB_MAX_HEIGHT_FRAC = 0.60` and add `TAB_SPLITTER_HIT_HEIGHT: f32 = 6.0` (no bottom margin); add `tab_height: f32` (default `theme::TAB_PANEL_HEIGHT`) and test-only `last_tab_toggle_rect` to `NotefyViewState` in `crates/notefy-ui/src/lib.rs`.
- [x] 2.2 In `crates/notefy-ui/src/tab.rs`, always render the Guitar Tab header with `egui::CollapsingHeader::new("Guitar Tab")` (same widget/icon/label style as the Settings panel, `PointingHand` on header hover) that emits `toggle_tab`; place the `1`/`2`/`3` variant buttons and omitted badge right-aligned beside it; return right after the header when collapsed (no solver update, staff, badges, or variant buttons).
- [x] 2.3 In `NotefyUi::show` (`crates/notefy-ui/src/lib.rs`), always reserve the `TAB_HEADER_HEIGHT + 1.0` px bar below the timeline, expand it with `clamped_tab_height(self.state.tab_height, avail.y)` when `show_tab` is set, and register the top-border `Sense::drag()` splitter (`Id::new("tab_panel_splitter")`) with `CursorIcon::ResizeVertical` only while expanded; keep the tab area flush with the bottom edge of `NotefyUi` (no vertical margin). Add tests `tests::tab_panel_header_toggles_expanded_state`, `tests::tab_panel_splitter_resizes_and_clamps`, and `tests::tab_panel_sits_flush_against_bottom_edge`, and verify `cargo test -p notefy-ui` passes.
- [x] 2.4 In `crates/notefy-ui/src/timeline.rs`, render the `|<` reset-to-start button last so its out-of-flow `scope_builder` no longer rewinds the layout cursor: the scrollbar strip now ends exactly at `tab_rect.top()` (no margin between the MIDI and Guitar Tab panels). Assert `last_scrollbar_rect.bottom() == tab_rect.top()` in `tests::tab_panel_sits_flush_against_bottom_edge`.
- [x] 2.5 In `crates/notefy-ui/src/tab.rs`, place the `1`/`2`/`3` variant buttons and the `N omitted` label with explicit rects so all buttons share one `top()`/`center().y` (aligned with the collapsing header) and the label keeps `10.0` px from the buttons; assert alignment and the `>= 8.0` px gap in `tests::tab_omitted_badge_shown_only_when_omitted_nonzero`.

## 3. Verification & Manual Validation Checkpoint

- [x] 3.1 `[AGENT]` Run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `scripts/check-isolation.ps1`.
- [ ] 3.2 `[USER]` Run `cargo run -p notefy-ui --example preview` (or standalone/FL Studio): verify dividers appear between all top-bar buttons (no `Tab` button), hovering top-bar buttons/menu items shows a finger cursor, the Guitar Tab header arrow collapses/expands the panel, dragging the expanded panel's top border resizes it, no gap separates the MIDI panel and the Guitar Tab panel (and none below it above Settings), and the variant numbers line up with clear space before the omitted count.

## Definition of Done

All checkboxes above are ticked and every root `AGENTS.md` check passes:
- `cargo fmt --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `scripts/check-isolation.ps1`
