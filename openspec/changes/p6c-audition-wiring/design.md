# Design: P6C — Note Audition End-to-End Wiring & Final Checkpoint

## Wiring (`crates/notefy-plugin/src/editor.rs`, `pipeline.rs`)
- `editor::create(params, shared, consumer, audition_tx)` stores `audition_tx: rtrb::Producer<f32>` and `audition_player: AuditionPlayer` inside `EditorUserState` (protected by the UI-only `Mutex` alongside `UiPipeline`, or inside `UiPipeline` itself).
- Placing `audition_player` and `audition_tx` inside `UiPipeline` (via `UiPipeline::trigger_audition(&mut self, ev: NoteEvent)` and `UiPipeline::pump_audition(&mut self)`) keeps `editor.rs` minimal and allows headless unit testing of the full `pipeline -> audition_tx -> process_channels` flow!
- In `editor.rs`:
  ```rust
  if let Some(ev) = actions.audition_note {
      pipeline.trigger_audition(ev);
  }
  pipeline.pump_audition();
  ```
