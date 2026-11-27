# Design: ui-timeline-ux — Seek Bar Drag/Reset, Active Row Color, Off-Screen Indicators & Auto-Focus Camera

## Architectural Context for Implementing Agent

- **Crate isolation:** `crates/notefy-ui` depends ONLY on `egui 0.31` and `notefy-dsp`. Never add `nih_plug`.
- **No breaking public struct changes in Wave 1:** Do NOT add fields to `VisualizerSnapshot` or `UiActions` in this change so `notefy-plugin` and `preview.rs` continue compiling untouched.
- **Owned files:** `crates/notefy-ui/src/theme.rs`, `crates/notefy-ui/src/timeline.rs`, `crates/notefy-ui/src/lib.rs`. Do NOT touch `hud.rs`.

## 1. Seek Bar Drag Outside Ruler & Reset Button (`timeline.rs`)

### State addition in `NotefyViewState` (`crates/notefy-ui/src/lib.rs`)
```rust
/// True while a primary drag started inside `ruler_canvas` is active.
pub(crate) dragging_ruler: bool,
/// Top-bar Auto-Focus camera toggle (default `true`).
pub(crate) auto_focus: bool,
#[cfg(test)]
pub(crate) last_reset_seek_rect: egui::Rect,
#[cfg(test)]
pub(crate) last_offscreen_rects: timeline::OffscreenIndicatorRects,
```
Initialize `dragging_ruler: false`, `auto_focus: true`, `last_reset_seek_rect: egui::Rect::NOTHING`, `last_offscreen_rects: OffscreenIndicatorRects::default()` in `NotefyViewState::new()`.

Expose on `NotefyUi` (`lib.rs`):
```rust
pub fn auto_focus(&self) -> bool { self.state.auto_focus }
pub fn set_auto_focus(&mut self, enabled: bool) {
    self.state.auto_focus = enabled;
    if enabled {
        self.state.manual_view = false;
        self.state.follow_live = true;
    }
}
```

### Reset-to-start button in ruler gutter (`timeline.rs`)
Inside the `if ruler_h > 0.0` block, allocate/draw the gutter corner rect:
```rust
let reset_rect = Rect::from_min_size(ruler_rect.min, egui::vec2(theme::GUTTER_WIDTH, ruler_h));
```
Replace the plain `rect_filled` at lines 1054–1058 with a compact clickable button drawn via `ui.scope_builder(egui::UiBuilder::new().max_rect(reset_rect), |ui| { ... })` (BEFORE `ruler_resp` click/drag handling, or checking `!reset_rect.contains(pos)` for ruler click):
- Draw a `Button::new(RichText::new("|<").monospace().size(11.0))` sized `[theme::GUTTER_WIDTH - 4.0, (ruler_h - 4.0).max(12.0)]` centered in `reset_rect`, with `.on_hover_text("Reset seek bar to start (0:00)")`.
- On click:
  ```rust
  actions.seek_to_sec = Some(0.0);
  state.view_start_sec = 0.0;
  state.follow_live = true;
  state.dragging_ruler = false;
  ```
- Under `#[cfg(test)]`, store `state.last_reset_seek_rect = reset_resp.rect;`.

### Pointer-Y-independent ruler drag (`timeline.rs`)
Replace lines 1041–1052 with:
```rust
let primary_down = ui.input(|i| i.pointer.primary_down());
if ruler_resp.drag_started_by(PointerButton::Primary) {
    if let Some(pos) = ruler_resp.interact_pointer_pos() {
        if ruler_canvas.contains(pos) {
            state.dragging_ruler = true;
        }
    }
}
if !primary_down {
    state.dragging_ruler = false;
}
if state.dragging_ruler {
    // Track pointer X even when pointer Y leaves the ruler strip.
    if let Some(pos) = ui.input(|i| i.pointer.interact_pos().or_else(|| i.pointer.latest_pos())) {
        actions.seek_to_sec = Some(x_to_time(pos.x, view_start_sec, span, ruler_canvas));
        state.follow_live = true;
    }
} else if ruler_resp.clicked_by(PointerButton::Primary) {
    if let Some(pos) = ruler_resp.interact_pointer_pos() {
        if ruler_canvas.contains(pos) {
            actions.seek_to_sec = Some(x_to_time(pos.x, view_start_sec, span, ruler_canvas));
            state.follow_live = true;
        }
    }
}
```
Note: `x_to_time` already clamps `((x - rect.left()) / rect.width()).clamp(0.0, 1.0)` and `.max(0.0)`, so dragging past left/right edges cleanly clamps to `[view_start_sec, view_end_sec]`.

