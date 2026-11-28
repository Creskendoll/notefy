# Spec Delta

## Purpose

Allows users to open and drag-and-drop Standard MIDI Files (`.mid`, `.midi`) into Notefy to inspect notes on the timeline and Guitar Tab panel.

## ADDED Requirements

### Requirement: Standard MIDI File parsing
The DSP MIDI module SHALL parse valid SMF Format 0 and Format 1 byte streams into chronological `NoteEvent`s with `start_sec` and `end_sec` in seconds, honoring `MThd` division (PPQN) and `0xFF 0x51` Set Tempo meta events (defaulting to 120.0 BPM).

#### Scenario: Round-trip SMF Format 0 parsing
- **WHEN** `NoteEvent`s encoded by `events_to_midi_bytes` at 120 BPM are parsed back
- **THEN** each note's `midi`, `start_sec`, and `end_sec` SHALL match within 2 ms (1 tick at 480 PPQN ≈ 1.04 ms), with `avg_cents == 0.0`, `confidence == 1.0`, and `is_active == false`

#### Scenario: Malformed or non-MIDI data rejected
- **WHEN** bytes lacking a valid `MThd` header or truncated track data are passed to the parser
- **THEN** the parser SHALL return an `Err` message without panicking

### Requirement: Open MIDI menu action and drag-and-drop
Notefy SHALL provide a `File -> Open MIDI...` menu item (filtering `mid`, `midi`) and SHALL accept `.mid`/`.midi` files dropped onto the plugin window, replacing the current board and clearing any loaded audio clip.

#### Scenario: Dropping a MIDI file loads its notes
- **WHEN** a valid `.mid` or `.midi` file is dropped onto the plugin window
- **THEN** the timeline and Guitar Tab SHALL display the parsed notes, `playhead_sec` SHALL be set to the end of the last note, and any previously loaded audio clip SHALL be unloaded

#### Scenario: Clicking Open MIDI emits open_midi action
- **WHEN** the user clicks `File -> Open MIDI...`
- **THEN** `UiActions::open_midi` SHALL be `true` for that frame
