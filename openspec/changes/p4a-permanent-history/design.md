# Design: P4A — Permanent Note History

## Overview
`NoteHistory` in `crates/notefy-dsp/src/history.rs` already skips age expiration when `!self.max_age_sec.is_finite()` (`prune()` checks `self.max_age_sec.is_finite()`). Currently, `NoteHistory::new` clamps `max_age_sec` with `max_age_sec.max(0.0)`, which preserves `f64::INFINITY`, and `VecDeque::with_capacity(max_events.min(4096))` already caps initial allocation to 4096 elements.

## Exact Interface
Add one constructor to `NoteHistory` in `crates/notefy-dsp/src/history.rs`:

```rust
impl NoteHistory {
    /// Creates a history with no time-based expiration and no 512-event FIFO cap.
    pub fn new_permanent() -> Self {
        Self::new(usize::MAX, f64::INFINITY)
    }
}
```

## Edge Cases & Invariants
- `new(usize::MAX, f64::INFINITY)`:
  - `with_capacity(usize::MAX.min(4096))` allocates at most 4096 slots initially and grows organically only as needed.
  - `prune(now_sec)`: `self.max_age_sec.is_finite()` is `false`, so `cutoff` is `None` (`expired = false`), and `self.events.len() > usize::MAX` is always `false`, so `prune()` breaks immediately in O(1).
  - `evict_over_cap()`: `self.events.len() > usize::MAX` is always `false`, so `begin_event` never evicts.
- Real-time safety: `NoteHistory` lives exclusively on the UI thread (`openspec/CONTRACTS.md` §6); `process()` on the audio thread never touches `NoteHistory`.
