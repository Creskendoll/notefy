# Tasks

> **Parallel Execution Guide for Coding Agents**
> - **Wave 0 (Section 1)** MUST land first on the integration branch (touches shared theme, UI contracts, params, and editor wiring).
> - **Wave 1 (Sections 2, 3, 4)** CAN RUN IN PARALLEL across 3 independent coding agents with **zero file overlap**:
>   - **Agent 1 (Section 2 — Record Mode Backend & Settings)**: `crates/notefy-plugin/src/lib.rs`, `crates/notefy-plugin/src/pipeline.rs`, `crates/notefy-plugin/src/pipeline/tests.rs`, `crates/notefy-plugin/src/settings.rs`
>   - **Agent 2 (Section 3 — Ruler Play/Stop Icon & Collapsed Timeline)**: `crates/notefy-ui/src/timeline.rs`, `crates/notefy-ui/src/timeline/tests.rs`
>   - **Agent 3 (Section 4 — Piano Roll Header/Layout & Yellow Warning Banner)**: `crates/notefy-ui/src/lib.rs`, `crates/notefy-ui/src/tests.rs`
> - **Wave 2 (Section 5)** runs after Wave 1A/1B/1C merge to verify workspace checks and manual validation.

## 1. Wave 0: Shared Contracts, Theme, and Host Parameters (Sequential Prerequisite)

- [ ] 1.1 Update theme constants in `crates/notefy-ui/src/theme.rs`: widen `GUTTER_WIDTH` from `48.0` to `56.0`, add `pub const PIANO_HEADER_HEIGHT: f32 = 24.0;`, and add `pub const WARNING_BANNER_BG: Color32 = Color32::from_rgb(0x3B, 0x2F, 0x17);`. Verify with `cargo check -p notefy-ui`.
- [ ] 1.2 Update shared UI contracts and menu bar in `crates/notefy-ui/src/lib.rs` and `crates/notefy-ui/src/tab/editor.rs`:
  - Rename `VisualizerSnapshot::follow_host` → `record_armed`, `UiActions::toggle_follow_host` → `toggle_record`, and `MenuRects::follow_host` → `record`; remove `MenuRects::playback`.
  - Add `UiActions::toggle_piano: bool`, `NotefyViewState::show_piano: bool` (default `true`), test-only `last_play_rect` and `last_piano_toggle_rect`, and `NotefyUi::set_show_piano` / `show_piano` accessors.
  - Promote `primary_button`, `destructive_button`, and `with_hand_cursor` to `pub(crate)` in `crates/notefy-ui/src/lib.rs` and import them in `crates/notefy-ui/src/tab/editor.rs`.
  - In `draw_menu_bar`, rename `"Follow Host"` to `"Record"` (tooltip `"Arm sound-triggered recording; stops after the configured silence timeout"`, emitting `actions.toggle_record = true`) and remove the top-bar `Play` / `Stop` button and its separator.
  - In `NotefyUi::show()`, remove the `(self.state.standalone || !snapshot.follow_host)` guard from the `Space` shortcut so `Space` toggles playback whenever `!snapshot.events.is_empty()`.
  - Update snapshot literals in `crates/notefy-ui/src/hud.rs` and `crates/notefy-ui/examples/preview.rs`.
  - Verify with `cargo check -p notefy-ui --all-targets`.
- [ ] 1.3 Update host parameters and editor wiring in `crates/notefy-plugin/src/params.rs` and `crates/notefy-plugin/src/editor.rs`:
  - In `crates/notefy-plugin/src/params.rs`, keep `#[id = "sync_transport"]` and change its display name from `"Follow Host"` to `"Record"` (default `true`); add `#[id = "show_piano"] pub show_piano: BoolParam` (`BoolParam::new("Show Piano Roll", true)`).
  - Update `param_ids_defaults_ranges_are_stable` (expect 12 params, `"Record"` display name, `"show_piano"` default `1.0`) and `params_state_roundtrip` in `crates/notefy-plugin/src/params.rs`.
  - In `crates/notefy-plugin/src/editor.rs`, wire `state.ui.set_show_piano(state.params.show_piano.value())`, `actions.toggle_record` (flipping `sync_transport`), and `actions.toggle_piano` (flipping `show_piano`).
  - Keep `crates/notefy-plugin/src/pipeline.rs` compiling with `record_armed` snapshot field so Wave 0 builds cleanly.
  - Verify with `cargo test -p notefy-plugin params::tests`.

## 2. Wave 1A: Record Mode Backend & Settings [PARALLEL WITH SECTIONS 3 & 4]

> **Owned files**: `crates/notefy-plugin/src/lib.rs`, `crates/notefy-plugin/src/pipeline.rs`, `crates/notefy-plugin/src/pipeline/tests.rs`, `crates/notefy-plugin/src/settings.rs`

