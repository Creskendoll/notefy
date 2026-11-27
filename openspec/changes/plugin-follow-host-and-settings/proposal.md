# Proposal: plugin-follow-host-and-settings — Top-Bar "Follow Host" Toggle, Auto-Record / 5s Silence Stop & Settings Reorder

## Parallelization & Dependencies

- **Wave:** `Wave 2` (`[SEQUENTIAL after ui-timeline-ux]`)
- **Depends on:** `ui-timeline-ux` (modifies `crates/notefy-ui/src/lib.rs` top menu bar)
- **Can run in parallel with:** `ui-hud-stability`, `clip-streaming-worker` (if Wave 1 is still finishing those two)
- **Blocks:** `clip-progressive-ui` (Wave 3)
- **Owned crates/files:**
  - `crates/notefy-ui/src/lib.rs`
  - `crates/notefy-ui/examples/preview.rs`
  - `crates/notefy-plugin/src/params.rs`
  - `crates/notefy-plugin/src/settings.rs`
  - `crates/notefy-plugin/src/pipeline.rs`
  - `crates/notefy-plugin/src/editor.rs`
- **Out of scope:**
  - Real-time audio thread (`crates/notefy-plugin/src/lib.rs` already captures continuously when `sync_transport == false`, so no audio-thread changes are needed).
  - Async audio clip loading / progress bar (owned by `clip-streaming-worker` + `clip-progressive-ui`).
  - Guitar tab / fretboard mapping.

## Why

1. `"Sync Transport"` is currently buried at the bottom of the collapsed Settings drawer, even though switching between DAW-synced capture and free-play capture is a primary workflow toggle.
2. When host transport sync is disabled today, the playhead advances endlessly through silence even when nobody is playing, creating huge empty gaps on the piano roll.
3. The Settings drawer lists parameters in historical implementation order (`Noise Gate`, `Min Confidence`, `A4 Reference`, `Min Note Duration`, `Max Voices`, ...) rather than from most useful to least frequently touched.

## What Changes

- **Top-bar `"Follow Host"` toggle:** Add `pub follow_host: bool` to `VisualizerSnapshot` and `pub toggle_follow_host: bool` to `UiActions`, render a dedicated `"Follow Host"` toggle button in the top menu bar (`draw_menu_bar` in `crates/notefy-ui/src/lib.rs`), wire it to `params.sync_transport` in `editor.rs`, update the parameter display name to `"Follow Host"` (keeping `#[id = "sync_transport"]` strictly unchanged for DAW project compatibility), and remove `"Sync Transport"` from `settings.rs`.
- **Auto-record & 5 s silence auto-stop when `"Follow Host"` is disabled:** In `UiPipeline` (`crates/notefy-plugin/src/pipeline.rs`), when `follow_host == false`, stay armed/idle (playhead frozen, no silence recorded) until a voiced frame is detected; then record continuously until `5.0` seconds of continuous silence (`active_notes.is_empty()`), at which point automatically stop recording, close any active note, trim the trailing 5 s of silence by rewinding `playhead_sec` to the end of the last recorded note, and return to armed/idle so the next note appends right after it.
- **Settings reorder:** Re-order the Settings drawer in `crates/notefy-plugin/src/settings.rs` from most useful to least interesting: `Max Voices`, `Noise Gate`, `Min Confidence`, `Min Note Duration`, `Accidentals`, `Show Confidence Meter`, `A4 Reference`.

## Capabilities

### New Capabilities
- `follow-host-toggle-and-auto-record`: Top-bar `"Follow Host"` toggle with automatic note-triggered recording and 5-second silence auto-stop (trimming trailing silence) when disabled.
- `settings-priority-ordering`: Settings drawer ordered from most useful to least frequently adjusted parameter.

### Modified Capabilities
- None.

## Impact

- Adds one field to `VisualizerSnapshot` (`follow_host: bool`) and one field to `UiActions` (`toggle_follow_host: bool`), updated across `notefy-ui`, `preview.rs`, and `notefy-plugin`.
- Preserves `#[id = "sync_transport"]` for 100% DAW preset/project backward compatibility and keeps `NotefyPlugin::process` completely untouched and real-time safe.
