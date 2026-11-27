# Proposal: P4C — Host Transport Sync & Phase 4 Integration

- **Read first:** `openspec/PLAN.md`, `openspec/CONTRACTS.md` (§5.6, §6, §7)
- **Depends on:** `p4a-permanent-history`, `p4b-timeline-navigation`
- **Parallelizable with:** — (Phase 4 sync & validation checkpoint)
- **Owned Crates / Files:** `crates/notefy-plugin/src/{lib.rs,pipeline.rs,params.rs,settings.rs,editor.rs}`

## Why
Users want captured notes to stay permanently on the plugin board (`p4a`), navigate the growing timeline (`p4b`), and optionally tie Notefy's playback/freeze state to the DAW's project playback so playing or pausing FL Studio automatically plays or pauses/freezes Notefy.

## What Changes
- **Wire permanent history:** Update `UiPipeline::new()` in `crates/notefy-plugin/src/pipeline.rs` to use `NoteHistory::new_permanent()` instead of `NoteHistory::new(512, 60.0)`.
- **Transport sync parameter:** Add `#[id = "sync_transport"] pub sync_transport: BoolParam` (default `false`) to `NotefyParams` (`params.rs`) and expose a `Sync to Host` toggle in `settings.rs` (and HUD/settings strip).
- **Audio-thread transport state:** In `NotefyPlugin::process()`, read `context.transport().playing` and store it in `AudioShared::host_playing: AtomicBool` (lock-free, zero-alloc). When `sync_transport` is enabled and `!transport.playing`, pause pushing new pitch estimates so tracker time does not advance while the project is paused.
- **UI-thread freeze sync:** In `editor.rs`, when `sync_transport` is enabled, synchronize `NotefyUi::set_frozen(!host_playing, snapshot.now_sec)` each frame so pausing/playing the DAW pauses/resumes Notefy's timeline without clearing captured notes.

**Out of Scope:**
- Guitar tab / fretboard mapping (Iteration 2).
- Audio clip drag-and-drop & MIDI export (`p5`), note click playback (`p6`).

## Capabilities

### New Capabilities
- `host-transport-sync`: Optional synchronization of Notefy's pitch capture and freeze state with the DAW host's Play/Pause transport state, integrated with permanent history and timeline navigation.

### Modified Capabilities
<!-- None: openspec/specs/ has no existing specs. -->

## Impact
- Modifies `crates/notefy-plugin/src/{lib.rs,pipeline.rs,params.rs,settings.rs,editor.rs}`.
- Integrates `p4a` and `p4b` into the VST3/CLAP/standalone plugin and forms the Phase 4 validation checkpoint.
