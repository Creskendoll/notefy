# Tasks: Guitar Tab UX (`ui-guitar-tab-ux`)

## 1. Variant Tooltip & Hover Cursor (`crates/notefy-ui/src/tab.rs`)

- [x] 1.1 Update the variant button tooltip in `crates/notefy-ui/src/tab.rs` to `format!("Frets {min}–{max}")` (removing `· avg ...`) and set `egui::CursorIcon::PointingHand` when `btn.hovered()`; add unit tests `tab::tests::variant_tooltip_omits_avg` and `tab::tests::hovering_variant_button_sets_pointing_hand` and verify `cargo test -p notefy-ui tab` passes.

## 2. Duration-Scaled Tab Note Bars (`crates/notefy-ui/src/tab.rs`)

- [x] 2.1 Update `paint_badge` in `crates/notefy-ui/src/tab.rs` to resolve `end_sec` from `find_event(snapshot.events, note.event_id)` (using `snapshot.now_sec` when `ev.is_active`), span `[x0, x1]` with minimum width `theme::TAB_BADGE_MIN_WIDTH`, and render the fret number left-aligned (`4.0` px padding) when wider than `TAB_BADGE_MIN_WIDTH` or centered at minimum width; add unit tests `tab::tests::badge_extends_to_note_duration` and `tab::tests::short_note_uses_min_badge_width` and verify `cargo test -p notefy-ui tab` passes.

## 3. Shared Timeline Navigation Gestures (`crates/notefy-ui/src/timeline.rs`, `crates/notefy-ui/src/timeline/viewport.rs`, `crates/notefy-ui/src/tab.rs`)

- [x] 3.1 Extract `pub(crate) fn handle_canvas_gestures(...)` in `crates/notefy-ui/src/timeline.rs` (sharing `Ctrl/Cmd+wheel`, `Shift/plain wheel`, middle-mouse drag, and `Ctrl+Right-Click` zoom-to-fit with `allow_vertical: bool` gating vertical pitch pan/zoom) and call it from `timeline::show` (`allow_vertical = true`); verify existing `cargo test -p notefy-ui timeline` tests pass unchanged.
- [x] 3.2 In `tab::show` (`crates/notefy-ui/src/tab.rs`), create `canvas_resp = ui.interact(canvas_rect, Id::new("tab_canvas_gestures"), Sense::click_and_drag())` and invoke `timeline::handle_canvas_gestures(..., allow_vertical = false)`; add unit tests `tab::tests::tab_canvas_ctrl_wheel_zooms_and_middle_drag_pans` and `tab::tests::tab_canvas_ctrl_right_click_zooms_to_fit` and verify `cargo test -p notefy-ui` passes.

## 4. Verification & Manual Validation Checkpoint

- [x] 4.1 `[AGENT]` Run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `scripts/check-isolation.ps1`.
- [ ] 4.2 `[USER]` Run `cargo run -p notefy-ui --example preview` (or standalone/FL Studio) with Tab enabled: verify variant tooltips show only `"Frets X–Y"`, hovering variant buttons shows a finger cursor, tab notes stretch across note duration, wheel/Ctrl+wheel/middle-drag/Ctrl+right-click navigate the timeline identically to the MIDI roll, Live indicators hide while the playhead is stationary, and hover tooltips show concise middot-separated metrics.

## 5. Follow-up Tooltip & Live Indicator UX

- [x] 5.1 Show offscreen Live indicators only while `snapshot.now_sec` advances; remove the `"c"` suffix from note hover metrics, format them with ` · ` separators, and omit the trailing timestamp from tab badge tooltips while retaining string position; add unit tests.
- [x] 5.2 `[AGENT]` Run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `powershell -File scripts/check-isolation.ps1`.

## Definition of Done

All checkboxes above are ticked and every root `AGENTS.md` check passes:
- `cargo fmt --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `scripts/check-isolation.ps1`
