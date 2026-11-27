# Design: P4B — Timeline Navigation, Growing Board & FL Studio Keybinds

## State Additions (`NotefyViewState` in `crates/notefy-ui/src/lib.rs`)
```rust
pub(crate) struct NotefyViewState {
    pub(crate) frozen: bool,
    pub(crate) frozen_now_sec: f64,
    pub(crate) view: (f32, f32),
    pub(crate) manual_view: bool,
    pub(crate) view_start_sec: f64,
    pub(crate) view_span_sec: f32,      // default 10.0, clamped 0.5..=3600.0
    pub(crate) follow_live: bool,       // default true
    pub(crate) last_param_window_sec: f32,
}
```
- Syncing `snapshot.window_sec` (from Settings slider): only overwrite `view_span_sec` when `(snapshot.window_sec - last_param_window_sec).abs() > 1e-3`, so interactive `Ctrl+Wheel` zooming is not overwritten every frame by the plugin parameter.

## Public API Additions (`NotefyUi` in `crates/notefy-ui/src/lib.rs`)
```rust
impl NotefyUi {
    pub fn set_frozen(&mut self, frozen: bool, now_sec: f64);
    pub fn set_follow_live(&mut self, follow: bool);
}
```

## Coordinate Mapping (`crates/notefy-ui/src/timeline.rs`)
- `view_end_sec = view_start_sec + view_span_sec as f64`.
- `time_to_x(t, view_end_sec, view_span_sec, rect)` continues to map `t == view_end_sec` to `rect.right()` and `t == view_start_sec` to `rect.left()`.
- `visible_events(ev, view_end_sec, view_span_sec)` already slices `[view_end_sec - view_span_sec, view_end_sec]` in O(log N)!
- `total_duration_sec`:
  ```rust
  let max_ev_end = snapshot.events.last().map_or(0.0, |e| {
      if e.is_active { render_now } else { e.end_sec.max(e.start_sec) }
  });
  let total_duration_sec = render_now.max(max_ev_end).max(state.view_span_sec as f64);
  ```
- When `state.follow_live && !state.frozen`:
  `state.view_start_sec = (render_now - state.view_span_sec as f64).max(0.0);`
- Otherwise `state.view_start_sec` is clamped to `[0.0, (total_duration_sec - state.view_span_sec as f64).max(0.0)]`.

## FL Studio Navigation Constants (`crates/notefy-ui/src/theme.rs`)
- `MIN_WINDOW_SEC: f32 = 0.5`
- `MAX_WINDOW_SEC: f32 = 3600.0`
- `MIN_VISIBLE_SEMITONES: f32 = 8.0` (lowered from 24.0 for vertical zoom; `AUTO_FRAME` still uses `AUTO_FRAME_MIN_SEMITONES = 24.0`)
- `MAX_VISIBLE_SEMITONES: f32 = 87.0` (`MIDI_MAX - MIDI_MIN`)
- `H_ZOOM_IN_FACTOR: f32 = 0.85`, `H_ZOOM_OUT_FACTOR: f32 = 1.18`
- `H_SCROLL_FRACTION: f64 = 0.10`
- `SCROLLBAR_HEIGHT: f32 = 12.0`

## Input Handling (`timeline.rs`)
0. **Actual egui 0.31 event path (important):** `Ctrl/Cmd + Wheel` is routed to egui's separate
   zoom channel (`InputState::zoom_delta()`), so `smooth_scroll_delta` stays **zero** for Ctrl.
   Reading only `smooth_scroll_delta.y` would silently never zoom. The timeline must read
   `zoom_delta()` for Ctrl. egui also folds `Shift + Wheel` into `smooth_scroll_delta.x` (y is
   zeroed), so shift pan reads `x`. Reading `zoom_delta` does **not** touch global UI zoom
   (egui 0.31 only changes `pixels_per_point` for keyboard zoom shortcuts).
1. `Scroll`:
   - Ctrl/Cmd (`modifiers.ctrl/command/mac_cmd`) → Playlist-style horizontal compression: if
     `zoom_delta != 1`, `apply_horizontal_zoom(state, 1.0 / zoom_delta, cursor_frac_x, ...)`.
     Wheel **down** (`zoom_delta < 1`) → factor > 1 → span grows (more seconds, narrower blocks);
     wheel **up** (`zoom_delta > 1`) → factor < 1 → span shrinks (zoom in). Cursor timestamp is
     anchored via `zoom_horizontal_at`; span clamped `[MIN_WINDOW_SEC, MAX_WINDOW_SEC]`, start
     clamped `[0, max_start]`; `follow_live = false`. (`apply_scroll`'s Ctrl branch keeps the
     `H_ZOOM_IN_FACTOR`/`H_ZOOM_OUT_FACTOR` mapping for direct/unit use.)
   - `modifiers.alt` → `zoom_vertical_at(cursor_y_frac, factor)` from `smooth_scroll_delta.y`, `manual_view = true`
   - `modifiers.shift` → horizontal pan with the egui-normalized `smooth_scroll_delta.x` (fallback `y`),
     `pan_horizontal(-delta_steps * H_SCROLL_FRACTION * view_span_sec)`, `follow_live = false`
   - no modifier → `apply_vertical_scroll(smooth_scroll_delta.y)`, `manual_view = true`

   **Regression test:** drive real `egui::Event::MouseWheel` (Ctrl, `MouseWheelUnit::Line`, both
   `delta.y` signs) through `NotefyUi::show`/`timeline::show` and assert span grows (down) / shrinks
   (up), the live-edge timestamp stays anchored, vertical `view` is unchanged, and
   `last_param_window_sec` (the persisted parameter) is untouched.
2. `Middle Mouse Drag` (`response.dragged_by(PointerButton::Middle)`):
   - Horizontal delta `-drag_delta.x / rect.width() * view_span_sec` (`follow_live = false`)
   - Vertical delta `drag_delta.y / row_h` (`manual_view = true`)
3. `Ctrl + Right-Click` (`response.clicked_by(PointerButton::Secondary) && modifiers.ctrl`):
   - Fit `[min_start, max_end]` horizontally (with 5% padding, clamped `0.5..=3600.0`) and `[min_midi - 2, max_midi + 2]` vertically.
4. Keyboard (when canvas or window has focus and no text input is active):
   - `Home` → `view_start_sec = 0.0; follow_live = false`
   - `End` → `follow_live = true`
   - `ArrowLeft` / `ArrowRight` → pan `±5%` of `view_span_sec`
   - `Ctrl + Plus/Equals` / `Ctrl + Minus` → horizontal zoom in/out at center.
