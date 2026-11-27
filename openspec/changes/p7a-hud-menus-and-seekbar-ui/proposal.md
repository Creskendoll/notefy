# Proposal: P7A — HUD Menus, Confidence Meter Relocation, Hover Cleanup & Playlist Seek Bar UI

- **Read first:** `openspec/PLAN.md`, `openspec/CONTRACTS.md` (§5.5)
- **Depends on:** `p6c-audition-wiring` (Phase 6 checkpoint)
- **Parallelizable with:** `p7b-params-and-history-punchin`
- **Owned Crates / Files:** `crates/notefy-ui/src/{lib.rs,hud.rs,timeline.rs,theme.rs}`, `crates/notefy-ui/examples/preview.rs` (do not edit `Cargo.toml` or `Cargo.lock`)

## Why
Users reported several UX rough edges in the visualizer UI: the confidence meter clutters the HUD by default, `Open` and `MIDI` sit as inline buttons instead of a traditional menu, the note hover tooltip shows unhelpful relative timestamps, the `Freeze` and `Live` toggles are unintuitive, and the timeline lacks an FL Studio playlist-style seek bar and starts playback recording away from the left edge instead of from the beginning of the timeline.

## What Changes
- **Traditional `File` menu bar (`lib.rs`, `hud.rs`):**
  - Add a slim top menu bar (`egui::menu::bar`) with a `File` submenu containing `Open Audio...` (`actions.open_audio = true`) and `Export MIDI...` (disabled when `snapshot.events.is_empty()`, `actions.export_midi = true`).
  - Remove the inline `Open` and `MIDI` buttons from the HUD right-hand control row.
- **Confidence meter hidden by default & relocated (`lib.rs`, `hud.rs`):**
  - Add `NotefyUi::set_show_confidence_meter(&mut self, show: bool)` (default `false` in `NotefyUi::new()`).
  - Remove the confidence / signal meters from the right-hand HUD block.
  - When enabled, render a compact confidence bar directly underneath the center note pitch (cents tuning) bar; when disabled (default), omit it.
- **Remove `Freeze` and `Live` HUD toggles (`hud.rs`, `lib.rs`, `timeline.rs`):**
  - Remove the `Freeze` and `Live` buttons from the HUD right controls (leaving `Clear` and `#`/`b`).
  - Keep `NotefyUi::set_frozen` / `NotefyUi::set_follow_live` / `NotefyUi::is_frozen` as temporary compatibility shims so `notefy-plugin` compiles untouched on this parallel branch (`p7c` removes the call in `editor.rs`).
- **FL Studio playlist-style seek bar & left-anchored playback (`lib.rs`, `timeline.rs`, `theme.rs`):**
  - Add `pub seek_to_sec: Option<f64>` (default `None`) to `UiActions`.
  - Add a top time-ruler / seek bar strip (`RULER_HEIGHT = 22.0` px) above the piano-roll canvas (aligned to `canvas_rect`, right of the pitch gutter) with time tick labels (`m:ss`) and a draggable playhead handle.
  - Clicking or dragging on the seek bar computes the target time `t >= 0.0` and emits `actions.seek_to_sec = Some(t)`.
  - Render the vertical playhead line at `time_to_x(snapshot.now_sec, view_end_sec, view_span_sec, canvas_rect)` instead of hardcoding it to the right edge of the canvas.
  - Start the viewport at `view_start_sec = 0.0` so recording from `0.0` progresses from the left edge of the timeline (matching opened audio files), and auto-scroll the viewport whenever the advancing playhead passes the visible right edge (unless the user manually pans away).
- **Remove finite timeline window coupling (`timeline.rs`, `theme.rs`):**
  - Ignore `snapshot.window_sec` overrides once initialized to `DEFAULT_WINDOW_SEC` (`10.0` s) and allow horizontal zoom out up to `total_duration_sec.max(MAX_WINDOW_SEC)` so there is no fixed finite window limit.
- **Hover tooltip cleanup (`timeline.rs`):**
  - Remove the relative time / duration line (`{rel_start:.2} s -> {rel_end:.2} s ({dur_ms} ms)`) from the note hover tooltip, keeping only the note name and `Cents` / `Conf`.

**Out of Scope:**
- Guitar tab / fretboard mapping (Iteration 2).
- Host parameter changes, Settings drawer changes, and `NoteHistory` punch-in truncation (`p7b-params-and-history-punchin`).
- Plugin wiring of `seek_to_sec`, `show_confidence_meter`, recording time anchoring, and mute persistence (`p7c-seek-recording-and-mute-wiring`).

## Capabilities

### New Capabilities
- `playlist-seekbar-and-menus-ui`: Traditional `File` submenu (`Open Audio...`, `Export MIDI...`), opt-in confidence meter under the pitch bar, simplified hover tooltip, removal of `Freeze`/`Live` toggles, and an FL Studio-style interactive top seek bar with left-anchored playback viewport.

### Modified Capabilities
<!-- None -->

## Impact
- Modifies `crates/notefy-ui/src/{lib.rs,hud.rs,timeline.rs,theme.rs}` and `crates/notefy-ui/examples/preview.rs` only.
- Additive/non-breaking on `UiActions` (`seek_to_sec: Option<f64>` defaults to `None`) and `NotefyUi` (`set_show_confidence_meter`), so `notefy-plugin` builds and passes tests on this branch without cross-crate edits.
