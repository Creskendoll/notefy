# Spec Delta

## Purpose

Defines panic-free, modifier-safe, 60fps-scalable Guitar Tab, Instrument Editor, Timeline, and HUD behavior in `notefy-ui`.

## ADDED Requirements

### Requirement: Guitar Tab panic-free drag and reliable drag release
Guitar Tab drag previews and keyboard edits SHALL guard `profile.strings.is_empty()` and clamp or cancel out-of-bounds `string_idx` values. An active tab drag SHALL end whenever `!pointer.primary_down() || pointer.button_released(Primary)` and read pointer coordinates via `interact_pos().or(latest_pos()).or(hover_pos())`.

#### Scenario: Shrinking from 6-string guitar to 4-string bass mid-drag does not panic
- **WHEN** a drag begins on string index `5` of a 6-string guitar and the next frame renders with a 4-string bass profile while the pointer is outside the window
- **THEN** `tab::show` completes without panicking and cancels or clamps the drag cleanly

#### Scenario: Releasing primary mouse button outside window ends tab drag
- **WHEN** a fret badge drag starts inside the tab canvas and the next frame reports `primary_down == false` with `hover_pos == None`
- **THEN** `edit_state.drag` transitions to `None` and subsequent pointer movement does not drag the note

### Requirement: Guitar Tab shortcuts and pointer navigation do not conflict
Guitar Tab keyboard fret adjustments (`+`/`=`/`-`) SHALL fire ONLY when `!modifiers.ctrl && !modifiers.command && !modifiers.alt` so `Ctrl+Plus`/`Ctrl+Minus` timeline zoom never mutates note pitch. `Ctrl+Right-Click` over a fret badge SHALL trigger `apply_zoom_to_fit` and MUST NOT emit `delete_note_id`. Wheel zoom/scroll (`Ctrl+Wheel`, `Shift+Wheel`) and middle-drag panning SHALL work identically whether the pointer is over a fret badge or empty tab canvas.

#### Scenario: Ctrl+Plus zooms timeline without editing selected tab note
- **WHEN** a Guitar Tab fret badge is selected and `Ctrl + Plus` is pressed
- **THEN** `actions.note_edit` is `None` and the selected note's pitch is unchanged

#### Scenario: Ctrl+Right-Click over fret badge zooms to fit without deleting
- **WHEN** the pointer hovers a completed fret badge and `Ctrl + Right-Click` is pressed
- **THEN** `actions.delete_note_id` is `None` and the viewport zooms to fit

#### Scenario: Wheel scroll over fret badge zooms or pans timeline
- **WHEN** the pointer hovers a fret badge and `Ctrl + Wheel` or `Shift + Wheel` is scrolled
- **THEN** the timeline viewport zooms or pans identically to scrolling over empty tab canvas

### Requirement: Instrument Editor prompt resets on switch and cancels on Escape
Switching the selected instrument or clicking `Delete` in the Instrument Editor SHALL reset `instrument_editor.prompt = NamePrompt::None` and `instrument_editor.error = None`. Pressing `Escape` while the `SaveAsNew` or `Rename` `TextEdit` is active (`has_focus() || lost_focus()`) SHALL cancel the prompt immediately.

#### Scenario: Switching instrument closes open Rename prompt
- **WHEN** the Rename prompt is open on a custom instrument and the user selects a different instrument
- **THEN** `instrument_editor.prompt` resets to `NamePrompt::None` and no `RenameCustom` action is emitted for the new instrument

#### Scenario: Pressing Escape cancels Rename prompt in egui 0.31
- **WHEN** the Rename `TextEdit` has focus and `Key::Escape` is pressed
- **THEN** `instrument_editor.prompt` becomes `NamePrompt::None` on that frame

### Requirement: Guitar Tab 60fps culling and cached lookups
Guitar Tab rendering SHALL cull `variant.notes` to `[view_start_sec, view_end_sec]` before painting, resolve `NoteEvent` lookups via an index map cached in `TabCache::update` (eliminating O(N²) fallback scans when IDs are unsorted), precompute `(min_fret, max_fret)` per variant in `TabCache::update`, use tuple `Id::new(("tab_badge", note.event_id))` (zero string allocation), compute hover tooltips lazily, and expire `edit_state.pending_created` after one frame.

#### Scenario: 2,000-note clip with out-of-order manual note renders without O(N²) lookup
- **WHEN** `2_000` notes plus a manually inserted note at `t = 0.0` (ID `2_001`) are rendered with a 10 s viewport window
- **THEN** `tab::show` paints only visible notes and resolves every visible note in `O(1)` via the cached index map

### Requirement: Timeline tiny-height ruler, long-span gridlines, and drag/delete guards
`timeline::show_without_scrollbar` SHALL always render the `22.0 px` ruler and corner `[|<][▶]` buttons, gating only the canvas on `show_piano && avail.y > 1.0`. Grid lines SHALL use `ruler_tick_step` across spans `<= 3600.0 s`. Right-click delete SHALL ignore `is_active` notes; drag release SHALL verify event existence and sanitize bounds with `MIN_EDIT_NOTE_SEC`; `NotefyUi::show` SHALL compute `max_event_end` once per frame.

#### Scenario: Tiny height with show_piano=true still renders ruler and play button
- **WHEN** `show_without_scrollbar` renders with `show_piano == true` and total height `23.0 px` (`avail.y <= 1.0` after ruler)
- **THEN** `last_ruler_rect.height() == 22.0` and `last_play_rect.is_positive()`

#### Scenario: Zoomed-out 1,000 s viewport renders grid lines past 512 s
- **WHEN** the timeline viewport has `view_start_sec = 0.0` and `window_sec = 1000.0`
- **THEN** vertical grid lines are spaced by `ruler_tick_step` across `0.0..=1000.0` without stopping at `512.0`

#### Scenario: Right-click on active note does not emit delete_note_id
- **WHEN** the user right-clicks a note with `is_active == true` in the Piano Roll
- **THEN** `actions.delete_note_id` is `None`

#### Scenario: HUD survives non-finite frequency and cents
- **WHEN** `hud::show` renders a snapshot whose `current_pitch` has `frequency_hz = f32::NAN` and `cents = f32::INFINITY`
- **THEN** rendering succeeds without panicking and displays no `"NaN"` or `"inf"` text
