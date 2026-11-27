# Proposal: P6A — Timeline Note Click Hit-Testing & Selection UI

- **Read first:** `openspec/PLAN.md`, `openspec/CONTRACTS.md` (§5.5)
- **Depends on:** `p5c-clip-import-and-midi-io` (Phase 5 checkpoint)
- **Parallelizable with:** `p6b-audition-ring-and-mixer`
- **Owned Crates / Files:** `crates/notefy-ui/src/{lib.rs,timeline.rs}`

## Why
Users want to click on any rendered note block in the piano-roll timeline to hear its audio played back. `notefy-ui` needs to detect clean left-clicks on note rectangles (distinct from drag/pan/zoom gestures) and emit the clicked `NoteEvent` through `UiActions`.

## What Changes
- **Extend `UiActions` (`crates/notefy-ui/src/lib.rs`):**
  - Add `pub audition_note: Option<NoteEvent>` (default `None`).
- **Note click hit-testing (`crates/notefy-ui/src/timeline.rs`):**
  - On primary pointer release (`clicked_by(PointerButton::Primary)`) when drag distance is `< 4.0 px`, hit-test `event_rect()` against visible events (reverse chronological order so top-most wins).
  - Set `actions.audition_note = Some(*ev)` and record `(ev.id, Instant::now())` in `NotefyViewState` to paint a brief `200 ms` highlight border around the clicked note.
  - Change cursor to `CursorIcon::PointingHand` when hovering over a note block.

**Out of Scope:**
- Guitar tab / fretboard mapping (Iteration 2).
- Audio synthesis, clip slicing, and audio-thread mixing (`p6b-audition-ring-and-mixer`, `p6c-audition-wiring`).

## Capabilities

### New Capabilities
- `note-click-audition-ui`: Left-click hit-testing on timeline note blocks with hover cursor feedback, click highlight, and `UiActions::audition_note` emission.

### Modified Capabilities
<!-- None -->

## Impact
- Modifies `crates/notefy-ui/src/{lib.rs,timeline.rs}` only.
