# Tasks: P6C — Note Audition End-to-End Wiring & Final Checkpoint

## Implementation
- [ ] **6C.1** In `crates/notefy-plugin/src/pipeline.rs`, add `audition_tx: Option<rtrb::Producer<f32>>`, `audition_player: AuditionPlayer`, `set_audition_tx()`, `trigger_audition(NoteEvent)`, and `pump_audition()`.
- [ ] **6C.2** In `crates/notefy-plugin/src/editor.rs` (and `lib.rs` `Plugin::editor()` call site), pass `audition_tx` to `editor::create`, call `pipeline.trigger_audition(ev)` on `actions.audition_note`, and call `pipeline.pump_audition()` each frame.

## Tests
- [ ] **6C.3** Add end-to-end test in `crates/notefy-plugin/src/lib.rs` / `pipeline.rs`:
  - `clicking_note_triggers_audition_through_process_channels` (both with and without `LoadedClip`).

## Verification
- [ ] **6C.4** `[AGENT]` Run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `scripts/check-isolation.ps1`.
- [ ] **6C.5** `[USER]` Run standalone (`cargo run -p notefy-plugin --release`) and VST3 in FL Studio: click both live-captured notes and dropped-clip notes and verify audible, click-free playback.

## Definition of Done
All checkboxes ticked, workspace fmt/clippy/tests/isolation pass, and `[USER]` Phase 6 final checkpoint verified.
