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

- Primary note readout: use `snapshot.active_note.or_else(|| snapshot.active_notes.first().copied())` for the large note name, frequency, and cents tuning bar.
- When `snapshot.active_notes.len() > 1`:
  - Render a horizontal row of compact pill badges (`egui::Frame` / rounded label with `theme::NOTE_ACTIVE_FILL` border) showing `midi_to_label(n.midi, snapshot.accidental_style)` for each `n` in `snapshot.active_notes` (up to `MAX_VOICES = 8`), placed directly beside or below the primary note label inside the HUD bar.
- When `snapshot.active_notes.len() <= 1`:
  - Render the exact existing single-note HUD without extra pills.

## Pinned Timeline Bounds (`crates/notefy-ui/src/timeline.rs`)

Update `max_event_end(events: &[NoteEvent], render_now: f64) -> f64`:
```rust
pub(crate) fn max_event_end(events: &[NoteEvent], render_now: f64) -> f64 {
    let render_now = finite_or(render_now, 0.0);
    let mut max_end = 0.0_f64;
    for ev in events {
        let end = if ev.is_active {
            render_now
        } else {
            finite_or(ev.end_sec, 0.0)
        };
        if end > max_end {
            max_end = end;
        }
    }
    max_end
}
```

## Preview Example (`crates/notefy-ui/examples/preview.rs`)

- Add `P` keyboard shortcut to toggle a polyphonic chord demo (e.g. C4-E4-G4 triad + sustained bass note) so the polyphonic HUD and overlapping piano-roll blocks can be visually inspected with `cargo run -p notefy-ui --example preview`.
