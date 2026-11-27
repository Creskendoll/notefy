# Spec Delta: note-click-audition-ui

## Purpose

Enables clicking any note block on the timeline canvas to request audio playback of that note without interfering with panning, zooming, or context actions.

## ADDED Requirements

### Requirement: Clicking a note block emits audition_note
When the user left-clicks a rendered `NoteEvent` block (with pointer movement `< 4.0 px`), `NotefyUi::show()` SHALL emit `UiActions::audition_note = Some(event)`.

#### Scenario: Left-clicking inside a note block selects that note
- **WHEN** a `NoteEvent` with `id = 7, midi = 69` is visible at screen position `(cx, cy)` and the user clicks `(cx, cy)` with the primary mouse button
- **THEN** `UiActions::audition_note` SHALL be `Some(ev)` with `ev.id == 7`

#### Scenario: Clicking empty canvas leaves audition_note None
- **WHEN** the user left-clicks empty timeline background where no `event_rect` contains the pointer
- **THEN** `UiActions::audition_note` SHALL be `None`

#### Scenario: Middle-mouse drag does not emit audition_note
- **WHEN** the user drags with the middle mouse button across a note block
- **THEN** `UiActions::audition_note` SHALL be `None`
