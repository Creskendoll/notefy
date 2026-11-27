# Proposal: P7B — Settings Cleanup, Transport-First Default & History Punch-In Helper

- **Read first:** `openspec/PLAN.md`, `openspec/CONTRACTS.md` (§5.4, §7)
- **Depends on:** `p6c-audition-wiring` (Phase 6 checkpoint)
- **Parallelizable with:** `p7a-hud-menus-and-seekbar-ui`
- **Owned Crates / Files:** `crates/notefy-dsp/src/history.rs`, `crates/notefy-plugin/src/{params.rs,settings.rs}` (plus updating `with_test_values` call sites in `crates/notefy-plugin/src/lib.rs` tests if the helper signature changes; do not edit `Cargo.toml` or `Cargo.lock`)

## Why
Users found the `Timeline Window` setting confusing now that the board has no fixed finite window, wanted the confidence meter hidden by default with a setting to enable it, wanted recording to follow song playback by default, and need `NoteHistory` to support punch-in recording when the user moves the seek bar back to an earlier timestamp.

## What Changes
- **Punch-in history helper (`crates/notefy-dsp/src/history.rs`):**
  - Add `NoteHistory::truncate_from(&mut self, time_sec: f64)` to drop events starting at or after `time_sec` and clamp any event spanning `time_sec` (`start_sec < time_sec < end_sec`) to `end_sec = time_sec, is_active = false`, preserving chronological order for seek-bar re-recording.
- **Host parameters (`crates/notefy-plugin/src/params.rs`):**
  - **BREAKING (pre-release param set):** Remove `timeline_window_sec` (`window_sec`) from `NotefyParams` — there is no fixed finite timeline window.
  - Add `#[id = "show_confidence"] pub show_confidence_meter: BoolParam` (default `false`, name `"Show Confidence Meter"`).
  - Change `sync_transport` default from `false` to `true` so recording follows host song playback by default.
  - Keep `accidental_style` (`Accidentals`) because it controls sharp (`C#`) vs flat (`Db`) note naming across the HUD, gutter, and timeline.
- **Settings drawer (`crates/notefy-plugin/src/settings.rs`):**
  - Remove the `Timeline Window` slider row and `window_sec()` helper; `sync_pipeline` no longer pushes a fixed window size.
  - Add a `"Show Confidence Meter"` checkbox row bound to `params.show_confidence_meter`.
  - Keep `"Accidentals"` and attach a brief hover tooltip explaining sharps (`C#`) vs flats (`Db`).
  - Keep `"Sync Transport"` (now checked by default) so standalone / free-run users can still disable transport gating if needed.

**Out of Scope:**
- Guitar tab / fretboard mapping (Iteration 2).
- `notefy-ui` widget changes (`p7a-hud-menus-and-seekbar-ui`).
- Wiring `show_confidence_meter`, `seek_to_sec`, recording time anchoring, and mute-safe `UiPipeline` reset (`p7c-seek-recording-and-mute-wiring`).

## Capabilities

### New Capabilities
- `history-punchin-and-settings`: `NoteHistory::truncate_from` for chronological punch-in recording, removal of the finite `Timeline Window` parameter, opt-in `Show Confidence Meter` parameter (default off), and transport-synced recording enabled by default.

### Modified Capabilities
<!-- None -->

## Impact
- Modifies `crates/notefy-dsp/src/history.rs`, `crates/notefy-plugin/src/{params.rs,settings.rs}`, and test helper call sites in `crates/notefy-plugin/src/lib.rs`.
- Disjoint from `p7a-hud-menus-and-seekbar-ui` (`crates/notefy-ui/**`); both branches pass full workspace checks independently.
