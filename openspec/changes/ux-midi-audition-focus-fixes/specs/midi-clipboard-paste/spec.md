# Spec Delta

## Purpose

Allows users to copy detected or loaded notes to the Windows OS clipboard as a Standard MIDI File and understand which DAW paste command consumes that format.

## ADDED Requirements

### Requirement: Standard MIDI File clipboard payload
On Windows, the "Copy MIDI" action SHALL place a valid SMF Format 0 (480 PPQN, 120 BPM) byte payload onto the system clipboard under the registered `"Standard MIDI File"` format, using the editor window handle as clipboard owner when available.

#### Scenario: Copy MIDI writes valid SMF bytes to clipboard
- **WHEN** the board contains at least 1 `NoteEvent` and the user clicks `File -> Copy MIDI`
- **THEN** the clipboard SHALL contain a `"Standard MIDI File"` entry starting with `MThd` and containing `NoteOn` (`0x90`) and `NoteOff` (`0x80`) events matching the board notes within 1 tick at 480 PPQN

#### Scenario: Copy MIDI is disabled when board is empty
- **WHEN** the board has 0 `NoteEvent`s
- **THEN** the `File -> Copy MIDI` button SHALL be disabled and clicking it SHALL NOT modify the system clipboard

### Requirement: DAW paste guidance tooltip
The `Copy MIDI` menu item SHALL display a hover tooltip explaining that it copies a Standard MIDI File for DAWs supporting MIDI clipboard import (in FL Studio: Piano Roll menu `File -> Paste from MIDI clipboard` / `Shift+Ctrl+V`, rather than `Ctrl+V`).

#### Scenario: Hovering Copy MIDI displays paste guidance
- **WHEN** the user hovers over `File -> Copy MIDI`
- **THEN** a tooltip SHALL be shown referencing `Paste from MIDI clipboard`
