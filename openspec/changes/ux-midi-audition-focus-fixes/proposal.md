# Proposal

## Why

Real-world usage in FL Studio surfaced five UX and workflow friction points:
1. Users cannot paste copied MIDI into FL Studio's Piano Roll with `Ctrl+V` (FL Studio uses a proprietary internal clipboard for `Ctrl+V`, whereas `"Standard MIDI File"` requires `File -> Paste from MIDI clipboard` / `Shift+Ctrl+V`), and the clipboard owner/format behavior needs verification and clear UX guidance.
2. Notefy can open and drag-drop audio files, but cannot open or drag-drop `.mid`/`.midi` files for inspection and audition.
3. Clicking a detected note after opening an audio file plays the raw mixed audio slice for that time range (including concurrent notes/instruments) instead of the isolated note frequency.
4. The top HUD (`120 px`) consumes too much vertical space; halving it to `60 px` gives the timeline and Guitar Tab more room.
5. Clicking any button inside the plugin leaves `egui` keyboard focus on that widget, causing `Space` to be consumed by `egui` instead of passing through to FL Studio's transport play/stop (whereas dragging the horizontal scrollbar with `Sense::drag()` does not steal focus).

## What Changes

- **Copy MIDI (`midi-clipboard-paste`)**:
  - Pass the editor window handle (when available on Windows) to `OpenClipboard`, verify `"Standard MIDI File"` clipboard payload compatibility with FL Studio's `Paste from MIDI clipboard` (`Shift+Ctrl+V`), and document/surface in the UI tooltip that `Ctrl+V` in FL Studio uses an undocumented proprietary internal format (not possible without DAW-specific reverse engineering) while `Paste from MIDI clipboard` reads the standard OS MIDI clipboard.
- **Open & Drag-Drop MIDI Files (`midi-file-import`)**:
  - Add a pure-`std` Standard MIDI File (Format 0 and Format 1) parser in `notefy-dsp::midi` converting note events and tempo map changes into `Vec<NoteEvent>`.
  - Add `File -> Open MIDI...` menu item (`.mid`, `.midi` filter) and route dropped `.mid`/`.midi` files through the same drag-and-drop pipeline (`WM_DROPFILES` and `egui` `dropped_files`) as audio files.
- **Isolated Note Audition (`isolated-note-audition`)**:
  - Update `AuditionPlayer::trigger` in `notefy-plugin` so clicking a note always synthesizes the isolated cents-adjusted note frequency (`render_tone`) rather than slicing the raw mixed audio clip (`render_clip`).
- **Compact HUD (`compact-hud`)**:
  - Halve `theme::HUD_HEIGHT` from `120.0` to `60.0` and tighten vertical padding, note readout font scaling, chord pill strip, cents tuning bar, and optional confidence meter layout in `notefy-ui::hud` so all elements fit cleanly in `60 px`.
- **Host Transport Spacebar Passthrough (`host-transport-passthrough`)**:
  - Surrender `egui` widget keyboard focus after non-text interactions (Notefy has no text input fields) so `egui` / `baseview` never captures `Space` after clicking buttons, menu items, or toggles.

## Capabilities

### New Capabilities
- `midi-clipboard-paste`: Windows `"Standard MIDI File"` clipboard writing with owner HWND support and explicit DAW paste-mode guidance.
- `midi-file-import`: Pure-Rust SMF (Format 0/1) parsing and `Open MIDI...` / drag-and-drop loading into the timeline.
- `isolated-note-audition`: Synthesizing the isolated note pitch on click even when an audio clip is loaded.
- `compact-hud`: 60 px top HUD layout for note readout, cents tuning bar, chord pills, and confidence meter.
- `host-transport-passthrough`: Clearing widget keyboard focus so host transport shortcuts (Spacebar) work after button clicks.

### Modified Capabilities
<!-- None: openspec/specs/ currently has no existing capability specs. -->

## Impact

- **Dependencies**: No new crates added. Pure `std` SMF parser in `notefy-dsp`, existing Win32 FFI in `notefy-plugin`, existing `egui 0.31` in `notefy-ui`.
- **Owned Crates & Files**:
  - `crates/notefy-dsp/src/midi.rs` (SMF parser + tests)
  - `crates/notefy-ui/src/theme.rs`, `crates/notefy-ui/src/hud.rs`, `crates/notefy-ui/src/lib.rs`, `crates/notefy-ui/src/tests.rs` (60 px HUD, `Open MIDI...` menu item, `Copy MIDI` tooltip, focus surrender)
  - `crates/notefy-plugin/src/audition.rs`, `crates/notefy-plugin/src/clip.rs`, `crates/notefy-plugin/src/pipeline.rs`, `crates/notefy-plugin/src/editor.rs` (always-isolated `render_tone` audition, MIDI file loading & drag-drop routing, `OpenClipboard` HWND / `Copy MIDI` verification, focus surrender)
- **Out of Scope**:
  - Reverse-engineering FL Studio's proprietary internal Piano Roll clipboard format for `Ctrl+V` (violates DAW-agnostic architecture).
  - Spectral/bandpass source separation of individual notes from polyphonic audio clips (synthesizing the isolated frequency via `render_tone` is cleaner, zero-bleed, and works for both audio and MIDI).
  - Real-time audio thread (`process()`) changes: all changes are UI/offline thread only.
