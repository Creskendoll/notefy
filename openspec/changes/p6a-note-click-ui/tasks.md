# Tasks: P6A — Timeline Note Click Hit-Testing & Selection UI

## Implementation
- [x] **6A.1** In `crates/notefy-ui/src/lib.rs`, add `pub audition_note: Option<NoteEvent>` to `UiActions` and `last_clicked: Option<(u64, Instant)>` to `NotefyViewState`.
- [x] **6A.2** In `crates/notefy-ui/src/timeline.rs`, implement `hit_test_note()` using `event_rect()`, emit `audition_note` on primary click, show `PointingHand` hover cursor, and paint a `200 ms` click highlight border.

## Tests
- [x] **6A.3** Add unit tests in `crates/notefy-ui/src/lib.rs`:
  - `clicking_note_block_emits_audition_note`
  - `clicking_empty_canvas_emits_none`
  - `middle_drag_over_note_does_not_emit_audition_note`

## Verification
- [x] **6A.4** `[AGENT]` Run `cargo fmt --check`, `cargo clippy -p notefy-ui --all-targets -- -D warnings`, and `cargo test -p notefy-ui`.

## Definition of Done
All checkboxes ticked, `notefy-ui` tests/clippy/fmt pass on branch `p6a-note-click-ui`, and `notefy-ui` remains free of audio/plugin dependencies.
