# Design: P4C — Host Transport Sync & Phase 4 Integration

## AudioShared Additions (`crates/notefy-plugin/src/pipeline.rs`)
```rust
pub struct AudioShared {
    pub sample_rate_bits: AtomicU32,
    pub reset_epoch: AtomicU32,
    pub dropped_frames: AtomicU32,
    pub host_playing: AtomicBool, // default true
}
```
- `pub fn host_playing(&self) -> bool` (`Ordering::Acquire`)
- `pub fn set_host_playing(&self, playing: bool)` (`Ordering::Release`)

## Parameter & Settings (`params.rs`, `settings.rs`)
- `NotefyParams`:
  ```rust
  #[id = "sync_transport"]
  pub sync_transport: BoolParam, // BoolParam::new("Sync Transport", false)
  ```
- `settings::show()`: add `Sync` toggle checkbox/button bound via `ParamSetter` (`setter.begin_set_parameter`, `set_parameter`, `end_set_parameter`).

## Audio Thread (`crates/notefy-plugin/src/lib.rs`)
- In `Plugin::process(buffer, _aux, context)`:
  - Read `let host_playing = context.transport().playing;`
  - Update `self.shared.set_host_playing(host_playing);`
  - Pass `host_playing` into `process_buffer(buffer, host_playing)` -> `process_channels(channels, is_open, host_playing)`.
  - If `self.params.sync_transport.value() && !host_playing`: return early (do not push new estimates; keep `was_editor_open = true` so resuming transport does not reset history!).
  - When `sync_transport` is `true` and `host_playing` transitions `false -> true`, simply resume pushing samples without calling `bump_epoch()` so existing notes stay on the board.

## UI Thread (`crates/notefy-plugin/src/editor.rs`)
- Each frame before `state.ui.show(ui, &snapshot)`:
  ```rust
  let sync = state.params.sync_transport.value();
  if sync {
      let playing = state.shared.host_playing();
      state.ui.set_frozen(!playing, snapshot.now_sec);
  }
  ```
- Real-time safety: `process_channels()` only performs atomic loads/stores (`BoolParam::value()`, `AtomicBool::store`) — zero allocations, zero locks, verified by `assert_no_alloc`.
