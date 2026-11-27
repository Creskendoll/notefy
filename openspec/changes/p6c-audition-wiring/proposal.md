# Proposal: P6C — Note Audition End-to-End Wiring & Final Checkpoint

- **Read first:** `openspec/PLAN.md`, `openspec/CONTRACTS.md` (§5.6, §6)
- **Depends on:** `p6a-note-click-ui`, `p6b-audition-ring-and-mixer`
- **Parallelizable with:** — (Phase 6 sync & final validation checkpoint)
- **Owned Crates / Files:** `crates/notefy-plugin/src/{pipeline.rs,editor.rs}`

## Why
`p6a` emits `UiActions::audition_note` when a user clicks a note block, and `p6b` provides `AuditionPlayer` and the audio-thread mixer. `p6c` wires them together in `UiPipeline` and `editor.rs` to deliver interactive note audio playback end-to-end.

## What Changes
- Pass `audition_tx: rtrb::Producer<f32>` from `NotefyPlugin::editor()` into `editor::create()` / `UiPipeline`.
- In `editor.rs`, when `actions.audition_note` is `Some(ev)`, call `audition_player.trigger(ev, pipeline.loaded_clip(), pipeline.sample_rate(), pipeline.config().a4_hz)` and call `audition_player.pump(&mut audition_tx)` every UI frame.
- Validate end-to-end across all workspace tests, isolation checks, and `[USER]` FL Studio / standalone acceptance.

**Out of Scope:**
- Guitar tab / fretboard mapping (Iteration 2).
- Standalone `notefy-ui` example audio backend (only `notefy-plugin` has audio output).

## Capabilities

### New Capabilities
- `note-audition-integration`: End-to-end wiring from timeline note clicks (`notefy-ui`) through `AuditionPlayer` to the plugin audio output (`notefy-plugin`).

### Modified Capabilities
<!-- None -->

## Impact
- Modifies `crates/notefy-plugin/src/{pipeline.rs,editor.rs}`.
- Completes the Phase 6 validation checkpoint.
