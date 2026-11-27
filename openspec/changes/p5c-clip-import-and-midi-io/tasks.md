# Tasks: P5C — Audio Clip Decoding, Offline Analysis & MIDI Save I/O

## Implementation
- [x] **5C.1** Add `symphonia` and `rfd` to workspace `Cargo.toml` and `crates/notefy-plugin/Cargo.toml` (update `Cargo.lock`).
- [x] **5C.2** Create `crates/notefy-plugin/src/clip.rs` with `LoadedClip`, `AnalyzedClip`, `decode_audio()`, and `analyze_clip()`.
- [x] **5C.3** Update `crates/notefy-plugin/src/pipeline.rs` with `loaded_clip` storage, `load_analyzed_clip()`, and `loaded_clip()` getter.
- [x] **5C.4** Update `crates/notefy-plugin/src/editor.rs` to handle `dropped_audio`, `open_audio` (`rfd` open dialog), and `export_midi` (`rfd` save dialog + `notefy_dsp::midi::events_to_midi_bytes`).

## Tests
- [x] **5C.5** Add unit/integration tests in `crates/notefy-plugin/src/clip.rs` and `pipeline.rs`:
  - `decode_and_analyze_synthetic_wav_detects_a4`
  - `load_analyzed_clip_clears_previous_notes`
  - `corrupt_audio_bytes_returns_err_without_panic`
  - `export_midi_writes_valid_header_to_temp_file`

## Verification
- [x] **5C.6** `[AGENT]` Run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `scripts/check-isolation.ps1`.
- [ ] **5C.7** `[USER]` Run standalone (`cargo run -p notefy-plugin --release`) and VST3 in FL Studio: drag-drop a `.wav`/`.mp3` onto the window, verify old notes clear and clip notes render, then click `MIDI` and import the saved `.mid` into FL Studio's Piano Roll.

## Definition of Done
All checkboxes ticked, workspace fmt/clippy/tests/isolation pass, and `[USER]` Phase 5 checkpoint verified.
