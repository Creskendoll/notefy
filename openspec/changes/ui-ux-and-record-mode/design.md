# Design

## Context

Notefy is split into three Cargo crates (`notefy-dsp`, `notefy-ui`, `notefy-plugin`). `notefy-ui` renders all egui widgets (`draw_menu_bar`, HUD, Piano Roll timeline, Guitar Tab) from a borrowed `VisualizerSnapshot` and returns a `UiActions` struct; `notefy-plugin` owns host parameters (`NotefyParams`), the real-time audio thread (`NotefyPlugin::capture`), the UI-thread ring-buffer consumer (`UiPipeline`), and the `Settings` drawer (`settings.rs`). See `proposal.md` for motivation and `specs/*/spec.md` for observable requirements.

## Goals / Non-Goals

**Goals:**
- Pin every public/internal signature, theme constant, pixel dimension, and state transition so multiple small coding agents can implement independent waves in parallel without merge conflicts or guesswork.
- Preserve strict crate isolation (`notefy-ui` has no `nih_plug`; `notefy-dsp` is untouched) and real-time audio-thread safety (zero allocations, locks, or I/O in `process()`).
- Maintain DAW preset/project compatibility by keeping `#[id = "sync_transport"]` stable while changing its display name and behavior to `"Record"`.

**Non-Goals:**
- Changing DSP pitch detection or `notefy-dsp`.
- Retaining the legacy DAW-transport-locked `Follow Host` mode as a second toggle.
- Adding vertical drag-resizing for a collapsed Piano Roll (the splitter is active only when both Piano Roll and Guitar Tab are expanded).

## Decisions

### 1. Theme Constants and Shared Button Helpers (`crates/notefy-ui/src/theme.rs`, `crates/notefy-ui/src/lib.rs`)

