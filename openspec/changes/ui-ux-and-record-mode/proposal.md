# Proposal

## Why

Notefy's current recording and timeline controls create unnecessary friction in daily DAW and standalone use: the `Follow Host` toggle blocks timeline playback and grays out Silence Auto-Stop, the Play/Stop button sits in the top menu bar far from the seek ruler, the Piano Roll cannot be collapsed to give Guitar Tab more room, and the "Settings changed" re-analysis prompt blends into the dark background with unstyled buttons. These five targeted UI/UX and recording workflow changes make recording predictable, keep playback always accessible next to the ruler, let users focus on Guitar Tab when desired, and make destructive re-analysis prompts unmistakable.

## What Changes

- **Play/Stop icon button on the note bar**: Remove the `Play` / `Stop` text button from the top menu bar and add a compact icon button (`▶` / `■`) inside the time-ruler gutter corner next to the `|<` (reset seek) button, on the topmost strip above the `"Piano Roll"` header. Widen `GUTTER_WIDTH` from `48.0` px to `56.0` px so both icon buttons fit cleanly and remain aligned with both the Piano Roll gutter and the Guitar Tab string-label gutter.
- **Replace `Follow Host` with `Record` mode** (**BREAKING** behavior change for DAW transport sync):
  - Rename the top-bar toggle and host parameter display name from `"Follow Host"` to `"Record"` (preserving `#[id = "sync_transport"]` for DAW project/preset compatibility; default `true`).
  - When `Record` is active (`true`), any incoming voiced audio (`frame.voice_count > 0`) triggers auto-recording regardless of DAW `host_playing` transport state, and recording auto-stops after `silence_stop_sec` of continuous silence (trimming trailing silence).
  - When `Record` is inactive (`false`), Notefy is disarmed and ignores all incoming live audio (no capture, no playhead advance).
  - Keep `Silence Auto-Stop` always enabled in the Settings panel (no longer disabled when `Record` is active; still hidden in standalone mode).
  - Allow timeline playback (Play/Stop icon button and `Space` shortcut) even while `Record` is active. If incoming voiced audio arrives while playback is running and `Record` is active, playback stops immediately and recording begins.
- **Collapsible Piano Roll view**: Add a `"Piano Roll"` `CollapsingHeader` bar matching the Guitar Tab and Settings headers, backed by a new persisted host `BoolParam` (`#[id = "show_piano"]`, default `true`). The `"Piano Roll"` header sits directly below the time ruler (so `|<` / Play/Stop stay on top), the pitch gutter and note-grid canvas collapse when it is collapsed, and an expanded Guitar Tab panel expands to fill the freed vertical height. The horizontal scrollbar stays pinned to the bottom of the window, below the Guitar Tab panel, in both states.
- **Settings values reset to defaults**: Add a `"Reset"` button to the Settings drawer next to every row whose value differs from its default, so users can restore a single setting without resetting the whole panel.
- **Loading indicator during settings re-analysis**: Show the existing top-right loading indicator (with label and progress bar) while settings re-analysis is running, matching the indicator already shown for dropped-in audio files.
- **Yellow warning styling for the "Settings changed" prompt**: Render the re-analysis confirmation strip as a distinct yellow/amber warning banner (`WARNING_BANNER_BG` fill, `TUNE_AMBER` border and warning text) with explicit inner padding and horizontal margin between elements.
- **Styled buttons and hover cursor in the "Settings changed" prompt**: Style `"Re-analyze (discard edits)"` with the destructive fill (`BTN_DESTRUCTIVE_BG`) and `"Keep edits"` with the primary fill (`BTN_PRIMARY_BG`), and apply the pointing-hand hover cursor (`CursorIcon::PointingHand`) to both buttons.

## Capabilities

### New Capabilities

- `record-mode`: Armable `Record` toggle replacing `Follow Host`, sound-triggered auto-recording with always-enabled Silence Auto-Stop, disarmed audio ignore, playback/recording handoff, and per-row `"Reset"` buttons in the Settings drawer.
- `timeline-playback-control`: Ruler-corner Play/Stop icon button positioned next to `|<` on the topmost strip above the `"Piano Roll"` header, with aligned `56.0` px gutter geometry.
- `collapsible-piano-view`: Collapsible Piano Roll panel with persisted `show_piano` parameter, `"Piano Roll"` header below the time ruler, a bottom-pinned horizontal scrollbar below Guitar Tab, and automatic height reclamation by expanded Guitar Tab.
- `reanalysis-warning-banner`: High-visibility yellow/amber warning banner for pending re-analysis with padded layout, primary/destructive button styling, pointing-hand hover cursors, and a top-right loading indicator while re-analysis runs.

### Modified Capabilities

<!-- `openspec/specs/` currently has no baseline spec files; all four capabilities above are introduced as new specs. -->

## Impact

- **Dependencies**: No new crates or external dependencies. All changes use existing `egui 0.31`, `nih_plug` (pinned git rev), `rtrb`, and `notefy-dsp`.
- **Owned crates and files**:
  - `crates/notefy-ui`: `src/theme.rs`, `src/lib.rs`, `src/timeline.rs`, `src/hud.rs` (test helper), `src/tests.rs`, `src/timeline/tests.rs`, `examples/preview.rs`.
  - `crates/notefy-plugin`: `src/params.rs`, `src/lib.rs`, `src/pipeline.rs`, `src/pipeline/tests.rs`, `src/settings.rs`, `src/editor.rs`.
  - `crates/notefy-dsp`: Untouched (crate isolation preserved).
- **Audio thread safety**: `NotefyPlugin::capture()` replaces its `!host_playing` branch with `!self.params.sync_transport.value()` (single lock-free atomic read); zero allocations, locks, or I/O added.
- **Out of scope**:
  - Changes to pitch detection, multi-F0 DSP algorithms, or `notefy-dsp`.
  - Adding a separate DAW-transport-sync mode alongside `Record`.
  - Changing the `sync_transport` parameter ID (kept as `"sync_transport"` for project compatibility).
  - Adding live recording in standalone mode (standalone continues to skip live capture and hide `Record` and `Silence Auto-Stop`).
  - Persisting user-dragged Piano Roll height (Piano Roll is binary expanded/collapsed and fills remaining space when expanded).
