# Proposal

## Why

Notefy currently detects and visualizes notes from live DAW audio or opened files, but users cannot listen back to the full transcribed sequence, manually fix transcription mistakes in the piano roll or guitar tab, hear what `Min Note Duration` and `Noise Gate` values sound like while dialing them in, re-run detection automatically after tweaking settings, or rely on standard keyboard shortcuts (`Ctrl/Cmd+S`, `Ctrl/Cmd+O`) and cross-platform standalone file drops. Adding this cohesive playback, editing, and iterative re-analysis workflow turns Notefy from a read-only pitch visualizer into a complete transcription and correction tool.

## What Changes

- **Note Playback (`note-playback`)**:
  - Add polyphonic sine-wave playback of all notes in `NoteHistory` using the same sine tone characteristics as click audition (`TONE_GAIN = 0.2`, 5 ms raised-cosine fade, cents-accurate `a4_hz` pitch).
  - Trigger play/stop with `Space` (when no text input has focus) and a toolbar `Play` / `Stop` button.
  - Enabled in standalone mode and in VST3/CLAP mode when `Follow Host` (`sync_transport`) is off; disabled when `Follow Host` is on.
  - Advances the timeline playhead during playback and supports immediate audio-thread ring flush on stop/seek.
- **Note Editing in Piano Roll and Guitar Tab (`note-editing`)**:
  - Extend `NoteHistory` in `notefy-dsp` with sorted insertion, in-place update (preserving chronological `start_sec` ordering), and collision-free manual note ID allocation.
  - Piano roll: primary click/drag on empty space creates a note; dragging a note body moves pitch and time; dragging left/right edges resizes `start_sec` / `end_sec`; right-click deletes (existing).
  - Guitar tab: primary click on empty string space creates an open-string note (fret 0) with scroll-wheel / `+` / `-` / digit keys to adjust fret while selected; dragging horizontally moves time; dragging vertically moves the note to the target string keeping the same fret (updating MIDI pitch to `open_midi(new_string) + fret`); dragging left/right edges resizes duration; right-click deletes.
- **Keyboard Shortcuts (`keyboard-shortcuts`)**:
  - Add `Ctrl/Cmd+S` to trigger MIDI export (same dialog/action as `File -> Export MIDI...`, no-op when there are no notes).
  - Add `Ctrl/Cmd+O` to trigger opening an audio file (same dialog/action as `File -> Open Audio...`).
  - Guard all shortcuts against `ctx.wants_keyboard_input()`.
- **Settings Audio Feedback (`settings-audio-feedback`)**:
  - Adjusting `Min Note Duration` plays a sine-wave preview tone at `a4_hz` with exact duration `min_note_ms` (without the 150 ms audition floor clamp).
  - Adjusting `Noise Gate` plays a short sine-wave preview tone at `a4_hz` whose amplitude represents the `noise_gate_db` threshold (`10^(db / 20)` linear gain).
  - Both previews fire on slider release and throttled every 250 ms while dragging.
- **Standalone File Drag-and-Drop (`standalone-file-drop`)**:
  - Fix Windows standalone drag-and-drop so `WM_DROPFILES` wakes the UI thread (`request_repaint`), ensures the standalone top-level window accepts drops reliably, and shows the drop overlay when hovering files over the window.
  - Add macOS standalone drag-and-drop via an `NSView` dragging destination hook registered on the spawned editor view (`ParentWindowHandle::AppKitNsView`).
- **Auto Re-generation on Settings Change (`auto-reanalysis`)**:
  - Add a lock-free `rtrb` mono audio capture ring from `NotefyPlugin::capture()` to `UiPipeline` so live DAW recordings are buffered in memory (bounded to 10 minutes at host sample rate) alongside already-buffered `LoadedClip` files.
  - Changing any detection-affecting setting (`noise_gate_db`, `max_voices`, `min_confidence`, `min_note_ms`, `a4_hz`) automatically re-runs background `ClipAnalysisJob` analysis on the buffered audio (debounced by 150 ms) without re-decoding from disk.
  - Track whether the user has manually edited notes (`has_manual_edits`); if manual edits exist when a detection setting changes, preserve the edited notes and show a non-blocking inline confirmation banner (`Re-analyze (discard edits)` / `Keep edits`) instead of silently overwriting them.

## Capabilities

### New Capabilities

