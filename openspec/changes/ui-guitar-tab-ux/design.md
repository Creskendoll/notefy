# Design: Guitar Tab UX (`ui-guitar-tab-ux`)

## Overview
All changes are confined to `crates/notefy-ui/src/tab.rs`, `crates/notefy-ui/src/timeline.rs`, and `crates/notefy-ui/src/timeline/viewport.rs`. No `notefy-dsp` or `notefy-plugin` changes are needed.

## Decisions

### 1. Variant tooltip & hover cursor (`crates/notefy-ui/src/tab.rs`)
- In `tab::show`:
  - Change tooltip format from `format!("Frets {min}–{max} · avg {:.1}", variant.mean_fret)` to `format!("Frets {min}–{max}")`.
  - After `let btn = ui.add_sized(...).on_hover_text(tooltip);`, add:
    ```rust
    if btn.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ```

### 2. Duration-scaled tab note bars (`crates/notefy-ui/src/tab.rs`)
- In `paint_badge`:
  - Look up `let ev = find_event(snapshot.events, note.event_id);`.
  - Compute `end_sec`:
    - If `Some(e)` and `e.is_active`: `snapshot.now_sec.max(note.start_sec)` (if `snapshot.now_sec.is_finite()`, else `note.start_sec`).
    - If `Some(e)` and `!e.is_active` and `e.end_sec.is_finite()`: `e.end_sec.max(note.start_sec)`.
    - Otherwise: `note.start_sec`.
  - Compute `x0 = timeline::time_to_x(note.start_sec, view_end_sec, span, canvas_rect)` and `x1 = timeline::time_to_x(end_sec, view_end_sec, span, canvas_rect)`.
  - Compute `w = (x1 - x0).max(theme::TAB_BADGE_MIN_WIDTH)`.
  - Place `rect = Rect::from_min_size(Pos2::new(x0, y - badge_h / 2.0), egui::vec2(w, badge_h))` (left-anchored at `x0` rather than centered on `x0`, matching MIDI note blocks).
  - Cull when `rect.right() < canvas_rect.left() || rect.left() > canvas_rect.right()`.
  - Clip to `canvas_rect`: `let clipped = rect.intersect(canvas_rect);`.
  - Fret label placement when `badge_h >= 9.0`:
    - If `w > theme::TAB_BADGE_MIN_WIDTH + 1.0` and `clipped.left() == rect.left()`:
      draw left-aligned at `Pos2::new(clipped.left() + 4.0, clipped.center().y)` with `Align2::LEFT_CENTER`.
    - Otherwise (minimum-width badge or left-clipped): draw centered at `clipped.center()` with `Align2::CENTER_CENTER`.

### 3. Shared timeline navigation gestures (`crates/notefy-ui/src/timeline.rs`, `viewport.rs`, `tab.rs`)
- Extract a `pub(crate) fn handle_canvas_gestures(...)` in `crates/notefy-ui/src/timeline.rs` (or `viewport.rs`):
  ```rust
  pub(crate) fn handle_horizontal_gestures(
      ui: &egui::Ui,
      response: &egui::Response,
      state: &mut NotefyViewState,
      events: &[NoteEvent],
      canvas_rect: Rect,
      render_now_safe: f64,
      max_ev_end: f64,
      allow_vertical: bool,
  )
  ```
  - When `response.hovered()`:
    - Read `(scroll, modifiers, zoom_delta)` from `ui.input(...)`.
    - Compute `cursor_frac_x` (and `cursor_frac_y` if `allow_vertical`).
    - If `modifiers.ctrl || modifiers.command || modifiers.mac_cmd`: call `apply_horizontal_zoom(state, 1.0 / zoom_delta, cursor_frac_x, render_now_safe, max_ev_end)`.
    - Else: compute `scroll_y` (preferring `scroll.x` when `modifiers.shift && scroll.x.abs() > scroll.y.abs()`). If `allow_vertical`, call `apply_scroll(...)`. If `!allow_vertical` (tab panel), pan horizontally (`apply_horizontal_scroll` or `apply_scroll` with `modifiers.shift = true` so plain wheel & Shift+wheel both pan horizontally rather than scrolling MIDI pitch).
  - When `response.dragged_by(PointerButton::Middle)`:
    - If `allow_vertical`: call `apply_middle_drag(...)`.
    - If `!allow_vertical`: call `apply_middle_drag(state, egui::vec2(drag_delta.x, 0.0), canvas_w, 1.0, render_now_safe, max_ev_end)` so vertical drag on the tab panel does not shift MIDI pitch.
  - When `response.clicked_by(PointerButton::Secondary) && modifiers.ctrl`:
    - Call `apply_zoom_to_fit(state, events, render_now_safe)`.
- In `tab::show`, allocate `let canvas_resp = ui.interact(canvas_rect, Id::new("tab_canvas_gestures"), Sense::click_and_drag());` *before* or *after* painting badges (since badges use their own `Id::new(format!("tab_badge_{}", note.event_id))` with `Sense::click()`, `canvas_resp.hovered()` / `dragged_by(PointerButton::Middle)` / `clicked_by(PointerButton::Secondary)` work cleanly alongside badge primary clicks!).

## Testing Strategy
- Unit tests in `crates/notefy-ui/src/tab.rs` (or `tests.rs` via `tab::` helpers):
  - Verify variant tooltip contains `"Frets X–Y"` and does not contain `"avg"`.
  - Verify hovering variant buttons sets `CursorIcon::PointingHand`.
  - Verify a 2.0 s note renders with width `~ (2.0 / span) * canvas_w`, and a 0.05 s note renders with width `TAB_BADGE_MIN_WIDTH` (`18.0` px).
  - Verify `Ctrl+wheel`, middle-drag, and `Ctrl+Right-Click` over `canvas_rect` update `view_span_sec` and `view_start_sec`.
