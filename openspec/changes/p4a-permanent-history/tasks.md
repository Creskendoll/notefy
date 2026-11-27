# Tasks: P4A — Permanent Note History

## Implementation
- [ ] **4A.1** In `crates/notefy-dsp/src/history.rs`, add `pub fn new_permanent() -> Self` returning `Self::new(usize::MAX, f64::INFINITY)`.
- [ ] **4A.2** Verify `prune()` and `evict_over_cap()` in `crates/notefy-dsp/src/history.rs` handle `f64::INFINITY` and `usize::MAX` in O(1) without panics or overflow.

## Tests
- [ ] **4A.3** Add unit tests in `crates/notefy-dsp/src/history.rs`:
  - `permanent_history_never_prunes_by_time`: insert 100 events, call `prune(86_400.0)` and `prune(f64::NAN)`, assert all 100 remain.
  - `permanent_history_retains_more_than_512_events`: insert 10,000 events, call `prune(10_000.0)`, assert `len() == 10_000` and first event is preserved.
  - `permanent_history_clear_and_reset`: verify `clear()` keeps active event only and `reset()` empties all events.

## Verification
- [ ] **4A.4** `[AGENT]` Run `cargo fmt --check`, `cargo clippy -p notefy-dsp --all-targets -- -D warnings`, and `cargo test -p notefy-dsp`.

## Definition of Done
All checkboxes ticked, `notefy-dsp` tests/clippy/fmt pass on branch `p4a-permanent-history`, and no files outside `crates/notefy-dsp/src/history.rs` were modified (per `openspec/PLAN.md`).
