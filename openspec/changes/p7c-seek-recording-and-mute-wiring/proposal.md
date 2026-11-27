# Proposal: P7C — Seek-Bar Recording, Left-Anchored Playback & Mute-Safe Persistence Wiring

- **Read first:** `openspec/PLAN.md`, `openspec/CONTRACTS.md` (§5.6, §6)
- **Depends on:** `p7a-hud-menus-and-seekbar-ui`, `p7b-params-and-history-punchin`
- **Parallelizable with:** — (Phase 7 sync & final validation checkpoint)
- **Owned Crates / Files:** `crates/notefy-plugin/src/{lib.rs,pipeline.rs,editor.rs}` (and cleanup of deprecated `set_frozen`/`set_follow_live` shims in `crates/notefy-ui/src/lib.rs`)

## Why
Currently, recording from song playback starts notes in the middle of the timeline because detector timestamps accumulate during pre-playback silence or prior runs, muting the plugin on the FL Studio channel rack triggers `Plugin::reset()` / epoch bumps that wipe all recorded notes, and `p7a`'s seek bar and `p7b`'s `Show Confidence Meter` setting + `NoteHistory::truncate_from` need to be wired end-to-end in `UiPipeline` and `editor.rs`.

## What Changes
- **Preserve notes across plugin mute/bypass & editor reopen (`crates/notefy-plugin/src/pipeline.rs`, `crates/notefy-plugin/src/lib.rs`):**
  - Stop clearing `NoteHistory` and `loaded_clip` when `shared.epoch()` changes (`Plugin::reset()`, mute/bypass toggle, or `initialize()` re-activation) or when `just_opened` fires on editor reopen.
  - Instead, on epoch change / reopen: drain stale ring items, close any active note (`tracker.finish(&mut history)`), update `sample_rate` and reset `tracker` (leaving `history` untouched), and re-anchor the detector-to-timeline time offset to the current `playhead_sec`.
  - Only explicit user `Clear` (or loading a new audio file) clears `NoteHistory`.
- **Playhead & seek-bar-anchored recording (`crates/notefy-plugin/src/pipeline.rs`):**
  - Track `playhead_sec: f64` (starts at `0.0`) and a pending/active recording time offset mapping incoming `PitchEstimate.timestamp_samples` to timeline time starting at `playhead_sec`.
  - When playback starts from `0.0` (initial state or after `Clear`), the first recorded frames map to `t = 0.0` at the left edge of the timeline, matching opened audio files.
  - Add `UiPipeline::seek_to(&mut self, target_sec: f64)`: clamps `target_sec >= 0.0`, closes any active note, sets `playhead_sec = target_sec`, and arms punch-in so the next incoming playback frames call `history.truncate_from(target_sec)` and begin recording from `target_sec` (simply dragging the seek bar without playing does not erase existing notes).
  - Return `playhead_sec` in `VisualizerSnapshot::now_sec` (when no clip is loaded, or allow seeking over a loaded clip's timeline).
- **Editor wiring (`crates/notefy-plugin/src/editor.rs`):**
  - Pass `state.params.show_confidence_meter.value()` to `state.ui.set_show_confidence_meter(...)`.
  - Forward `actions.seek_to_sec` to `pipeline.seek_to(sec)`.
  - Remove the `state.ui.set_frozen(...)` call from `editor.rs` (timeline is stationary when paused and advances automatically with song playback).
  - Clean up the temporary `set_frozen` / `set_follow_live` shims in `crates/notefy-ui/src/lib.rs` once `editor.rs` no longer calls them.

**Out of Scope:**
- Guitar tab / fretboard mapping (Iteration 2).
- DAW-specific transport position syncing (e.g., matching FL Studio's bar/beat grid directly); seek bar position is user-controlled in seconds and DAW-agnostic.

## Capabilities

### New Capabilities
- `seek-anchored-mute-safe-recording`: End-to-end wiring of the playlist seek bar, left-anchored playback recording from `0.0` or seek position with punch-in overwrite, mute/bypass-safe note persistence, and `Show Confidence Meter` setting.

### Modified Capabilities
<!-- None -->

## Impact
- Modifies `crates/notefy-plugin/src/{lib.rs,pipeline.rs,editor.rs}` and cleans up temporary shims in `crates/notefy-ui/src/lib.rs`.
- Completes the Phase 7 validation checkpoint (all 8 user-reported issues resolved and verified).