- [ ] 2.1 Update audio-thread capture gating in `crates/notefy-plugin/src/lib.rs`: replace `if self.params.sync_transport.value() && !host_playing { return; }` with `if !self.params.sync_transport.value() { return; }` so armed `Record` captures regardless of DAW `host_playing` and disarmed `Record` ignores all incoming audio with zero allocations. Update and add unit tests in `crates/notefy-plugin/src/lib.rs` (`process_channels_disarmed_record_skips_capture`, `process_channels_armed_record_captures_while_host_paused`, `disarmed_record_process_allocates_nothing`) and verify with `cargo test -p notefy-plugin --lib tests::`.
- [ ] 2.2 Update `UiPipeline` in `crates/notefy-plugin/src/pipeline.rs` to implement `Record` mode semantics:
  - Rename `follow_host` → `record_armed`, `set_follow_host` → `set_record_armed`, `follow_host()` → `record_armed()`.
  - Remove `self.stop_playback(shared)` from `set_record_armed` and remove the `if !shared.is_standalone() && self.follow_host` guard from `toggle_playback`.
  - In `pump_at`: when `!self.record_armed`, drain `consumer` and `audio_capture_rx`, clear `current_pitch` and `active_notes`, and return early without advancing `playhead_sec`. When `self.record_armed`, always use sound-triggered auto-recording (`voice_count > 0` starts recording; silence >= `silence_stop_sec` auto-stops and trims trailing silence); if `self.is_playing()` when a voiced frame arrives, call `self.stop_playback(shared)` immediately before starting recording.
  - Update `is_actively_recording` to `!shared.is_standalone() && self.record_armed && self.auto_recording`, and drain `audio_capture_rx` into `live_audio` only when `self.auto_recording`.
  - Update existing tests and add new tests in `crates/notefy-plugin/src/pipeline/tests.rs`: `record_disarmed_ignores_incoming_frames`, `record_armed_allows_playback_toggle`, `voiced_input_stops_playback_and_starts_recording`.
  - Verify with `cargo test -p notefy-plugin pipeline::tests`.
- [ ] 2.3 Keep `Silence Auto-Stop` always enabled in `crates/notefy-plugin/src/settings.rs`:
  - Update `sync_pipeline` to call `pipeline.set_record_armed(params.sync_transport.value(), shared)`.
  - Remove `ui.add_enabled_ui(!follow_host, ...)` wrappers and `.on_disabled_hover_text(...)` around `"Silence Auto-Stop"` in `settings::show`, keeping `if !standalone` and updating the tooltip to `"Seconds of silence before recording auto-stops"`.
  - Replace `silence_auto_stop_disabled_when_follow_host_active` with `silence_auto_stop_always_enabled_regardless_of_record_state` and update `sync_pipeline_forwards_record_armed_and_silence_stop`.
  - Verify with `cargo test -p notefy-plugin settings::tests`.

## 3. Wave 1B: Ruler Play/Stop Icon & Collapsed Timeline [PARALLEL WITH SECTIONS 2 & 4]

> **Owned files**: `crates/notefy-ui/src/timeline.rs`, `crates/notefy-ui/src/timeline/tests.rs`

- [ ] 3.1 Replace the single `|<` button in the `56.0 × 22.0 px` ruler gutter corner of `crates/notefy-ui/src/timeline.rs` with two side-by-side `24.0 × 16.0 px` buttons (`3.0 px` outer pad, `2.0 px` gap): `|<` on the left and Play/Stop (`▶` when stopped, `■` when `snapshot.is_playing`, enabled when `!snapshot.events.is_empty()`) on the right, both wrapped in `crate::with_hand_cursor`. Store `state.last_play_rect` under `#[cfg(test)]`. Verify with `cargo test -p notefy-ui timeline::tests`.
- [ ] 3.2 Support collapsed Piano Roll mode (`!state.show_piano`) in `crates/notefy-ui/src/timeline.rs`: always render the time ruler (`RULER_HEIGHT = 22.0`, including `[|<][▶]` and seek interaction), run viewport/playhead math, skip painting the pitch gutter and note-grid canvas when `!state.show_piano` (recording `state.last_canvas_rect = Rect::NOTHING` and clearing `last_offscreen_rects` under `#[cfg(test)]`), and always render the bottom horizontal scrollbar (`SCROLLBAR_HEIGHT = 12.0`). Verify with `cargo test -p notefy-ui timeline::tests`.
- [ ] 3.3 Add unit tests in `crates/notefy-ui/src/timeline/tests.rs`:
  - `ruler_corner_renders_reset_and_play_icon_buttons_without_overlap` (checks `56.0 px` gutter alignment, `|<` left of `▶`, click emits `toggle_playback`, `■` when `is_playing`, disabled when events empty, pointing-hand hover cursor).
  - `collapsed_piano_keeps_ruler_play_button_and_scrollbar_visible` (checks `last_canvas_rect == Rect::NOTHING`, `last_ruler_rect`, `last_play_rect`, `last_scrollbar_rect` positive, ruler click emits `seek_to_sec`).
  - `collapsed_piano_tiny_viewport_does_not_panic`.
  - Verify with `cargo test -p notefy-ui timeline::tests`.

## 4. Wave 1C: Piano Roll Header/Layout & Yellow Warning Banner [PARALLEL WITH SECTIONS 2 & 3]

