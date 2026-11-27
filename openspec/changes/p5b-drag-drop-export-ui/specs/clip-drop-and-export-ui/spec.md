# Spec Delta: clip-drop-and-export-ui

## Purpose

Exposes drag-and-drop audio file intake and `Open` / `MIDI` action buttons in the Notefy UI without coupling `notefy-ui` to OS file dialogs or audio codecs.

## ADDED Requirements

### Requirement: Drag-and-drop audio overlay and intake
When a file is dragged over the Notefy window, the UI SHALL render a drop-zone overlay, and on drop SHALL emit `UiActions::dropped_audio` with the dropped file metadata.

#### Scenario: Dropping a file emits dropped_audio action
- **WHEN** `egui::RawInput` delivers a `DroppedFile` with path `test.wav`
- **THEN** `NotefyUi::show()` SHALL return `UiActions` with `dropped_audio: Some(DroppedAudio { path: Some("test.wav"), .. })`

#### Scenario: Empty dropped_files leaves dropped_audio None
- **WHEN** a normal frame runs with no dropped files
- **THEN** `UiActions::dropped_audio` SHALL be `None`

### Requirement: HUD Open Audio and Export MIDI buttons
The HUD SHALL provide `Open` and `MIDI` buttons that emit `UiActions::open_audio` and `UiActions::export_midi` respectively, with `MIDI` disabled when no notes exist.

#### Scenario: Clicking MIDI with notes emits export_midi
- **WHEN** `snapshot.events` has at least 1 event and the user clicks the `MIDI` button
- **THEN** `UiActions::export_midi` SHALL be `true`

#### Scenario: MIDI button is disabled when history is empty
- **WHEN** `snapshot.events` is empty and the user clicks the `MIDI` button rect
- **THEN** `UiActions::export_midi` SHALL remain `false`