## 2. Active Note Row Color (`timeline.rs`)

Add a pure helper for testability:
```rust
pub(crate) fn active_row_colors() -> (egui::Color32, egui::Color32) {
    (
        theme::ACCENT.gamma_multiply(0.10),
        theme::ACCENT.gamma_multiply(0.25),
    )
}
```
Update `paint_active_row` (lines 664–674) to use `let (fill, stroke_color) = active_row_colors();`.
Keep active note block fill (`if ev.is_active { theme::ACTIVE_NOTE }`) unchanged.

## 3. Off-Screen Active Note Indicators (`timeline.rs`)

Define pure summary struct & classifier:
```rust
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct OffscreenSummary {
    /// Active notes above `hi`, sorted ascending by midi (highest is `.last()`).
    pub above: Vec<u8>,
    /// Active notes below `lo`, sorted ascending by midi (lowest is `.first()`).
    pub below: Vec<u8>,
    /// True if an active note / playhead is strictly left of `view_start_sec`.
    pub left: bool,
    /// True if an active note / playhead is strictly right of `view_end_sec`.
    pub right: bool,
}

#[cfg(test)]
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct OffscreenIndicatorRects {
    pub above: Rect,
    pub below: Rect,
    pub left: Rect,
    pub right: Rect,
}
```
Pure function:
```rust
pub(crate) fn compute_offscreen(
    active_notes: &[NoteInfo],
    active_note: Option<NoteInfo>,
    lo: f32,
    hi: f32,
    playhead_sec: f64,
    view_start_sec: f64,
    view_end_sec: f64,
) -> OffscreenSummary
```
- Collect unique active MIDI values from `active_row_midis(active_notes, active_note)`, sort ascending, dedup.
- If empty, return `OffscreenSummary::default()`.
- For each `midi`:
  - If `(midi as f32) > hi + 0.5`: push to `above`.
  - If `(midi as f32) < lo - 0.5`: push to `below`.
- If `playhead_sec.is_finite()`:
  - `left = playhead_sec < view_start_sec`;
  - `right = playhead_sec > view_end_sec`;
- Painting & click handling (after painting playhead, before drop overlay):
  - Badge style: rounded pill (`CornerRadius::same(4)`), fill `theme::ACCENT.gamma_multiply(0.88)`, stroke `1.0` px `theme::ACCENT`, text `theme::BLOCK_LABEL_TEXT`, `FontId::monospace(11.0)`, padding `6.0` x `3.0` px, margin `6.0` px from `canvas_rect` edge.
  - Labels:
    - Top (`above` non-empty): `let lead = midi_to_label(*above.last().unwrap(), style);` + if `above.len() > 1 { format!("▲ {lead} +{}", above.len() - 1) } else { format!("▲ {lead}") }`, centered horizontally at `canvas_rect.center().x`, top at `canvas_rect.top() + 6.0`.
    - Bottom (`below` non-empty): `let lead = midi_to_label(*below.first().unwrap(), style);` + if `below.len() > 1 { format!("▼ {lead} +{}", below.len() - 1) } else { format!("▼ {lead}") }`, centered horizontally at `canvas_rect.center().x`, bottom at `canvas_rect.bottom() - 6.0`.
    - Left (`left == true`): `"◀ Live"`, at `canvas_rect.left() + 6.0`, centered vertically at `canvas_rect.center().y`.
    - Right (`right == true`): `"Live ▶"`, at `canvas_rect.right() - 6.0` (right-aligned), centered vertically at `canvas_rect.center().y`.
  - Use `ui.interact(badge_rect, Id::new("notefy_offscreen_..."), Sense::click())` so hovering shows `CursorIcon::PointingHand` and clicking jumps the camera:
    - Click `above`: shift `state.view` up so `*above.last().unwrap() as f32 + theme::AUTO_FRAME_PAD` is visible (keeping current span, clamped to `MIDI_MIN..=MIDI_MAX`).
    - Click `below`: shift `state.view` down so `*below.first().unwrap() as f32 - theme::AUTO_FRAME_PAD` is visible.
    - Click `left` or `right`: set `state.follow_live = true` and snap `state.view_start_sec` to include `playhead_sec`.

