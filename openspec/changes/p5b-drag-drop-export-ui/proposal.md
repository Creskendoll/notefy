# Proposal: P5B — Drag-and-Drop Overlay & Export/Open UI Controls

- **Read first:** `openspec/PLAN.md`, `openspec/CONTRACTS.md` (§5.5)
- **Depends on:** `p4c-transport-sync` (Phase 4 checkpoint)
- **Parallelizable with:** `p5a-midi-export`
- **Owned Crates / Files:** `crates/notefy-ui/src/{lib.rs,hud.rs,timeline.rs,theme.rs}` (do not edit `Cargo.toml` or `Cargo.lock`)

## Why
Users need a clear visual drop-zone when dragging audio files into the Notefy window, plus accessible HUD buttons to open an audio file or export/save the captured notes as a MIDI file.

## What Changes
- **Extend `UiActions` (`crates/notefy-ui/src/lib.rs`):**
  - `pub export_midi: bool`
  - `pub open_audio: bool`
  - `pub dropped_audio: Option<DroppedAudio>` (with `name: String`, `path: Option<PathBuf>`, `bytes: Option<Arc<[u8]>>`)
- **Drag-and-drop overlay (`timeline.rs` / `lib.rs`):**
  - Detect `ctx.input(|i| !i.raw.hovered_files.is_empty())` and paint a translucent overlay ("Drop audio file to analyze") over the timeline.
  - On `ctx.input(|i| i.raw.dropped_files.clone())`, extract the first dropped file into `UiActions::dropped_audio`.
- **HUD buttons (`hud.rs`):**
  - Add compact `Open` and `MIDI` buttons in the HUD controls area (`MIDI` button disabled when `snapshot.events.is_empty()`), setting `actions.open_audio` and `actions.export_midi`.

**Out of Scope:**
- Guitar tab / fretboard mapping (Iteration 2).
- Audio decoding, offline pitch analysis, and native OS file dialogs (`p5c-clip-import-and-midi-io`).

## Capabilities

### New Capabilities
- `clip-drop-and-export-ui`: Visual drag-and-drop audio file overlay and HUD `Open` / `MIDI` action triggers in `notefy-ui`.

### Modified Capabilities
<!-- None -->

## Impact
- Modifies `crates/notefy-ui/src/{lib.rs,hud.rs,timeline.rs,theme.rs}`.
- Note: `UiActions` no longer derives `Copy` because `DroppedAudio` holds `Option<PathBuf>` / `Option<Arc<[u8]>>` (it derives `Clone`, `Default`, `Debug`, `PartialEq`, `Eq`); `p5c` updates `editor.rs` if needed.
