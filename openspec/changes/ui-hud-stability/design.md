# Design: ui-hud-stability — Stop HUD Pitch/Tuning Bar Vertical Twitching

## Architectural Context for Implementing Agent

- **Crate isolation:** `crates/notefy-ui` depends on `egui 0.31` and `notefy-dsp` only. Never import `nih_plug`.
- **Single-file ownership:** Edit ONLY `crates/notefy-ui/src/hud.rs`. Do not edit `lib.rs` or `timeline.rs`.

## Exact Changes in `crates/notefy-ui/src/hud.rs`

1. **Add constant at top of `hud.rs`:**
   ```rust
   /// Fixed vertical strip reserved at the top of the HUD center column for chord pills,
   /// preventing the tuning bar from jumping vertically as active voice count changes.
   const PILLS_STRIP_HEIGHT: f32 = 22.0;
   ```

2. **Always reserve the strip in `show_inner` (replacing lines 131–140):**
   ```rust
   // Always reserve the badge strip above the tuning bar so the tuning bar never twitches
   // vertically as polyphonic chord pills appear and disappear.
   let split = (center_rect.top() + PILLS_STRIP_HEIGHT).min(center_rect.bottom());
   let bar_rect_area = Rect::from_min_max(Pos2::new(center_rect.left(), split), center_rect.max);
   let pills_rect = if snapshot.active_notes.len() > 1 {
       Rect::from_min_max(center_rect.min, Pos2::new(center_rect.right(), split))
   } else {
       Rect::NOTHING
   };
   ```

3. **Expose tuning bar rect in `#[cfg(test)]` for regression testing:**
   - Extend `paint_tuning_bar` return type under `#[cfg(test)]` (or return `(Option<Rect>, Option<(Rect, Rect)>)` / helper struct `TuningBarRects { bar: Rect, conf: Option<(Rect, Rect)> }` — choose the smallest clean option):
     - Return `Option<(Rect, Option<(Rect, Rect)>)>` from `paint_tuning_bar`: `None` if `rect.width() < 40.0 || rect.height() < 24.0`, otherwise `Some((bar_rect, conf_rects))`.
   - Extend `#[cfg(test)] pub(crate) struct HudButtonRects` with `pub tuning_bar: Rect` (default `Rect::NOTHING`) and `show_inner` return array `[Rect; 6]` (index `5` = `tuning_bar`).
   - Update `From<[Rect; 6]> for HudButtonRects` in `hud.rs`. (All external callers in `lib.rs` access fields by name, so adding a field to `HudButtonRects` does not break `lib.rs`.)

4. **Verify geometry math at `HUD_HEIGHT = 120.0`:**
   - `inner` shrinks by `8.0` px top/bottom → `inner.height() = 104.0` px.
   - `bar_rect_area.height() = 104.0 - 22.0 = 82.0` px.
   - `bar_h = 18.0_f32.min(82.0 * 0.32) = 18.0` px.
   - With `show_confidence_meter == true`: `stack_h = 18.0 + 6.0 + 14.0 + 13.0 + 6.0 = 57.0` px `<= 82.0` px.
   - `conf_bar` sits at `hud.top() + 93.5..99.5` px, strictly inside `hud` (`0..120`) and below `hud.center().y` (`60.0`), preserving all existing assertions in `crates/notefy-ui/src/lib.rs`.

## Unit Tests in `crates/notefy-ui/src/hud.rs`

Add tests inside `#[cfg(test)] mod tests`:
1. `tuning_bar_and_conf_meter_do_not_shift_across_voice_counts`:
   - Render `show_with_rects` in a headless `egui::Context` at `(900.0, 520.0)` and `(480.0, 300.0)` with `show_confidence_meter = false` and `show_confidence_meter = true`.
   - Compare `rects.tuning_bar` and `rects.conf_bar` across `active_notes = &[]`, `&[C4]`, and `&[C4, E4, G4]`.
   - Assert `(r0.tuning_bar.top() - r3.tuning_bar.top()).abs() < 0.01`, same for `bottom()`, `r1`, and `conf_bar`.
   - Assert `r0.pills == Rect::NOTHING`, `r1.pills == Rect::NOTHING`, `r3.pills != Rect::NOTHING`, and `r3.pills.bottom() <= r3.tuning_bar.top()`.
2. `shrunken_hud_height_does_not_panic`:
   - Render `show_with_rects` inside rects of height `0.0`, `16.0`, and `30.0` with 3 active notes; assert no panic and `rects.tuning_bar == Rect::NOTHING`.
