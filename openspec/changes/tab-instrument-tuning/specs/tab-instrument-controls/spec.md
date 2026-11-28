# Tab Instrument Controls Specification

## Purpose

Defines the UI controls for selecting instruments, editing string count and open-string notes, managing custom instruments (save, edit, rename, delete, reset), and automatically recalculating tablature when the active instrument or tuning changes.

## ADDED Requirements

### Requirement: Instrument selector in the Tab panel header
When the Tab panel is expanded, its header bar SHALL display an instrument selector dropdown (ComboBox) showing the active instrument's name (with a `*` suffix when unsaved string edits are present) and listing all 7 built-in presets followed by a separator and any saved custom instruments.
- Selecting any instrument from the dropdown SHALL immediately replace the active strings with that instrument's saved/standard tuning, discard any unsaved edits, emit the corresponding `UiActions` selection event, and recalculate the tablature on the same frame.

#### Scenario: Selecting a built-in instrument loads standard tuning and recalculates tabs
- **WHEN** the Tab panel is expanded with `Guitar (6-String Standard)` active and notes `[E1 (28), A1 (33), E2 (40)]` on the timeline, and the user selects `Bass (4-String Standard)` from the dropdown
- **THEN** the active profile SHALL immediately become `[43, 38, 33, 28]` (`G, D, A, E`), the Tab panel SHALL render `4` horizontal string lines, `TabCache` SHALL recompute immediately (`recompute_count` increments by `1`), and `E1 (28)` SHALL appear at string 4 fret `0` instead of being omitted

#### Scenario: Selecting a built-in instrument after temporary string edits resets to standard tuning
- **WHEN** the user edits string 6 of `Guitar (6-String Standard)` from `E2 (40)` to `D2 (38)` without saving, and then selects `Guitar (6-String Standard)` (or `Ukulele (4-String Standard)`) from the dropdown
- **THEN** the strings SHALL reset to the selected preset's exact standard tuning and the `*` unsaved indicator SHALL disappear

### Requirement: Interactive string settings editor
The Tab panel header SHALL include a `Tune` toggle button next to the instrument selector that opens/closes a compact String Settings popover/panel.
Inside the String Settings panel:
- Each string SHALL be listed in top-to-bottom tab order (`String 1` .. `String N`), showing:
  - String number (`1..=N`)
  - Open-string note label formatted using the current `AccidentalStyle` (e.g., `F#1` in Sharps, `Gb1` in Flats)
  - `-` button (lowers open pitch by `1` semitone, disabled at MIDI `21` / `A0`)
  - `+` button (raises open pitch by `1` semitone, disabled at MIDI `108` / `C8`)
  - Remove (`×`) button (removes that string, disabled when `strings.len() == 1`)
- An `+ Add String` button SHALL append a new string at the bottom of the list (disabled when `strings.len() == 12`). Its initial open MIDI note SHALL default to `5` semitones below the current bottom string, clamped to `21..=108` (or `40` / `E2` if empty).
- Every add, remove, or pitch change SHALL update the active `InstrumentProfile` and trigger immediate tab recalculation on the same frame.

#### Scenario: Adding and removing strings updates staff count and recalculates tabs
- **WHEN** the user opens `Tune` on `Guitar (6-String Standard)` and clicks `+ Add String`
- **THEN** a 7th string SHALL be appended with initial pitch `35` (`B1`, 5 semitones below `E2 = 40`), the tab staff SHALL render `7` lines, and `TabCache` SHALL recompute immediately
- **WHEN** the user clicks `×` on string 7
- **THEN** the string count SHALL return to `6`, the tab staff SHALL render `6` lines, and `TabCache` SHALL recompute immediately

#### Scenario: Lowering string pitch below A0 or removing the last string is prevented
- **WHEN** a string is at MIDI `21` (`A0`) or MIDI `108` (`C8`), or the instrument has `1` string or `12` strings
- **THEN** `-` SHALL be disabled at MIDI `21`, `+` SHALL be disabled at MIDI `108`, `×` SHALL be disabled at `1` string, and `+ Add String` SHALL be disabled at `12` strings