## 4. Auto-Focus Camera (`timeline.rs`, `lib.rs`, `theme.rs`)

### Top-bar toggle (`crates/notefy-ui/src/lib.rs`)
In `draw_menu_bar`:
- Pass `state: &mut NotefyViewState` (or `&mut self.state.auto_focus`) into `draw_menu_bar`.
- Add `auto_focus: egui::Rect` to `MenuRects`.
- After the `File` menu button inside `egui::menu::bar`, add a small separator and a `SelectableLabel` / toggle button `"Auto-Focus"`:
  ```rust
  let af = ui.selectable_label(state.auto_focus, "Auto-Focus")
      .on_hover_text("Automatically pan and zoom camera to follow the seek bar and new notes");
  rects.auto_focus = af.rect;
  if af.clicked() {
      state.auto_focus = !state.auto_focus;
      if state.auto_focus {
          state.manual_view = false;
          state.follow_live = true;
      }
  }
  ```

### Manual navigation disables `auto_focus` (`timeline.rs`)
Whenever the user performs manual camera control, set `state.auto_focus = false`:
- `apply_horizontal_zoom`
- `apply_scroll` (all 4 branches: Ctrl, Alt, Shift, plain wheel)
- `apply_middle_drag`
- `apply_zoom_to_fit`
- `apply_key` (`Home`, `ArrowLeft`, `ArrowRight`, `Ctrl+=`, `Ctrl+-`; note `End` sets `follow_live = true` without overriding `auto_focus`)
- Bottom horizontal scrollbar drag
- Double-click on canvas: sets `state.manual_view = false` (restores vertical auto-frame as existing test `double_click_restores_auto_framing` expects).

### Auto-Focus framing algorithm (`timeline.rs`)
Add a pure function:
```rust
pub(crate) fn apply_auto_focus(
    state: &mut NotefyViewState,
    events: &[NoteEvent],
    playhead_sec: f64,
    dt: f32,
)
```
When `state.auto_focus` is `true`:
1. Ensure `state.follow_live = true` and `state.manual_view = false`.
2. **Horizontal auto-zoom for active/new notes:**
   - Find the earliest `start_sec` among currently active events (`ev.is_active && ev.start_sec.is_finite()`).
   - If any active note exists, compute `active_span = (playhead_sec - earliest_active_start).max(0.0) as f32`.
   - If `active_span > state.view_span_sec * 0.80`:
     - Target span `target_span = clamp_span((active_span / 0.80).max(theme::DEFAULT_WINDOW_SEC))`.
     - Smoothly interpolate `state.view_span_sec += (target_span - state.view_span_sec) * alpha` where `alpha = 1.0 - (-dt / theme::AUTO_FRAME_TAU).exp()`.
3. Horizontal follow (`apply_follow_playhead`) keeps `playhead_sec` inside `[view_start_sec, view_end_sec]`.
4. Vertical `auto_frame` already smoothly pans and zooms `state.view` (`AUTO_FRAME_TAU = 0.15` s, `±2` semitone pad) around visible events! When `state.auto_focus` is `true`, pass `events` to `auto_frame` as today; note that existing `double_click_restores_auto_framing` and `ctrl_wheel_compresses_and_zooms_horizontal_timeline` tests continue to pass because manual zoom/pan sets `auto_focus = false`.

## Unit Tests

In `crates/notefy-ui/src/timeline.rs`:
- `active_row_colors_use_seek_bar_accent`
- `compute_offscreen_detects_above_below_left_right_and_none`
- `apply_auto_focus_expands_span_for_long_active_note`

In `crates/notefy-ui/src/lib.rs`:
- `ruler_drag_continues_outside_ruler_row_and_clamps`
- `reset_seek_button_emits_zero_and_scrolls_to_start`
- `offscreen_indicator_renders_and_click_jumps_to_note`
- `auto_focus_top_bar_button_toggles_and_manual_scroll_disables_it`
