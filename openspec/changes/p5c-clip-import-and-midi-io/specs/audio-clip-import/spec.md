# Spec Delta: audio-clip-import

## Purpose

Allows users to drop (or open) an audio file into Notefy to replace the current board with the detected notes from that clip, and to save the current board as a `.mid` file.

## ADDED Requirements

### Requirement: Dropping an audio clip replaces existing notes with clip notes
When a valid audio file (WAV, MP3, FLAC, or OGG) is dropped onto the window or selected via `Open`, Notefy SHALL clear existing notes, decode and analyze the clip offline, and populate `NoteHistory` with the clip's detected notes.

#### Scenario: Dropping a 440 Hz WAV clip clears prior notes and renders A4
- **WHEN** `NoteHistory` contains a prior `C4` note and a `1.0 s` `440 Hz` mono WAV clip is loaded via `clip::analyze_audio_file` + `UiPipeline::load_audio_clip`
- **THEN** the prior `C4` note SHALL be cleared, `pipeline.snapshot().events` SHALL contain an `A4` (`midi = 69`) event, and `pipeline.loaded_clip()` SHALL be `Some`

#### Scenario: Unsupported or corrupt file fails gracefully without clearing existing notes
- **WHEN** a non-audio or corrupt file is dropped
- **THEN** decoding SHALL return `Err(...)` without panicking and existing notes in `NoteHistory` SHALL remain intact

### Requirement: Export MIDI writes a valid SMF file to disk
When `export_midi` is triggered and the user selects a destination path, Notefy SHALL write valid Standard MIDI File bytes representing all current `NoteEvent`s.

#### Scenario: Exporting non-empty history produces readable MIDI file
- **WHEN** `export_midi_to_path` is called with 3 `NoteEvent`s and a temporary `.mid` path
- **THEN** the written file SHALL start with `MThd` and contain 3 `NoteOn`/`NoteOff` pairs
