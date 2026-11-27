# Tasks: P4C — Host Transport Sync & Phase 4 Integration

## Implementation
- [ ] **4C.1** In `crates/notefy-plugin/src/pipeline.rs`, switch `UiPipeline::new()` to `NoteHistory::new_permanent()` and add `host_playing: AtomicBool` (`host_playing()` / `set_host_playing()`) to `AudioShared`.
- [ ] **4C.2** In `crates/notefy-plugin/src/params.rs`, add `#[id = "sync_transport"] pub sync_transport: BoolParam` (default `false`) and update `NotefyParams` unit tests.
- [ ] **4C.3** In `crates/notefy-plugin/src/settings.rs`, add the `Sync Transport` toggle control using `ParamSetter`.
- [ ] **4C.4** In `crates/notefy-plugin/src/lib.rs`, read `context.transport().playing` in `Plugin::process()`, update `shared.set_host_playing()`, and pause detector emission when `sync_transport` is `true` and `!host_playing` (without resetting history on resume).
- [ ] **4C.5** In `crates/notefy-plugin/src/editor.rs`, sync `state.ui.set_frozen(!state.shared.host_playing(), snapshot.now_sec)` when `sync_transport` is `true`.

## Tests
- [ ] **4C.6** Add unit tests in `crates/notefy-plugin/src/lib.rs` and `crates/notefy-plugin/src/pipeline.rs`:
  - `process_channels_pauses_when_sync_transport_and_not_playing`
  - `process_channels_resumes_without_clearing_history`
  - `pipeline_retains_notes_past_60_seconds`
  - `assert_no_alloc` test still passes with `host_playing` atomic updates.

## Verification
- [ ] **4C.7** `[AGENT]` Run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `scripts/check-isolation.ps1`.
- [ ] **4C.8** `[USER]` Build VST3 (`cargo xtask bundle notefy-plugin --release`), load in FL Studio, enable `Sync Transport`, press Play/Pause in FL Studio and verify Notefy freezes/resumes in sync, notes remain permanently on the board, and FL Studio Piano Roll navigation shortcuts work.

## Definition of Done
All checkboxes ticked, workspace fmt/clippy/tests/isolation pass, and `[USER]` FL Studio Phase 4 checkpoint verified.
