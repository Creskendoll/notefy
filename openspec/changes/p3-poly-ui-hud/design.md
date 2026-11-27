# Design: p3 — Polyphonic UI HUD & Timeline

## Architectural Context for Implementing Agent

- **Crate isolation:** `crates/notefy-ui` depends on `egui 0.31` + `notefy-dsp` (`eframe 0.31` dev-dep for `examples/preview.rs` only). **NEVER** import `nih_plug` in `notefy-ui`.

## Pinned Interface (`crates/notefy-ui/src/lib.rs`)

Add `pub active_notes: &'a [NoteInfo]` to `VisualizerSnapshot<'a>`:
```rust
pub struct VisualizerSnapshot<'a> {
    pub current_pitch: Option<PitchEstimate>,
    pub active_note: Option<NoteInfo>,
    /// All currently sounding notes, sorted ascending by `midi`. Empty when silent.
    pub active_notes: &'a [NoteInfo],
    pub events: &'a [NoteEvent],
    pub now_sec: f64,
    pub sample_rate: f32,
    pub accidental_style: AccidentalStyle,
    pub window_sec: f32,
}
```
Also update `crates/notefy-plugin/src/pipeline.rs` (`VisualizerSnapshot { ..., active_notes: &[] }`) so `cargo test --workspace` compiles cleanly at this checkpoint.

## Pinned HUD Behavior (`crates/notefy-ui/src/hud.rs`)

- Primary note resolution: in **both** `paint_note_readout` and `paint_tuning_bar`, resolve the primary note with `let primary = snapshot.active_note.or_else(|| snapshot.active_notes.first().copied());`.
- **When `snapshot.active_notes.len() > 1` (painter-based pills inside `center_rect`):**
  - Keep `theme::HUD_HEIGHT` (`120.0`) and `left_rect` / `right_rect` unchanged.
  - Split `center_rect` vertically: reserve a top `22.0 px` strip (`pills_rect`) for chord badges and pass the remaining lower `center_rect` (`bar_rect_area`) to `paint_tuning_bar`.
  - Paint up to `MAX_VOICES` (`8`) compact rounded pill badges left-to-right inside `pills_rect` using `&egui::Painter` directly (matching the rest of `hud.rs`):
    - Label text: `midi_to_label(n.midi, snapshot.accidental_style)` with `FontId::monospace(11.0)` and `theme::TEXT`.
    - Pill padding: `6.0 px` horizontal, `2.0 px` vertical, `4.0 px` gap between pills.
    - Background: `painter.rect_filled(pill_rect, CornerRadius::same(4), theme::BG)`.
    - Border: `painter.rect_stroke(pill_rect, CornerRadius::same(4), Stroke::new(1.0, theme::ACTIVE_NOTE), StrokeKind::Inside)`.
    - Stop painting further pills if `cursor_x + pill_w > pills_rect.right()` so badges never overflow or clip outside `center_rect`.
- **When `snapshot.active_notes.len() <= 1`:**
  - Do not split `center_rect`; render the exact existing single-note HUD without pills.

## Pinned Timeline Bounds & Visibility (`crates/notefy-ui/src/timeline.rs`)

1. Update `max_event_end(events: &[NoteEvent], render_now: f64) -> f64`:
```rust
pub(crate) fn max_event_end(events: &[NoteEvent], render_now: f64) -> f64 {
    let render_now = finite_or(render_now, 0.0);
    let mut max_end = 0.0_f64;
    for ev in events {
        let end = if ev.is_active {
            render_now
        } else {
            let e = finite_or(ev.end_sec, 0.0);
            let s = finite_or(ev.start_sec, 0.0);
            e.max(s)
        };
        if end > max_end {
            max_end = end;
        }
    }
    max_end.max(0.0)
}
```

2. Update `visible_events(ev: &[NoteEvent], view_end_sec: f64, view_span_sec: f32) -> &[NoteEvent]`:
   - `start_sec` is chronological, so keep `let end_idx = ev.partition_point(|e| e.start_sec.is_finite() && e.start_sec <= view_end_sec);`.
   - With overlapping polyphonic notes, `end_sec` is **not** monotonic (a long sustained bass note can precede shorter completed notes), so `partition_point` on `end_sec` is invalid and can hide sustained notes.
   - Replace the second `partition_point` with a linear scan from the start of `&ev[..end_idx]` to find the first event overlapping `t_min`:
     ```rust
     let start_idx = ev[..end_idx]
         .iter()
         .position(|e| e.is_active || (e.end_sec.is_finite() && e.end_sec.max(e.start_sec) >= t_min))
         .unwrap_or(end_idx);
     &ev[start_idx..end_idx]
     ```
   - `timeline::show` and `auto_frame` already check `eff_end < t_min` per event, so returning the tightest contiguous slice containing all overlapping events is both exact and O(N) worst-case.

## Preview Example (`crates/notefy-ui/examples/preview.rs`)

- Add `P` keyboard shortcut and `--poly` CLI flag to toggle a polyphonic chord demo (C4-E4-G4 triad + sustained C3 bass note) so the polyphonic HUD and overlapping piano-roll blocks can be visually inspected interactively or via `cargo run -p notefy-ui --example preview -- --poly --screenshot target/preview_poly.png`.