### Requirement: Save, Edit, Rename, Delete, and Reset flows for custom instruments
Inside the String Settings panel, the user SHALL be able to persist and manage custom instruments without mutating built-in presets:
- **Built-in instrument with unsaved edits**:
  - `Save As...`: reveals an inline name `TextEdit` (pre-filled with `"<Base Name> Custom"`) + `Confirm` / `Cancel` controls. Confirming persists a new separate custom instrument in the library and selects it.
  - `Reset`: discards unsaved edits and restores the built-in standard tuning.
- **Custom instrument selected**:
  - `Save` (enabled when dirty): persists the modified strings to the currently selected custom instrument.
  - `Save As...`: saves the current strings as a new separate custom instrument under a new name.
  - `Rename`: reveals an inline name `TextEdit` (pre-filled with the current custom name) + `Confirm` / `Cancel` controls; confirming renames the custom instrument in place.
  - `Delete`: deletes the custom instrument from the library and switches selection back to `Guitar (6-String Standard)`.
- Validation errors (empty name, duplicate name, >64 chars) SHALL be displayed inline inside the String Settings panel without closing the editor or losing the user's string edits.

#### Scenario: Saving a customized built-in creates a separate persisted instrument
- **WHEN** the user selects `Guitar (6-String Standard)`, lowers string 6 by 2 semitones to `D2 (38)`, clicks `Save As...`, enters `"Drop D"`, and clicks `Confirm`
- **THEN** `UiActions` SHALL emit a save-as-custom action with name `"Drop D"` and strings `[64, 59, 55, 50, 45, 38]`, `"Drop D"` SHALL appear in the instrument dropdown as a separate entry, and `Guitar (6-String Standard)` SHALL still have `[64, 59, 55, 50, 45, 40]`

#### Scenario: Renaming and deleting a custom instrument updates the dropdown
- **WHEN** custom instrument `"Drop D"` is selected and the user renames it to `"Drop D Heavy"`
- **THEN** `UiActions` SHALL emit a rename action and the dropdown label SHALL update to `"Drop D Heavy"`
- **WHEN** the user clicks `Delete` on `"Drop D Heavy"`
- **THEN** `UiActions` SHALL emit a delete action, `"Drop D Heavy"` SHALL disappear from the dropdown, and the active instrument SHALL revert to `Guitar (6-String Standard)`

#### Scenario: Duplicate or empty instrument name shows inline error without losing edits
- **WHEN** the user clicks `Save As...`, leaves the name empty (or enters `"Bass (4-String Standard)"`), and clicks `Confirm`
- **THEN** the UI SHALL display an inline validation error message, SHALL NOT emit a save action, and SHALL keep the String Settings panel open with the user's edited strings intact

### Requirement: Tab recalculation and variant clamping on instrument change
Changing the active instrument or modifying any string SHALL invalidate `TabCache` (via its fingerprint covering `profile.strings.len()`, every open MIDI pitch in `profile.strings`, and `profile.max_fret`) and recompute `TabArrangement` on the next render frame.
- If the newly computed arrangement has fewer variants than the currently selected `tab_variant` index, the displayed variant SHALL safely fall back to index `0` without panicking.
- The omitted-notes tooltip SHALL reflect the active instrument's current string count (`profile.strings.len()`).

#### Scenario: Fingerprint detects string count and pitch changes
- **WHEN** the active profile changes from 6-string `[64, 59, 55, 50, 45, 40]` to 7-string `[64, 59, 55, 50, 45, 40, 35]` with the same `events` slice
- **THEN** `TabCache::update` SHALL detect a fingerprint change, invoke the solver exactly once, and update the displayed `TabArrangement`

#### Scenario: Variant index exceeding new variant count does not panic
- **WHEN** `tab_variant` is `2` (3rd variation) on 6-string guitar and the user switches to `Ukulele (4-String Standard)` which yields only `1` variant for the current notes
- **THEN** rendering the Tab panel SHALL display variant `0` without panicking
