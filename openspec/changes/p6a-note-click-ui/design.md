# Design: P6A — Timeline Note Click Hit-Testing & Selection UI

## `UiActions` Addition (`crates/notefy-ui/src/lib.rs`)
```rust
pub struct UiActions {
    pub clear_history: bool,
    pub toggle_accidental_style: bool,
    pub export_midi: bool,
    pub open_audio: bool,
    pub dropped_audio: Option<DroppedAudio>,
    pub audition_note: Option<NoteEvent>,
}
```
- Note: `NoteEvent` is `Copy + PartialEq` (`Eq` is not derived on `NoteEvent` because of `f64`/`f32` fields, so `UiActions` derives `Debug, Default, Clone, PartialEq` instead of `Eq`).

## Hit-Testing (`crates/notefy-ui/src/timeline.rs`)
- `timeline::show(...)` returns `Option<NoteEvent>` (or mutates `&mut UiActions`).
- Use `Sense::click_and_drag()` on the timeline canvas `Rect`.
- On `response.clicked_by(egui::PointerButton::Primary)`:
  - Check `if let Some(pos) = response.interact_pointer_pos()`:
  - Iterate `visible_events(...).iter().rev()` and compute `event_rect(...)`.
  - First `Some(r)` with `r.contains(pos)` sets `audition_note = Some(*ev)` and stores `state.last_clicked = Some((ev.id, Instant::now()))`.
- While `response.hovered()` and `hover_pos` is inside any `event_rect`, set `ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand)`.
- Paint a `1.5 px` bright highlight stroke around `ev.id` if `last_clicked` is within `200 ms`.
