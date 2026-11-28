# Tasks

## 1. SMF Parser & MIDI File Import

- [ ] 1.1 Implement `pub fn midi_bytes_to_events(bytes: &[u8]) -> Result<Vec<NoteEvent>, String>` in `crates/notefy-dsp/src/midi.rs` supporting SMF Format 0 & 1, tempo meta events (`0xFF 0x51`), running status, and NoteOn/NoteOff pairing; add unit tests (`round_trip_smf_format0_events`, `parses_format1_with_tempo_change`, `rejects_invalid_and_smpte_midi`) and verify with `cargo test -p notefy-dsp midi`.
- [ ] 1.2 Add `pub open_midi: bool` to `UiActions` and `open_midi: egui::Rect` to `MenuRects` in `crates/notefy-ui/src/lib.rs`, render `File -> Open MIDI...` right below `Open Audio...`, and add unit test `file_menu_open_midi_emits_action` in `crates/notefy-ui/src/tests.rs` verified via `cargo test -p notefy-ui file_menu_open_midi_emits_action`.
- [ ] 1.3 Add `UiPipeline::load_midi_events(&mut self, events: Vec<NoteEvent>)` in `crates/notefy-plugin/src/pipeline.rs` (clearing `loaded_clip`, resetting board, loading notes, setting `playhead_sec` to max `end_sec`) and add `DialogKind::OpenMidi` + `.mid`/`.midi` drag-and-drop routing (`WM_DROPFILES` and `actions.dropped_audio`) in `crates/notefy-plugin/src/editor.rs`; add unit test `load_midi_events_replaces_board_and_clears_clip` in `crates/notefy-plugin/src/pipeline.rs` and verify with `cargo test -p notefy-plugin load_midi_events`.

## 2. Copy MIDI Guidance & Clipboard

- [ ] 2.1 Add hover tooltip on `File -> Copy MIDI` in `crates/notefy-ui/src/lib.rs` explaining `"Copy notes as Standard MIDI File (in FL Studio: Piano Roll menu -> File -> Paste from MIDI clipboard / Shift+Ctrl+V)"` and verify `cargo test -p notefy-ui copy_midi`.
- [ ] 2.2 Verify `win_clipboard::set_midi` in `crates/notefy-plugin/src/clip.rs` writes valid SMF Format 0 bytes under `"Standard MIDI File"` and run `cargo test -p notefy-plugin copy_midi_puts_smf_bytes_on_the_clipboard -- --ignored` on Windows.

## 3. Isolated Note Audition

- [ ] 3.1 Update `AuditionPlayer::trigger` in `crates/notefy-plugin/src/audition.rs` to always call `self.render_tone(&event, host_rate, a4_hz)` even when `clip` is `Some`; update tests `audition_clip_slice_matches_duration_and_fades_edges` (in `crates/notefy-plugin/src/audition.rs`) and `clicking_note_triggers_audition_through_process_channels` (in `crates/notefy-plugin/src/lib.rs`) to assert synthesized isolated frequency output, and verify with `cargo test -p notefy-plugin audition`.

## 4. Compact 60 px HUD

- [ ] 4.1 Set `pub const HUD_HEIGHT: f32 = 60.0;` in `crates/notefy-ui/src/theme.rs` and update `crates/notefy-ui/src/hud.rs` (`PILLS_STRIP_HEIGHT`, vertical padding, readout font sizes, tuning bar + confidence meter stack) so all elements fit cleanly inside `60.0` px; add/update HUD geometry tests in `crates/notefy-ui/src/tests.rs` asserting `conf_bar`, `tuning_bar`, and `pills` lie inside `[0, 60]` without overlap, verified via `cargo test -p notefy-ui`.

## 5. Host Transport Spacebar Passthrough

- [ ] 5.1 Surrender `egui` keyboard focus (`ctx.memory_mut(|m| m.surrender_focus(id))`) at the end of `NotefyUi::show` in `crates/notefy-ui/src/lib.rs` and after `ResizableWindow::show` in `crates/notefy-plugin/src/editor.rs`; add unit test `clicking_buttons_does_not_retain_focus_or_consume_space` in `crates/notefy-ui/src/tests.rs` verified via `cargo test -p notefy-ui clicking_buttons_does_not_retain_focus_or_consume_space`.

## 6. Manual Validation Checkpoint

- [ ] 6.1 [AGENT] Run full workspace verification: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1`, plus `cargo xtask bundle notefy-plugin --release`.
- [ ] 6.2 [USER] In FL Studio on Windows: (a) click `File -> Copy MIDI`, then in Piano Roll use `File -> Paste from MIDI clipboard` (`Shift+Ctrl+V`) and confirm notes paste; (b) test `File -> Open MIDI...` and drag-dropping a `.mid` file onto the plugin; (c) open an audio file, click a note block, and confirm only the isolated note pitch plays; (d) verify the top HUD is half height and legible; (e) click several plugin buttons/toggles and press `Space` to confirm FL Studio playback starts/stops without clicking the outer frame.

## 7. Definition of Done

- [ ] 7.1 All tasks above are ticked, all `AGENTS.md` workspace checks (`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `scripts/check-isolation.ps1`) pass, and a PR is created once implementation and verification complete.

## Workflow follow-up

- Create a pull request on GitHub once implementation and checks pass.
- Archive the change with `/openspec-archive-change` after review.
