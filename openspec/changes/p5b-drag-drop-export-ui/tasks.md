# Tasks: P5B — Drag-and-Drop Overlay & Export/Open UI Controls

## Implementation
- [x] **5B.1** In `crates/notefy-ui/src/lib.rs`, add `DroppedAudio` and extend `UiActions` with `export_midi`, `open_audio`, and `dropped_audio`; capture `hovered_files` and `dropped_files` from `egui::Context`.
- [x] **5B.2** In `crates/notefy-ui/src/timeline.rs` and `theme.rs`, render the translucent drop-zone overlay when files are hovered over the window.
- [x] **5B.3** In `crates/notefy-ui/src/hud.rs`, add compact `Open` and `MIDI` buttons (disabling `MIDI` when `snapshot.events.is_empty()`) and update `HudButtonRects` for tests.

## Tests
- [x] **5B.4** Add unit tests in `crates/notefy-ui/src/lib.rs`:
  - `dropped_file_populates_ui_actions`
  - `midi_button_disabled_when_empty_and_enabled_with_events`
  - `open_button_emits_open_audio_action`
  - `hud_fits_at_480px_min_width`

## Verification
- [x] **5B.5** `[AGENT]` Run `cargo fmt --check`, `cargo clippy -p notefy-ui --all-targets -- -D warnings`, and `cargo test -p notefy-ui`.

## Definition of Done
All checkboxes ticked, `notefy-ui` tests/clippy/fmt pass on branch `p5b-drag-drop-export-ui`, and `notefy-ui` remains free of `nih_plug`, `symphonia`, and `rfd`.
