# Proposal: P5C — Audio Clip Decoding, Offline Analysis & MIDI Save I/O

- **Read first:** `openspec/PLAN.md`, `openspec/CONTRACTS.md` (§1, §2, §5.6, §6)
- **Depends on:** `p5a-midi-export`, `p5b-drag-drop-export-ui`
- **Parallelizable with:** — (Phase 5 sync & validation checkpoint)
- **Owned Crates / Files:** `Cargo.toml`, `Cargo.lock`, `crates/notefy-plugin/Cargo.toml`, `crates/notefy-plugin/src/{clip.rs,pipeline.rs,editor.rs}`

## Why
`p5a` provides MIDI serialization and `p5b` provides the drag-and-drop / HUD triggers. `p5c` wires them into `notefy-plugin` so dropping an audio clip (or clicking `Open`) decodes the audio, clears existing notes, analyzes and renders the clip's notes, and clicking `MIDI` saves a `.mid` file via a native file dialog.

## What Changes
- **Dependencies (`Cargo.toml`, `crates/notefy-plugin/Cargo.toml`):** Add `symphonia` (WAV, MP3, FLAC, OGG/Vorbis, PCM codecs) and `rfd` (native file open/save dialog) to `notefy-plugin` only (preserving `notefy-dsp` and `notefy-ui` crate isolation).
- **Audio clip decoder & offline analyzer (`crates/notefy-plugin/src/clip.rs`):**
  - Decode audio from path or raw bytes into mono `f32` samples + `sample_rate`.
  - Run `PitchDetector` + `NoteTracker` offline to produce detected `NoteEvent`s + `LoadedClip { name, sample_rate, samples }`.
- **Pipeline integration (`crates/notefy-plugin/src/pipeline.rs`):**
  - `UiPipeline::load_audio_clip(clip_analysis)` clears `NoteHistory` & `NoteTracker`, populates `NoteHistory` with the analyzed events, and stores `loaded_clip: Option<LoadedClip>` for `p6` audio playback.
  - `UiPipeline::clear_clip()` / live audio arrival clears `loaded_clip` if user clicks Clear.
- **Editor I/O (`crates/notefy-plugin/src/editor.rs`):**
  - Handle `UiActions::dropped_audio` and `UiActions::open_audio` (via `rfd` file picker) → decode & analyze → `pipeline.load_audio_clip(...)` + zoom-to-fit / freeze live updates while inspecting clip.
  - Handle `UiActions::export_midi` → `rfd` save dialog (`*.mid`) → `notefy_dsp::midi::events_to_midi_bytes(snapshot.events, 120.0)` → write to disk.

**Out of Scope:**
- Guitar tab / fretboard mapping (Iteration 2).
- Clicking notes to play back audio (`p6`).

## Capabilities

### New Capabilities
- `audio-clip-import`: Drag-and-drop or file-dialog audio clip decoding (WAV/MP3/FLAC/OGG) that clears existing notes, analyzes the clip offline, renders its notes, and wires native MIDI export.

### Modified Capabilities
<!-- None -->

## Impact
- Modifies `Cargo.toml`, `Cargo.lock`, `crates/notefy-plugin/Cargo.toml`, and `crates/notefy-plugin/src/{clip.rs,pipeline.rs,editor.rs}`.
- `scripts/check-isolation.ps1` must still pass (`notefy-dsp` and `notefy-ui` remain free of `symphonia` and `rfd`).