> **Owned files**: `crates/notefy-ui/src/lib.rs`, `crates/notefy-ui/src/tests.rs`

- [ ] 4.1 Implement `draw_reanalysis_banner` in `crates/notefy-ui/src/lib.rs`: render a full-width `egui::Frame::NONE.fill(theme::WARNING_BANNER_BG).inner_margin(egui::Margin::symmetric(10, 6))` with a `1.0 px` `theme::TUNE_AMBER` bottom border, `item_spacing = vec2(8.0, 4.0)`, `ui.horizontal_wrapped`, warning text in `theme::TUNE_AMBER` (`.strong()`), `destructive_button("Re-analyze (discard edits)")`, and `primary_button("Keep edits")`, both with `with_hand_cursor`. Verify with `cargo test -p notefy-ui tests::`.
- [ ] 4.2 Implement the collapsible `"Piano Roll"` header and layout math in `crates/notefy-ui/src/lib.rs`:
  - Add `draw_piano_header` (`PIANO_HEADER_HEIGHT = 24.0`, `PANEL_BG` fill, `1.0 px` bottom `GRID` line, `CollapsingHeader::new("Piano Roll").id_salt("notefy_piano_roll").open(Some(state.show_piano))`, pointing-hand hover cursor, click emits `actions.toggle_piano = true`, stores `state.last_piano_toggle_rect` under `#[cfg(test)]`).
  - Update height allocation in `NotefyUi::show()`: when `!self.state.show_piano`, allocate `timeline_h = (RULER_HEIGHT + SCROLLBAR_HEIGHT).min(avail.y)` and give expanded Guitar Tab `(avail.y - timeline_h).max(0.0)` (no `60%` cap, no vertical drag splitter); when `self.state.show_piano`, keep existing clamped tab height and splitter.
  - Verify with `cargo test -p notefy-ui tests::`.
- [ ] 4.3 Update and add UI tests in `crates/notefy-ui/src/tests.rs`:
  - Update `follow_host_button_emits_one_frame_toggle_pulse` → `record_button_emits_one_frame_toggle_pulse` and `standalone_hides_follow_host_button` → `standalone_hides_record_button`; assert no top-bar Play/Stop text button exists; assert `Space` emits `toggle_playback` even when `record_armed == true`.
  - Add `piano_roll_header_toggles_and_expanded_tab_fills_freed_height` (verifies `toggle_piano` pulse, pointing-hand cursor on header hover, Guitar Tab height > 60% of post-HUD area when `!show_piano && show_tab`, and clean layout when both collapsed).
  - Add `reanalysis_warning_banner_uses_amber_styling_spacing_and_hand_cursor` (verifies `WARNING_BANNER_BG` fill, `TUNE_AMBER` text/stroke, `BTN_DESTRUCTIVE_BG` / `BTN_PRIMARY_BG` fills, horizontal gap >= 6.0 px between buttons, `PointingHand` cursor on hover for both buttons, and narrow 480×300 rendering).
  - Verify with `cargo test -p notefy-ui`.

## 5. Wave 2: Verification & Manual Validation Checkpoint

- [ ] 5.1 `[AGENT]` Run full workspace automated verification on Windows after merging Waves 1A, 1B, and 1C:
  - `cargo fmt --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - `pwsh -File scripts/check-isolation.ps1` (or `powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1`)
- [ ] 5.2 `[USER]` Manual FL Studio & visual verification (each covered by automated stand-ins above):
  - Load VST3/CLAP in FL Studio: verify top bar shows `Record` (active by default) and no `Play`/`Stop` text button.
  - With FL Studio transport **stopped** and `Record` active, play an instrument/MIDI into the track: verify notes record immediately and auto-stop after the configured `Silence Auto-Stop` duration.
  - Toggle `Record` **off** and play audio: verify no notes are recorded and the playhead does not move.
  - Open Settings with `Record` active: verify `Silence Auto-Stop` slider is enabled and adjustable.
  - With `Record` active and notes on the board, click `▶` next to `|<` above the note bar (or press `Space`): verify playback plays and icon switches to `■`; play live audio during playback and verify playback stops immediately and recording begins.
  - Click `"Piano Roll"` header to collapse it with Guitar Tab expanded: verify ruler (`|<`, `▶`), scrollbar, and Guitar Tab remain usable and Guitar Tab fills the freed space.
  - Edit a note, then change a detection setting (e.g., `Noise Gate`): verify the `"Settings changed"` bar is yellow/amber, has comfortable spacing, `"Re-analyze (discard edits)"` is destructive-red, `"Keep edits"` is primary-blue, and hovering either shows a pointing-hand cursor.

## Definition of Done

Per root `AGENTS.md`:
1. Every task checkbox in this `tasks.md` (Sections 1–5) is ticked (or `[USER]` steps explicitly listed as remaining manual checks in the final report).
2. All workspace checks pass on the branch:
   - `cargo fmt --check`
   - `cargo clippy --workspace --all-targets -- -D warnings`
   - `cargo test --workspace`
   - `scripts/check-isolation.ps1`
3. Final report lists: files changed, verification performed, and remaining `[USER]` manual tests.