Pin exact values in `crates/notefy-ui/src/theme.rs`:
- `pub const GUTTER_WIDTH: f32 = 56.0;` (widened from `48.0` px so `[|<]` and `[▶]`/`[■]` fit side-by-side inside the ruler corner: `3.0` left pad + `24.0` reset + `2.0` gap + `24.0` play + `3.0` right pad = `56.0` px; Guitar Tab's string-label gutter reads `theme::GUTTER_WIDTH` directly and stays aligned automatically).
- `pub const PIANO_HEADER_HEIGHT: f32 = 24.0;` (matches `TAB_HEADER_HEIGHT = 24.0`).
- `pub const WARNING_BANNER_BG: Color32 = Color32::from_rgb(0x3B, 0x2F, 0x17);` (dark amber tint over `PANEL_BG` for high contrast against `TUNE_AMBER` text and dark buttons).
- Reuse existing `TUNE_AMBER` (`rgb(0xFF, 0xB7, 0x4D)`), `BTN_PRIMARY_BG` (`rgb(0x32, 0x5E, 0x76)`), and `BTN_DESTRUCTIVE_BG` (`rgb(0x6A, 0x36, 0x3B)`).

Promote shared button helpers in `crates/notefy-ui/src/lib.rs` (and reuse them in `crates/notefy-ui/src/tab/editor.rs` instead of duplicating them):
```rust
pub(crate) fn primary_button(text: &str) -> egui::Button<'_> {
    egui::Button::new(text).fill(theme::BTN_PRIMARY_BG)
}

pub(crate) fn destructive_button(text: &str) -> egui::Button<'_> {
    egui::Button::new(text).fill(theme::BTN_DESTRUCTIVE_BG)
}

pub(crate) fn with_hand_cursor(ui: &egui::Ui, resp: egui::Response) -> egui::Response {
    if resp.enabled() && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}
```

*Alternative considered*: Duplicating `primary_button`/`destructive_button` in `lib.rs` and `tab/editor.rs`. Rejected to keep button styling single-sourced.

### 2. Shared UI & Host Parameter Contracts

In `crates/notefy-ui/src/lib.rs`:
- `VisualizerSnapshot`: replace `pub follow_host: bool` with `pub record_armed: bool`.
- `UiActions`: replace `pub toggle_follow_host: bool` with `pub toggle_record: bool`; add `pub toggle_piano: bool`.
- `NotefyViewState`: add `pub(crate) show_piano: bool` (default `true`), plus `#[cfg(test)] pub(crate) last_play_rect: egui::Rect` and `#[cfg(test)] pub(crate) last_piano_toggle_rect: egui::Rect`.
- `NotefyUi`: add:
  ```rust
  pub fn set_show_piano(&mut self, show: bool) { self.state.show_piano = show; }
  pub fn show_piano(&self) -> bool { self.state.show_piano }
  ```
- `MenuRects`: rename `follow_host: egui::Rect` → `record: egui::Rect`; remove `playback: egui::Rect`.
- `Space` shortcut in `NotefyUi::show()`: remove `(self.state.standalone || !snapshot.follow_host)`; fire `actions.toggle_playback = true` whenever `!ui.ctx().wants_keyboard_input()`, no modifiers are held, `Key::Space` is pressed, and `!snapshot.events.is_empty()`.
- `draw_menu_bar`:
  - Replace `"Follow Host"` selectable label with `ui.selectable_label(snapshot.record_armed, "Record").on_hover_text("Arm sound-triggered recording; stops after the configured silence timeout")` emitting `actions.toggle_record = true` (still hidden when `state.standalone`).
  - Remove the `Play` / `Stop` button and its preceding `ui.separator()`.

In `crates/notefy-plugin/src/params.rs`:
- Keep `#[id = "sync_transport"] pub sync_transport: BoolParam`, update display name to `BoolParam::new("Record", true)` (default stays `true`).
- Add `#[id = "show_piano"] pub show_piano: BoolParam`, initialized as `BoolParam::new("Show Piano Roll", true)`.
- Total host parameter count becomes `12`.

In `crates/notefy-plugin/src/editor.rs`:
- Sync `state.ui.set_show_piano(state.params.show_piano.value());` every frame alongside `set_show_tab`.
- Handle `actions.toggle_record` (when `!standalone`) by flipping `state.params.sync_transport` via `setter` and calling `settings::sync_pipeline`.
- Handle `actions.toggle_piano` by flipping `state.params.show_piano` via `setter`.

*Alternative considered*: Renaming `#[id = "sync_transport"]` to `"record"`. Rejected because `params.rs` forbids renaming parameter IDs after release to preserve DAW project/preset recall.

### 3. Record Mode Semantics (`notefy-plugin/src/lib.rs`, `pipeline.rs`, `settings.rs`)

- **Audio thread (`NotefyPlugin::capture`)**:
  - Replace `if self.params.sync_transport.value() && !host_playing { return; }` with:
    ```rust
    if !self.params.sync_transport.value() {
        return;
    }
    ```
  - This uses one lock-free atomic load per `process()` call, ignores DAW `host_playing`, and skips all DSP and ring pushes when disarmed.
- **UI pipeline (`UiPipeline`)**:
  - Rename `follow_host: bool` → `record_armed: bool` (default `true`).
  - Rename `set_follow_host(&mut self, follow_host: bool, shared: &AudioShared)` → `set_record_armed(&mut self, armed: bool, shared: &AudioShared)` and `follow_host(&self) -> bool` → `record_armed(&self) -> bool`.
  - `set_record_armed(armed, shared)` does **not** call `stop_playback(shared)`. On change:
    - If `!armed`: call `self.tracker.finish(&mut self.history)`, clear `active_notes` and `current_pitch`, set `record_anchor_raw_samples = None`, `auto_recording = false`, `silence_since_sec = None`, `last_active_playhead_sec = self.playhead_sec`.
    - If `armed`: set `record_anchor_raw_samples = None`, `auto_recording = false`, `silence_since_sec = None`, `last_active_playhead_sec = self.playhead_sec`.
  - `pump_at(&mut self, shared: &AudioShared, now: Instant)`:
    - If `!self.record_armed`: drain `self.consumer` and `self.audio_capture_rx`, clear `current_pitch` and `active_notes`, set `self.last_rx = now`, and return early.
    - When `self.record_armed`:
      - Inside the frame loop, if `!self.auto_recording`:
        - If `frame.voice_count == 0`: clear `current_pitch`, update `last_rx = now`, `continue`.
        - If `frame.voice_count > 0`:
          - If `self.is_playing()`, call `self.stop_playback(shared)` immediately (stops sequence and bumps `audition_flush_epoch`).
          - Set `self.auto_recording = true`, `self.record_anchor_raw_samples = None`, `self.last_active_playhead_sec = self.playhead_sec`, `self.silence_since_sec = None`.
      - Process frame normally, then run the silence auto-stop check unconditionally while `self.auto_recording` (rewinding `playhead_sec` to `last_active_playhead_sec` once `playhead_sec - since >= silence_stop_sec`).
    - When draining `audio_capture_rx`, push samples into `self.live_audio` only when `self.auto_recording && self.live_audio.len() < max_samples`.
  - `is_actively_recording(&self, shared: &AudioShared) -> bool`: returns `!shared.is_standalone() && self.record_armed && self.auto_recording`.
  - `toggle_playback(&mut self, shared: &AudioShared, a4_hz: f32)`: remove the `if !shared.is_standalone() && self.follow_host { return; }` guard so playback works whenever `Record` is on or off.
- **Settings panel (`settings.rs`)**:
  - `sync_pipeline` calls `pipeline.set_record_armed(params.sync_transport.value(), shared)`.
  - In `show()`, remove `ui.add_enabled_ui(!follow_host, ...)` wrappers around `"Silence Auto-Stop"` and its `ParamSlider` (keep `if !standalone`), remove `.on_disabled_hover_text(...)`, and set tooltip to `"Seconds of silence before recording auto-stops"`.

### 4. Ruler-Corner Play/Stop Icon Button (`crates/notefy-ui/src/timeline.rs`)

The time ruler is the topmost strip of the timeline (above the `"Piano Roll"` header), so the `|<` / Play/Stop buttons stay pinned above the header.
In `timeline::show_without_scrollbar`, inside the `if ruler_h > 0.0` gutter-corner block (still rendered last to avoid egui 0.31 out-of-flow cursor rewind):
- `corner_rect = Rect::from_min_size(ruler_rect.min, egui::vec2(theme::GUTTER_WIDTH, ruler_h))` (`56.0 × 22.0`).
- `inner = corner_rect.shrink(3.0)` (`50.0 × 16.0`).
- `btn_h = (ruler_h - 6.0).max(12.0)` (`16.0`), `btn_w = 24.0`, `gap = 2.0`.
- Left button (`reset_rect = Rect::from_min_size(inner.min, vec2(btn_w, btn_h))`):
  - `egui::Button::new(egui::RichText::new("|<").monospace().size(10.5))`
  - Tooltip: `"Reset seek bar to start (0:00)"`
  - Wrapped in `crate::with_hand_cursor(ui, resp)`
  - Click sets `actions.seek_to_sec = Some(0.0)`, `state.view_start_sec = 0.0`, `state.follow_live = true`, `state.dragging_ruler = false`.
- Right button (`play_rect = Rect::from_min_size(Pos2::new(inner.left() + btn_w + gap, inner.top()), vec2(btn_w, btn_h))`):
  - Enabled when `!snapshot.events.is_empty()`.
  - Icon text: `if snapshot.is_playing { "■" } else { "▶" }` at `size(11.0)`.
  - Tooltip: `if snapshot.is_playing { "Stop playback (Space)" } else { "Play notes (Space)" }`.
  - Wrapped in `crate::with_hand_cursor(ui, resp)`.
  - Click sets `actions.toggle_playback = true`.
- Under `#[cfg(test)]`, record `state.last_reset_seek_rect = reset_resp.rect` and `state.last_play_rect = play_resp.rect`.

### 5. Collapsible Piano Roll Layout (`crates/notefy-ui/src/lib.rs`, `crates/notefy-ui/src/timeline.rs`)

Vertical stack below HUD (and its `1.0 px` top separator):
1. **Time ruler** (`RULER_HEIGHT = 22.0 px`) with the `|<` / Play-Stop corner buttons, rendered first by `timeline::show_without_scrollbar`; it stays on top in both states.
2. **Piano Roll header bar** (`PIANO_HEADER_HEIGHT = 24.0 px`, painted in `PANEL_BG` with a `1.0 px` bottom `GRID` stroke) rendered by `timeline::draw_piano_header` directly below the ruler:
   - Uses `egui::CollapsingHeader::new("Piano Roll").id_salt("notefy_piano_roll").open(Some(state.show_piano)).show(ui, |_| {})` (exact same widget/style as `"Guitar Tab"` in `tab.rs`).
   - Hover sets `CursorIcon::PointingHand`; click sets `actions.toggle_piano = true`.
   - Under `#[cfg(test)]`, stores `state.last_piano_toggle_rect = header.header_response.rect`.
3. **Pitch gutter + note-grid canvas** when `show_piano` is `true`; skipped entirely when collapsed.
4. **Guitar Tab panel** (color: expanded or header-only).
5. **Horizontal scrollbar** (`SCROLLBAR_HEIGHT = 12.0 px`) pinned to the bottom of the window, below the Guitar Tab panel in every state.

Height allocation in `NotefyUi::show()` for `avail = ui.available_size()`:
- `scrollbar_h = theme::SCROLLBAR_HEIGHT.min(avail.y.max(0.0))` and `body_avail_y = (avail.y - scrollbar_h).max(0.0)` (the scrollbar always owns the bottom strip).
- `collapsed_tab_h = theme::TAB_HEADER_HEIGHT + 1.0` (`25.0 px`).
- If `self.state.show_piano`:
  - `tab_h = if show_tab { clamped_tab_height(tab_height, body_avail_y).max(collapsed_tab_h) } else { collapsed_tab_h }.min(body_avail_y)`
  - `timeline_h = (body_avail_y - tab_h).max(0.0)`
- Else (`!self.state.show_piano`):
  - `timeline_h = (theme::RULER_HEIGHT + theme::PIANO_HEADER_HEIGHT).min(body_avail_y)`
  - `tab_h = if show_tab { (body_avail_y - timeline_h).max(0.0) } else { collapsed_tab_h.min((body_avail_y - timeline_h).max(0.0)) }`
- Render `timeline::show_without_scrollbar` in `timeline_rect`, `tab::show` in `tab_rect`, then `timeline::show_scrollbar` in the bottom strip at `top_left.y + (avail.y - scrollbar_h)`.
- The vertical drag splitter between timeline and Guitar Tab is registered **only when** `self.state.show_piano && tab_h > collapsed_tab_h`.

*Alternative considered*: Keeping the scrollbar between the Piano Roll canvas and Guitar Tab. Rejected because the user wants the scrollbar as the window's bottom edge below the Tab panel, so it never separates the two note views.

### 6. Re-analysis Warning Banner (`crates/notefy-ui/src/lib.rs`)

Add `fn draw_reanalysis_banner(ui: &mut egui::Ui, actions: &mut UiActions) -> (egui::Rect, egui::Rect)` called when `snapshot.reanalysis_pending_confirm`:
- Wrap in `egui::Frame::NONE.fill(theme::WARNING_BANNER_BG).inner_margin(egui::Margin::symmetric(10, 6))`, force full width (`ui.set_min_width(ui.available_width())`) and paint a `1.0 px` `theme::TUNE_AMBER` line along the bottom edge of the frame rect.
- Inside the frame, set `ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);` and lay out with `ui.horizontal_wrapped`:
  - `ui.label(egui::RichText::new("Settings changed — re-analyze audio and discard manual edits?").color(theme::TUNE_AMBER).strong());`
  - `let confirm = with_hand_cursor(ui, ui.add(destructive_button("Re-analyze (discard edits)")));`
  - `let dismiss = with_hand_cursor(ui, ui.add(primary_button("Keep edits")));`

### 7. Settings Reset Buttons (`crates/notefy-plugin/src/settings.rs`)

In the Settings drawer, any row whose current value differs from its default SHALL render a compact `"Reset"` button next to the control. Clicking it restores that single host parameter to its default through the parameter setter and re-runs `sync_pipeline` when the parameter feeds the audio pipeline. Rows already at their default SHALL NOT show the button.

*Alternative considered*: A single panel-wide "Reset all" button. Rejected because users want to undo one experimental adjustment without discarding every other setting.

### 8. Loading Indicator During Settings Re-analysis (`crates/notefy-ui/src/lib.rs`, `crates/notefy-plugin/src/editor.rs`)

While a settings re-analysis is running, the host SHALL populate `snapshot.loading` with the re-analysis label and progress (the same `LoadingProgress` used for dropped-in audio), so the existing top-right loading indicator (label + proportional bar + spinner) appears in the menu bar. No new widget is required.

*Alternative considered*: A separate re-analysis progress widget. Rejected: the top-right indicator already exists and matches the dropped-audio path.

### 9. Parallelization Plan for Small Coding Agents

To let small coding agents work simultaneously without merge conflicts, work is split into three waves with disjoint file ownership in Wave 1:

```
Wave 0 (1 agent — shared contracts & params, must land first)
  ├── crates/notefy-ui/src/theme.rs
  ├── crates/notefy-ui/src/lib.rs (struct/enum renames, menu bar Record + Play removal, Space guard removal, shared button helpers)
  ├── crates/notefy-ui/src/tab/editor.rs (use shared button helpers)
  ├── crates/notefy-ui/src/hud.rs & examples/preview.rs (snapshot field rename)
  ├── crates/notefy-plugin/src/params.rs (Record display name, show_piano param)
  └── crates/notefy-plugin/src/editor.rs (wire toggle_record, toggle_piano, show_piano)
         │
         ├──► Wave 1A (Agent 1 — record-mode backend & settings)
         │      ├── crates/notefy-plugin/src/lib.rs
         │      ├── crates/notefy-plugin/src/pipeline.rs
         │      ├── crates/notefy-plugin/src/pipeline/tests.rs
         │      └── crates/notefy-plugin/src/settings.rs
         │
         ├──► Wave 1B (Agent 2 — ruler Play/Stop icon + collapsed timeline)
         │      ├── crates/notefy-ui/src/timeline.rs
         │      └── crates/notefy-ui/src/timeline/tests.rs
         │
         └──► Wave 1C (Agent 3 — Piano Roll header/layout + yellow warning banner)
                ├── crates/notefy-ui/src/lib.rs
                └── crates/notefy-ui/src/tests.rs
         │
         ▼
Wave 2 (1 agent — workspace verification & manual validation handoff)
```

Wave 1A, 1B, and 1C touch **zero overlapping files** and can run concurrently on separate branches/worktrees once Wave 0 lands.

## Risks / Trade-offs

- **[Risk] Existing DAW projects saved with `sync_transport = false` (old free-play mode) will load with `Record = false` (disarmed)** → Mitigation: Acceptable trade-off for the explicit breaking change from `Follow Host` to `Record`; default remains `true` so new instances arm immediately, and keeping `#[id = "sync_transport"]` avoids breaking DAW automation lanes.
- **[Risk] Existing UI tests asserting `GUTTER_WIDTH == 48.0` or `last_menu_rects.playback` will fail until updated** → Mitigation: Wave 0/1B/1C tasks explicitly enumerate every affected test file and test name.
- **[Risk] Unicode glyphs `▶` and `■` rendering width in egui's default font** → Mitigation: Both glyphs are included in egui 0.31's bundled `egui-default-fonts` (Ubuntu/Noto symbols already used for `▲`, `▼`, `◀`, `▶` in `timeline.rs` offscreen badges); manual `[USER]` visual check confirms crisp centering inside `24 × 16 px`.
