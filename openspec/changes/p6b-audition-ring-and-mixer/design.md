# Design: P6B — Lock-Free Note Audition Ring & Audio-Thread Mixer

## Exact Interface (`crates/notefy-plugin/src/audition.rs`)
```rust
pub const AUDITION_RING_CAPACITY: usize = 65_536;

pub struct AuditionPlayer {
    pending: Vec<f32>,
    cursor: usize,
}

impl AuditionPlayer {
    pub fn new() -> Self;
    pub fn trigger(
        &mut self,
        event: NoteEvent,
        clip: Option<&LoadedClip>,
        host_sample_rate: f32,
        a4_hz: f32,
    );
    pub fn pump(&mut self, tx: &mut rtrb::Producer<f32>);
    pub fn is_playing(&self) -> bool;
}
```

## Audio-Thread Mixer (`crates/notefy-plugin/src/lib.rs`)
- `NotefyPlugin` holds `audition_rx: rtrb::Consumer<f32>` and `audition_tx: Option<rtrb::Producer<f32>>` (taken in `Plugin::editor()`, same pattern as `consumer.take()`).
- In `process_channels()`:
  - Drain up to `n_samples` from `self.audition_rx`:
    ```rust
    let n = channels.first().map_or(0, |c| c.len());
    for i in 0..n {
        if let Ok(s) = self.audition_rx.pop() {
            for ch in channels.iter_mut() {
                if let Some(out) = ch.get_mut(i) {
                    *out += s;
                }
            }
        } else {
            break;
        }
    }
    ```
  - Runs even when `!editor_open` or transport is paused, so any already-queued tail finishes cleanly without cutting off.
- Note: `NotefyPlugin::process_buffer` passes `buffer.as_slice()` (mutable) for the audition mix while keeping pitch analysis read-only.
