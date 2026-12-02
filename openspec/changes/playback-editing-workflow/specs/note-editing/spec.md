## ADDED Requirements

### Requirement: Chronological note history editing primitives

`NoteHistory` SHALL support inserting manual notes, updating an existing note's pitch (`midi`) and bounds (`start_sec`, `end_sec`), and allocating unique non-zero IDs. After any edit, notes MUST stay sorted ascending by `start_sec`, `end_sec >= start_sec + 0.020` (`20 ms` min), `midi` in `0..=127`, with no `NaN` or `inf` stored.

#### Scenario: Insert manual note maintains chronological order
- **WHEN** a note with `start_sec = 1.0`, `end_sec = 1.5`, `midi = 60` is inserted into a history containing notes at `0.5 s` and `2.0 s`
- **THEN** the new note is assigned a unique `id > 0`, placed at index `1` between `0.5 s` and `2.0 s`, and `is_active` is `false`

#### Scenario: Updating a note's start time re-sorts the history
- **WHEN** a note at `start_sec = 0.5` is updated to `start_sec = 2.5`, `end_sec = 3.0` while another note exists at `1.0 s`
- **THEN** the history remains sorted ascending by `start_sec` and the updated note moves after the `1.0 s` note

#### Scenario: Invalid or degenerate bounds are sanitized
- **WHEN** an update attempts to set `start_sec = -0.5` or `end_sec < start_sec + 0.020` or `start_sec = NaN`
- **THEN** `start_sec` is clamped to `>= 0.0`, `end_sec` is clamped to `>= start_sec + 0.020`, and non-finite inputs are rejected without corrupting existing notes

### Requirement: Piano roll note creation, movement, and resizing

In the MIDI piano roll view, the system SHALL allow creating, moving, and resizing completed notes with primary mouse gestures while preserving existing right-click deletion, middle-drag panning, and wheel zoom/scroll. Resizing MUST enforce a minimum note duration of `20 ms` (`0.020 s`) and `start_sec >= 0.0`. Moving or creating a note MUST audition the resulting pitch on completion.

#### Scenario: Create a note by primary click or drag on empty piano roll space
- **WHEN** the user primary-clicks (or primary-drags horizontally) on empty piano roll canvas at time `t >= 0.0` and MIDI row `m`
- **THEN** a new note is created at MIDI pitch `m` starting at `t`, with duration `max(drag_duration, 0.25 s)` (or `0.25 s` on a simple click with drag `< 4 px`), `avg_cents = 0.0`, `confidence = 1.0`, and is auditioned

#### Scenario: Move a note in time and pitch by dragging its body
- **WHEN** the user drags the interior of an existing note (more than `6 px` from its left and right edges) by `(dx, dy)` pixels
- **THEN** the note's `start_sec` and `end_sec` shift by the corresponding time delta (preserving duration, clamped so `start_sec >= 0.0`), its `midi` updates to the row under the pointer (clamped to `21..=108` or visible range `0..=127`), and releasing auditions the new pitch

#### Scenario: Resize a note from its left or right edge
- **WHEN** the user hovers within `6 px` of a note's left or right edge (on notes wider than `14 px`) and drags horizontally
- **THEN** the cursor changes to a horizontal resize icon, dragging the right edge updates `end_sec` clamped to `>= start_sec + 0.020`, and dragging the left edge updates `start_sec` clamped to `[0.0, end_sec - 0.020]`

#### Scenario: Narrow note prioritizes move over resize
- **WHEN** a note's rendered width is `<= 14 px` and the user drags it
- **THEN** the drag moves the note rather than collapsing it via edge resize

#### Scenario: Active live-recording notes cannot be edited
- **WHEN** a note has `is_active == true` (currently being recorded)
- **THEN** primary drag and edge resize ignore it and do not mutate it

### Requirement: Guitar tablature note creation, movement, resizing, fret adjustment, and deletion

In the Guitar Tab view, users SHALL be able to create, move, resize, adjust frets, and delete completed notes. Vertical drag across strings MUST keep the fret number and set `midi = (open_midi(target_string) + fret).min(127)`. Clicking empty string space MUST create a fret `0` note. While selected, `ArrowUp`/`+` and `ArrowDown`/`-` MUST adjust fret within `0..=max_fret`, and right-click MUST delete.

#### Scenario: Create an open-string note in Guitar Tab
- **WHEN** the user primary-clicks empty space near string `s` at time `t >= 0.0` in the Guitar Tab view
- **THEN** a new note is created with `midi = profile.strings[s]`, `start_sec = t`, `end_sec = t + 0.25`, `avg_cents = 0.0`, `confidence = 1.0`, selected in the tab view, and auditioned

#### Scenario: Drag a tab note vertically to another string keeping the same fret
- **WHEN** a note on string `s_old` at fret `f` is dragged vertically onto string `s_new`
- **THEN** the note's MIDI pitch updates to `(profile.strings[s_new] + f).min(127)`, its duration is preserved, the piano roll reflects the updated pitch immediately, and releasing auditions the new pitch

#### Scenario: Drag a tab note horizontally and resize its edges
- **WHEN** a user drags a tab note's interior horizontally or drags within `6 px` of its left/right edges (when width `> 14 px`)
- **THEN** the note's `start_sec` and/or `end_sec` update with the same `start_sec >= 0.0` and `end_sec - start_sec >= 0.020` invariants as the piano roll

#### Scenario: Adjust fret of a selected tab note via keyboard
- **WHEN** a tab note at fret `f` is selected (no text input focused) and the user presses `ArrowUp`/`+` or `ArrowDown`/`-`
- **THEN** the fret increments/decrements within `0..=profile.max_fret`, updating `midi` to `open_midi(string) + new_fret`, and auditions the new pitch

#### Scenario: Right-click deletes a tab note
- **WHEN** the user right-clicks a completed tab note badge
- **THEN** the corresponding `NoteEvent` is removed from `NoteHistory` and disappears from both the Guitar Tab and Piano Roll views

#### Scenario: Fret adjustment out of instrument range is clamped
- **WHEN** a note is at fret `0` and the user presses `-`, or at `profile.max_fret` and the user presses `+`
- **THEN** the fret remains clamped within `0..=profile.max_fret` and no panic or invalid MIDI pitch occurs
