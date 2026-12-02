## ADDED Requirements

### Requirement: Save MIDI and Open Audio keyboard shortcuts

The editor SHALL handle `Ctrl+S` (Windows/Linux) / `Cmd+S` (macOS) to trigger MIDI file export and `Ctrl+O` (Windows/Linux) / `Cmd+O` (macOS) to trigger opening an audio file. Both shortcuts MUST use the exact same dialog and action path as `File -> Export MIDI...` and `File -> Open Audio...`, and MUST be ignored whenever any text input widget has keyboard focus (`wants_keyboard_input()`) or a file dialog is already open.

#### Scenario: Ctrl/Cmd+S triggers Export MIDI when notes exist
- **WHEN** the timeline contains at least one note, no text field has keyboard focus, and the user presses `Ctrl+S` (or `Cmd+S` on macOS)
- **THEN** the export MIDI action is emitted and opens the native Save MIDI dialog (identical to `File -> Export MIDI...`)

#### Scenario: Ctrl/Cmd+S is a no-op when timeline is empty
- **WHEN** the timeline contains zero notes and the user presses `Ctrl+S` (or `Cmd+S` on macOS)
- **THEN** no export action is emitted and no file dialog opens

#### Scenario: Ctrl/Cmd+O triggers Open Audio
- **WHEN** no text field has keyboard focus and no file dialog is currently open, and the user presses `Ctrl+O` (or `Cmd+O` on macOS)
- **THEN** the open audio action is emitted and opens the native Open Audio dialog (identical to `File -> Open Audio...`)

#### Scenario: Shortcuts are suppressed while typing in a text field
- **WHEN** a text input widget (such as the custom instrument name field) has keyboard focus and the user presses `Ctrl/Cmd+S` or `Ctrl/Cmd+O`
- **THEN** neither export MIDI nor open audio is triggered

#### Scenario: Shortcut display in File menu
- **WHEN** the user opens the `File` menu
- **THEN** `Open Audio...` displays the shortcut hint (`Ctrl+O` / `Cmd+O`) and `Export MIDI...` displays the shortcut hint (`Ctrl+S` / `Cmd+S`)
