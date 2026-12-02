## ADDED Requirements

### Requirement: Windows standalone file drag-and-drop

On Windows standalone mode, dropping a supported audio (`.wav`, `.mp3`, `.flac`, `.ogg`) or MIDI (`.mid`, `.midi`) file onto the standalone window or its `Baseview-*` child SHALL enqueue the path, call `request_repaint()` immediately even when idle, and start background analysis within `100 ms`.

#### Scenario: Dropping a WAV file onto an idle Windows standalone window starts analysis immediately
- **WHEN** the Windows standalone app is idle (no mouse movement or active animation) and the user drags and drops a `.wav` file onto the window
- **THEN** the `WM_DROPFILES` handler pushes the path to the drop queue and requests a repaint so background decoding and note detection begin within `100 ms` without requiring the user to move the mouse

#### Scenario: Dropping an unsupported file extension shows an error without clearing existing notes
- **WHEN** the user drops a `.txt` or `.png` file onto the standalone window while notes are already loaded
- **THEN** the unsupported drop is rejected gracefully with a non-crashing error state and existing timeline notes remain intact

#### Scenario: Multiple files dropped at once processes the first supported file
- **WHEN** the user drags and drops 3 files simultaneously onto the standalone window
- **THEN** the first supported audio or MIDI file is loaded and analyzed without panicking or spawning duplicate concurrent jobs

### Requirement: macOS standalone file drag-and-drop

On macOS standalone mode (`aarch64-apple-darwin`), the spawned editor `NSView` (and its parent standalone window content view) SHALL register for `NSPasteboardTypeFileURL` drag-and-drop operations. Hovering a file over the window MUST set the UI hover state so the drop overlay renders, and releasing a supported audio or MIDI file MUST extract the file path, push it to the shared drop queue, wake the UI thread (`request_repaint`), and start background analysis.

#### Scenario: Dropping an audio file onto macOS standalone window loads and analyzes it
- **WHEN** the user drags a `.wav`, `.mp3`, `.flac`, `.ogg`, or `.mid` file from Finder onto the macOS standalone window and releases
- **THEN** `performDragOperation:` extracts the local file URL path, enqueues it into the shared drop queue, triggers a UI repaint, and starts analysis

#### Scenario: Hovering and exiting a file drag updates the drop overlay state
- **WHEN** the user drags a file into the macOS standalone window (`draggingEntered:`) and then drags out without dropping (`draggingExited:`)
- **THEN** the drop hover flag transitions `false -> true -> false` and triggers a repaint on each transition so the drop overlay appears and disappears cleanly

#### Scenario: Non-file drag pasteboard is rejected on macOS
- **WHEN** the user drags plain text (no `NSPasteboardTypeFileURL`) over the macOS standalone window
- **THEN** `draggingEntered:` returns `NSDragOperationNone` (`0`), the drop overlay does not appear, and no drop is queued
