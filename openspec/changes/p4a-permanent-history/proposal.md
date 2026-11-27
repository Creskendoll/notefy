# Proposal: P4A — Permanent Note History

- **Read first:** `openspec/PLAN.md`, `openspec/CONTRACTS.md` (§5.4, §7)
- **Depends on:** `p3a-host-parameters`, `p3b-docs-and-packaging` (current `main`)
- **Parallelizable with:** `p4b-timeline-navigation`
- **Owned Crates / Files:** `crates/notefy-dsp/src/history.rs` (only; do not edit `Cargo.toml`, `lib.rs`, or `types.rs`)

## Why
`NoteHistory` currently bounds retention to 512 events and 60 seconds (`new(512, 60.0)`), causing older captured notes to disappear from the board as audio time advances. Users want captured notes to remain permanently on the board until explicitly cleared or replaced.

## What Changes
- Add `NoteHistory::new_permanent()` (or `NoteHistory::new(usize::MAX, f64::INFINITY)`) so time-based pruning and the 512-event FIFO cap are disabled when permanent retention is selected.
- Update `NoteHistory::prune(&mut self, now_sec: f64)` and `evict_over_cap(&mut self)` to treat non-finite `max_age_sec` (`f64::INFINITY`) as "never expire by time" and `max_events == usize::MAX` as "no event count cap", while keeping `NoteHistory::new(max_events, max_age_sec)` 100% backward-compatible for bounded callers and existing tests.
- Keep explicit `clear()` (drops completed events, retains active) and `reset()` (drops all events) as the sole removal paths.

**Out of Scope:**
- Guitar tab / fretboard mapping (Iteration 2).
- Timeline UI navigation (`p4b-timeline-navigation`) and plugin pipeline wiring (`p4c-transport-sync`).
- Disk persistence across DAW project save/reload.

## Capabilities

### New Capabilities
- `permanent-note-history`: `NoteHistory` supports unbounded time and event-count retention so captured notes stay on the board indefinitely until explicitly cleared or reset.

### Modified Capabilities
<!-- None: openspec/specs/ has no existing specs. -->

## Impact
- Modifies `crates/notefy-dsp/src/history.rs` only.
- Existing `NoteHistory::new(max_events, max_age_sec)` signature and behavior remain unchanged.