- `note-playback`: Polyphonic sine-wave playback of timeline notes via Spacebar and toolbar Play/Stop button, advancing the playhead in standalone mode and VST3/CLAP free-play mode.
- `note-editing`: Creating, moving, resizing, and deleting notes in both the piano roll and guitar tablature views backed by sorted `NoteHistory` editing primitives.
- `keyboard-shortcuts`: Global `Ctrl/Cmd+S` (export MIDI) and `Ctrl/Cmd+O` (open audio) shortcuts with keyboard-focus guards.
- `settings-audio-feedback`: Audible sine-wave feedback when adjusting `Min Note Duration` (length) and `Noise Gate` (volume) sliders.
- `standalone-file-drop`: Cross-platform (Windows and macOS) drag-and-drop of audio and MIDI files onto the standalone application window with immediate UI wakeup and hover overlay.
- `auto-reanalysis`: Lock-free live audio buffering and automatic debounced note re-generation on detection setting changes with manual-edit protection.

### Modified Capabilities

<!-- None: openspec/specs/ currently has no existing capability specs. -->

## Impact

### Owned Crates and Files

- **`crates/notefy-dsp`** (`std` + `realfft` only; zero new dependencies):
  - `src/history.rs`: add `insert_note`, `update_note`, `next_manual_id` (or `max_id`), sorted invariant helpers.
- **`crates/notefy-ui`** (`egui 0.31` + `notefy-dsp`; zero new dependencies):
  - `src/lib.rs`: extend `VisualizerSnapshot`, `UiActions`, `NotefyViewState`, toolbar Play/Stop button, global shortcuts (`Space`, `Ctrl/Cmd+S`, `Ctrl/Cmd+O`), manual-edit re-analysis confirmation banner.
  - `src/timeline/viewport.rs`: add `y_to_midi` and edge hit-test geometry helpers.
  - `src/timeline.rs`: add piano-roll note create, body-drag move, left/right edge-drag resize, and `NoteEditAction` emission.
  - `src/tab.rs`: add guitar-tab note create, horizontal/vertical drag move, left/right edge-drag resize, fret adjustment (scroll/keys), and right-click delete.
- **`crates/notefy-plugin`** (`nih_plug`, `nih_plug_egui`, `rtrb`, `parking_lot`, `symphonia`, `rfd`):
  - `Cargo.toml`: add `#[cfg(target_os = "macos")]` Cocoa/ObjC FFI dependency only if needed (design pins zero-crate raw `extern "C"` Objective-C runtime FFI to avoid dependency bloat and preserve isolation).
  - `src/lib.rs`: add audio-thread audition flush atomic (`audition_flush_epoch`) and lock-free raw mono audio capture ring (`audio_capture_tx`) in `capture()`.
  - `src/audition.rs`: extend `AuditionPlayer` with streaming polyphonic sequence playback (`start_sequence`, `stop_sequence`, `pump_sequence`) and parametric preview tones (`trigger_duration_preview`, `trigger_gate_preview`).
  - `src/clip.rs`: add `ClipSource::Decoded(Arc<LoadedClip>)` for zero-decode re-analysis.
  - `src/pipeline.rs`: manage playback state (`is_playing`, `playback_sec`), raw live audio capture buffer (`live_audio`), `has_manual_edits` flag, note edit application (`apply_note_edit`), and `AudioShared` flush atomic.
  - `src/settings.rs`: return slider interaction events (`SettingsFeedback`) for `noise_gate_db` and `min_note_ms`, plus `DetectionSettings` fingerprint comparison.
  - `src/editor.rs`: wire playback toggle, note edits, shortcuts, settings audio previews, debounced auto-reanalysis + confirmation banner actions, Windows `win_drop` repaint/overlay fixes, and macOS `mac_drop` `NSView` drop hook.

### Dependencies

- No new crates added to `crates/notefy-dsp` or `crates/notefy-ui` (crate isolation preserved).
- No new crates required in `crates/notefy-plugin` (macOS drop uses direct `objc_msgSend` / Cocoa runtime FFI matching the existing `win_drop` pattern).

### Out of Scope

- Undo/Redo stack (`Ctrl/Cmd+Z` / `Ctrl/Cmd+Y`) for manual note edits.
- Per-note manual string/fret override persistence in `TabCache` (guitar tab vertical drag changes MIDI pitch to `open_midi(new_string) + fret`; the Viterbi solver continues to derive tab placements from `NoteEvent`s).
- Sample/instrument synthesis other than pure sine wave for note playback (e.g., SoundFont, piano samples, or playing back the original recorded audio waveform).
- MIDI output to DAW hosts or real-time MIDI CC automation of note edits.
- Linux standalone drag-and-drop (Linux is CI/other-host only per project platform split).
