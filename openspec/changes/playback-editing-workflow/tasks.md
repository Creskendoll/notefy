# Tasks

> **Parallel Execution Guide (for multi-agent / small-model implementation):**
> - **Wave 0 (Section 1)** MUST complete and merge first. It defines all shared structs, enums, and method signatures.
> - **Wave 1 (Sections 2–7)** contains **6 fully independent parallel tracks** with disjoint file ownership. Up to 6 agents can run these simultaneously in separate branches/worktrees without merge conflicts:
>   - **Track A (Section 2):** `crates/notefy-plugin/src/audition.rs`
>   - **Track B (Section 3):** `crates/notefy-ui/src/timeline/viewport.rs`, `crates/notefy-ui/src/timeline.rs`
>   - **Track C (Section 4):** `crates/notefy-ui/src/tab.rs`
>   - **Track D (Section 5):** `crates/notefy-plugin/src/settings.rs`, `crates/notefy-plugin/src/clip.rs`
>   - **Track E (Section 6):** `crates/notefy-plugin/src/lib.rs`
>   - **Track F (Section 7):** `crates/notefy-plugin/src/platform_drop.rs`
> - **Wave 2 (Section 8)** runs after Wave 1 merges and wires all tracks together in `notefy-ui/src/lib.rs`, `notefy-plugin/src/pipeline.rs`, and `notefy-plugin/src/editor.rs`.

---

## 1. Wave 0 — Shared Contracts & Data Structures (Sequential Prerequisite)

- [ ] 1.1 In `crates/notefy-dsp/src/history.rs`, add `pub const MIN_EDIT_NOTE_SEC: f64 = 0.020;` and implement `NoteHistory::next_free_id(&self) -> u64`, `NoteHistory::insert_manual_note(&mut self, ev: NoteEvent) -> Option<u64>`, and `NoteHistory::update_note(&mut self, id: u64, midi: u8, start_sec: f64, end_sec: f64) -> bool` per `design.md` Decision 2. Add unit tests `insert_manual_note_maintains_sorted_order`, `update_note_resorts_on_start_change`, `update_note_rejects_active_and_non_finite`, and `next_free_id_never_collides`. Verify with `cargo test -p notefy-dsp history`.
- [ ] 1.2 In `crates/notefy-ui/src/lib.rs`, add `NoteEditAction` (`Create { midi, start_sec, end_sec }`, `Update { id, midi, start_sec, end_sec }`), extend `UiActions` with `toggle_playback: bool`, `note_edit: Option<NoteEditAction>`, `confirm_reanalysis: bool`, `dismiss_reanalysis: bool`, extend `VisualizerSnapshot` with `is_playing: bool`, `reanalysis_pending_confirm: bool`, `external_file_hovering: bool`, and update all struct literal sites in `crates/notefy-ui` (including `examples/preview.rs` and tests) and `crates/notefy-plugin/src/editor.rs` with default `false` values. Verify with `cargo test --workspace`.
- [ ] 1.3 In `crates/notefy-plugin/src/pipeline.rs`, add `pub const AUDIO_CAPTURE_RING_CAPACITY: usize = 65_536;` and `pub const MAX_LIVE_AUDIO_SEC: f64 = 600.0;`, add `audition_flush_epoch: AtomicU32` with `bump_audition_flush(&self)` and `audition_flush_epoch(&self) -> u32` on `AudioShared`, and add `audio_capture_rx: Option<rtrb::Consumer<f32>>`, `live_audio: Vec<f32>`, `live_audio_sample_rate: f32`, `has_manual_edits: bool`, and `set_audio_capture_rx(&mut self, rx: rtrb::Consumer<f32>)` on `UiPipeline`. Add unit test `audio_shared_flush_epoch_increments`. Verify with `cargo test -p notefy-plugin pipeline`.

---

## 2. Wave 1 / Track A — Polyphonic Sine Playback & Settings Audio Previews (Parallel)

> **Owned file:** `crates/notefy-plugin/src/audition.rs`

- [ ] 2.1 In `crates/notefy-plugin/src/audition.rs`, add constants `PLAYBACK_LOOKAHEAD_SEC = 0.080`, `GATE_PREVIEW_DURATION_SEC = 0.200`, `GATE_PREVIEW_MIN_GAIN = 0.0001`, `GATE_PREVIEW_MAX_GAIN = 0.25`, and implement `AuditionPlayer::trigger_duration_preview(&mut self, duration_ms: f32, sample_rate: f32, a4_hz: f32)` (exact duration without 150 ms floor clamp, `fade = min(5 ms, duration / 4)`, gain `0.2`) and `AuditionPlayer::trigger_gate_preview(&mut self, noise_gate_db: f32, sample_rate: f32, a4_hz: f32)` (`200 ms`, linear gain `10_f32.powf(db / 20.0).clamp(0.0001, 0.25)`). Add unit tests `duration_preview_exact_20ms_and_10ms_fade`, `duration_preview_rejects_invalid_inputs`, `gate_preview_amplitude_matches_db`, and `gate_preview_clamps_extremes`. Verify with `cargo test -p notefy-plugin audition`.
- [ ] 2.2 In `crates/notefy-plugin/src/audition.rs`, implement streaming polyphonic sequence playback (`start_sequence`, `stop_sequence`, `is_sequence_playing`, `sequence_playhead_sec`, and sequence branch inside `pump`) per `design.md` Decision 1 (`f64` phase math, `1.0 / sqrt(N)` overlap normalization, `[-1.0, 1.0]` clamp, wrap-to-zero when `start_sec >= end_sec - 0.010`, auto-stop at `end_sec + 0.050`, 80 ms lookahead cap). Add unit tests `sequence_single_note_matches_audition_pitch_and_gain`, `sequence_8_voices_never_clips_or_emits_nan`, `sequence_wraps_to_zero_at_end`, `sequence_auto_stops_after_last_note`, and `sequence_lookahead_bounds_ring_occupancy` covering `44100`, `48000`, and `96000 Hz`. Verify with `cargo test -p notefy-plugin audition`.

---

## 3. Wave 1 / Track B — Piano Roll Note Creation, Move & Resize (Parallel)

> **Owned files:** `crates/notefy-ui/src/timeline/viewport.rs`, `crates/notefy-ui/src/timeline.rs`

- [ ] 3.1 In `crates/notefy-ui/src/timeline/viewport.rs`, add constants `NOTE_EDGE_GRAB_PX = 6.0`, `NOTE_MIN_RESIZE_WIDTH_PX = 14.0`, `DEFAULT_NEW_NOTE_SEC = 0.25`, `MIN_EDIT_NOTE_SEC = 0.020`, `DRAG_THRESHOLD_PX = 4.0`, plus `pub fn y_to_midi(y: f32, rect: egui::Rect, lo_midi: f32, hi_midi: f32) -> u8`, `pub enum NoteHitZone { Body, LeftEdge, RightEdge }`, and `pub fn hit_test_note_zone(pos: egui::Pos2, note_rect: egui::Rect) -> Option<NoteHitZone>`. Add unit tests `y_to_midi_roundtrips_midi_to_y`, `y_to_midi_clamps_to_0_127`, `hit_test_note_zone_edges_and_body`, and `hit_test_note_zone_narrow_note_is_body_only`. Verify with `cargo test -p notefy-ui viewport`.
- [ ] 3.2 In `crates/notefy-ui/src/timeline.rs`, add `PianoDragKind` / `PianoDragState` (stored on `NotefyViewState` in `lib.rs` via `pub(crate)` or inside `timeline.rs` via `egui` temp state — use `timeline::PianoDragState` stored in `egui::Context` temp data keyed by `Id::new("notefy_piano_drag")` so Track B touches zero lines in `lib.rs`). Implement primary-click/drag on empty space (create note), body drag (move time + pitch), left/right edge drag (resize with `ResizeHorizontal` cursor and `MIN_EDIT_NOTE_SEC` / `start_sec >= 0.0` clamping), skip editing on `is_active == true` notes, preserve single-click audition on `< DRAG_THRESHOLD_PX` click, move double-click auto-frame reset to the piano-key gutter, and emit `actions.note_edit` + `actions.audition_note` on release. Add headless egui tests `piano_click_empty_creates_note`, `piano_drag_body_moves_note`, `piano_drag_edges_resize_note_with_min_duration`, `piano_active_note_cannot_be_edited`, and `piano_simple_click_still_auditions`. Verify with `cargo test -p notefy-ui timeline`.

---

## 4. Wave 1 / Track C — Guitar Tab Note Creation, Move, Resize & Fret Edit (Parallel)

> **Owned file:** `crates/notefy-ui/src/tab.rs`

- [ ] 4.1 In `crates/notefy-ui/src/tab.rs`, add `y_to_string_idx(y: f32, string_count: usize, staff_rect: egui::Rect) -> usize` (exact inverse of `string_y`), store `TabEditState` (`selected_note_id: Option<u64>`, `drag: Option<TabDragState>`) in `egui::Context` temp data keyed by `Id::new("notefy_tab_edit")` (so Track C touches zero lines in `lib.rs`), and implement:
  - Primary click on empty string space creates open-string note (`midi = profile.strings[s]`, `duration = 0.25 s`), selects it, and auditions it.
  - Primary drag on tab badge body moves horizontally in time and vertically across strings keeping `orig_fret` (`new_midi = (profile.strings[new_s] as u16 + orig_fret as u16).min(127) as u8`), painting a live preview and emitting `NoteEditAction::Update` + audition on release.
  - Primary drag within `6 px` of left/right edge (when badge width `> 14 px`) resizes `start_sec` / `end_sec` with `ResizeHorizontal` cursor and `>= 0.020 s` / `>= 0.0 s` clamping.
  - Right-click on a completed tab badge emits `actions.delete_note_id = Some(ev.id)`.
  - When a tab note is selected and `!ctx.wants_keyboard_input()`, `ArrowUp`/`+`/`=` increments fret (up to `profile.max_fret`) and `ArrowDown`/`-` decrements fret (down to `0`), emitting `NoteEditAction::Update` + audition.
  - Ignore editing for `ev.is_active == true`.
- [ ] 4.2 In `crates/notefy-ui/src/tab.rs`, add headless egui tests `tab_click_empty_creates_open_string_note`, `tab_vertical_drag_changes_string_preserving_fret`, `tab_horizontal_drag_and_edge_resize`, `tab_keyboard_adjusts_and_clamps_fret`, and `tab_right_click_deletes_note`. Verify with `cargo test -p notefy-ui tab`.

---

## 5. Wave 1 / Track D — Settings Feedback & Zero-Decode Re-analysis Clip Source (Parallel)

> **Owned files:** `crates/notefy-plugin/src/settings.rs`, `crates/notefy-plugin/src/clip.rs`

- [ ] 5.1 In `crates/notefy-plugin/src/settings.rs`, add `DetectionSettings` (`noise_gate_db`, `max_voices`, `min_confidence`, `min_note_ms`, `a4_hz`), `pub fn detection_settings(params: &NotefyParams) -> DetectionSettings`, and `SettingsFeedback` (`preview_duration_ms: Option<f32>`, `preview_gate_db: Option<f32>`, `immediate: bool`). Update `settings::show(...) -> SettingsFeedback` to inspect the `egui::Response` of `noise_gate_db` and `min_note_ms` `ParamSlider`s (`drag_stopped() || changed()` sets `immediate = drag_stopped()`). Add unit tests `detection_settings_ignores_display_only_params` and `settings_slider_change_emits_feedback`. Verify with `cargo test -p notefy-plugin settings`.
- [ ] 5.2 In `crates/notefy-plugin/src/clip.rs`, add `ClipSource::Decoded(Arc<LoadedClip>)` and update `run_job()` so `ClipSource::Decoded(clip)` skips `decode_audio()`, runs `PitchDetector` + `NoteTracker` + `NoteHistory` directly on `clip.samples`, and returns `Finished(AnalyzedClip)` preserving `Arc<LoadedClip>`. Add unit test `decoded_clip_source_reanalyzes_without_disk_io` verifying different `noise_gate_db` / `min_note_ms` values produce updated `NoteEvent`s from the same `Arc<LoadedClip>`. Verify with `cargo test -p notefy-plugin clip`.

---

## 6. Wave 1 / Track E — Audio-Thread Flush & Lock-Free Live Capture Ring (Parallel)

> **Owned file:** `crates/notefy-plugin/src/lib.rs`

- [ ] 6.1 In `crates/notefy-plugin/src/lib.rs`, add `audio_capture_tx: rtrb::Producer<f32>`, `audio_capture_rx: Option<rtrb::Consumer<f32>>`, `pub fn take_audio_capture_rx(&mut self) -> Option<rtrb::Consumer<f32>>`, and `last_audition_flush_epoch: u32` to `NotefyPlugin`.
- [ ] 6.2 In `NotefyPlugin::capture()`, after pushing channels into `self.detector`, push mono downmix (`0.5 * (L + R)` for stereo, `s` for mono) into `self.audio_capture_tx` (dropping silently on `Err`, zero allocations/locks). In `NotefyPlugin::mix_audition()`, check `self.shared.audition_flush_epoch() != self.last_audition_flush_epoch`; if changed, update `last_audition_flush_epoch` and drain `while self.audition_rx.pop().is_ok() {}` before mixing.
- [ ] 6.3 In `crates/notefy-plugin/src/lib.rs`, add unit tests `capture_pushes_mono_samples_and_skips_when_standalone_or_closed`, `mix_audition_flushes_ring_on_epoch_bump`, and extend the existing `assert_no_alloc` real-time safety test to cover both live audio capture pushing and audition ring flush during `process_channels()`. Verify with `cargo test -p notefy-plugin --lib`.

---

## 7. Wave 1 / Track F — Cross-Platform Standalone File Drop Module (Parallel)

> **Owned file:** `crates/notefy-plugin/src/platform_drop.rs`

- [ ] 7.1 Create `crates/notefy-plugin/src/platform_drop.rs` exporting `DropState` (`paths: Mutex<Vec<PathBuf>>`, `hovering: AtomicBool`, `repaint_ctx: Mutex<Option<egui::Context>>`, with methods `push_paths`, `take_paths`, `set_hovering`, `is_hovering`, `set_ctx`, `request_repaint`).
- [ ] 7.2 Implement `#[cfg(target_os = "windows")] pub mod win_drop` in `platform_drop.rs` (migrated from `editor.rs`) with two fixes: (a) call `drop_state.request_repaint()` inside `wnd_proc` on `WM_DROPFILES` so an idle standalone window wakes immediately, and (b) when `is_standalone == true`, always call `RevokeDragDrop(parent)`, `DragAcceptFiles(parent, 1)`, and `subclass(parent, ...)` even if `parent`'s class name is not `Baseview-*`, in addition to any `Baseview-*` child.
- [ ] 7.3 Implement `#[cfg(target_os = "macos")] pub mod mac_drop` in `platform_drop.rs` using direct Objective-C runtime FFI (`objc_msgSend`, `class_addMethod` / swizzling on the spawned `NSView` for `draggingEntered:`, `draggingExited:`, `performDragOperation:`, and `registerForDraggedTypes:@[NSPasteboardTypeFileURL]`), keyed by `ns_view as usize`, active only when `is_standalone == true`, updating `DropState::hovering`, pushing dropped paths, and calling `request_repaint()`.
- [ ] 7.4 Add platform-agnostic unit tests in `crates/notefy-plugin/src/platform_drop.rs` (`drop_state_queues_and_drains_paths`, `drop_state_hover_flag_toggles`, `drop_state_ignores_unsupported_extensions_helper`) and verify Windows compilation/tests with `cargo test -p notefy-plugin platform_drop` (plus macOS CI build check in PR).

---

## 8. Wave 2 — UI, Pipeline & Editor Integration (Sequential after Wave 1)

- [ ] 8.1 In `crates/notefy-ui/src/lib.rs`, wire:
  - Global keyboard shortcuts in `NotefyUi::show()` guarded by `!ctx.wants_keyboard_input()`: `Space` (`actions.toggle_playback` when `(standalone || !follow_host) && !events.is_empty()`), `Ctrl/Cmd+S` (`actions.export_midi` when `!events.is_empty()`), `Ctrl/Cmd+O` (`actions.open_audio`).
  - Shortcut hint labels (`Ctrl+O`/`Cmd+O`, `Ctrl+S`/`Cmd+S`) on `File -> Open Audio...` and `File -> Export MIDI...`.
  - Toolbar `Play` / `Stop` button (disabled when `(!standalone && follow_host) || events.is_empty()`).
  - Non-blocking inline confirmation banner when `snapshot.reanalysis_pending_confirm == true` showing message `"Settings changed — re-analyze audio and discard manual edits?"` with `Re-analyze (discard edits)` (`actions.confirm_reanalysis = true`) and `Keep edits` (`actions.dismiss_reanalysis = true`) buttons.
  - Pass `snapshot.external_file_hovering || !i.raw.hovered_files.is_empty()` to `timeline::paint_drop_overlay()`.
  - Add headless egui tests `shortcuts_ctrl_s_and_ctrl_o_and_space_work_and_respect_focus`, `play_button_disabled_when_following_host_or_empty`, and `reanalysis_banner_emits_confirm_and_dismiss`. Verify with `cargo test -p notefy-ui`.
- [ ] 8.2 In `crates/notefy-plugin/src/pipeline.rs`, wire:
  - Store `loaded_clip: Option<Arc<LoadedClip>>` instead of `Option<LoadedClip>`.
  - Drain `audio_capture_rx` into `live_audio` (capped at `MAX_LIVE_AUDIO_SEC * sample_rate`) during `pump_at()` when recording live audio; discard when clip is loaded; clear on `clear_history`, `load_midi_events`, `begin_clip_load`, or sample rate change.
  - Implement `toggle_playback(&mut self, shared: &AudioShared, a4_hz: f32)`, `stop_playback(&mut self, shared: &AudioShared)`, `is_playing(&self) -> bool`, `trigger_duration_preview(&mut self, shared: &AudioShared, ms: f32, a4_hz: f32)`, `trigger_gate_preview(&mut self, shared: &AudioShared, db: f32, a4_hz: f32)`, `apply_note_edit(&mut self, edit: NoteEditAction) -> Option<NoteEvent>` (sets `has_manual_edits = true`), `has_manual_edits(&self) -> bool`, `clear_manual_edits(&mut self)`, `has_reanalysis_audio(&self) -> bool`, `reanalysis_source(&self) -> Option<Arc<LoadedClip>>`, and `finish_reanalysis_clip(&mut self, analyzed: AnalyzedClip, keep_live_audio: bool)`.
  - Update `pump_audition()` to sync `playhead_sec` from `audition_player.sequence_playhead_sec(...)` while playing; stop playback and bump flush epoch on `seek_to`, `clear_history`, `delete_note` (if empty), or `set_follow_host(true)`.
  - Add unit tests `pipeline_live_audio_respects_cap_and_resets`, `pipeline_playback_toggle_and_follow_host_stop`, `pipeline_manual_edit_sets_flag_and_updates_history`, and `pipeline_reanalysis_source_prefers_loaded_clip_then_live_audio`. Verify with `cargo test -p notefy-plugin pipeline`.
- [ ] 8.3 In `crates/notefy-plugin/src/editor.rs`, wire everything cleanly:
  - Declare `pub mod platform_drop;` in `crates/notefy-plugin/src/lib.rs`, remove the old inline `mod win_drop` from `editor.rs`, and hook `platform_drop::win_drop::install` (Windows) and `platform_drop::mac_drop::install` (macOS) in `EditorWithStandalone::spawn()`, passing `Arc<DropState>` and calling `drop_state.set_ctx(ctx.clone())` in `update()`.
  - Pass `audio_capture_rx` from `NotefyPlugin::take_audio_capture_rx()` into `UiPipeline`.
  - Handle `actions.toggle_playback`, `actions.note_edit`, `actions.confirm_reanalysis`, `actions.dismiss_reanalysis`, and `SettingsFeedback` (with `250 ms` drag throttle + immediate on release).
  - Track `last_detection_settings`, `reanalysis_due_at` (`150 ms` debounce), and `reanalysis_pending_confirm`; spawn `ClipAnalysisJob` with `ClipSource::Decoded(clip)` when debounce elapses or user confirms; request continuous repaints while `pipeline.is_playing()` or `reanalysis_due_at.is_some()`.
  - Add integration tests `editor_settings_change_debounces_and_reanalyzes_clip`, `editor_manual_edit_triggers_confirmation_banner_before_reanalysis`, and `editor_settings_preview_throttles_drag_and_plays_on_release`. Verify with `cargo test -p notefy-plugin`.
- [ ] 8.4 Update project documentation and screenshots to reflect the new features:
  - Update `README.md` (and `docs/development.md` if applicable) to document note playback (`Space` / toolbar `Play`/`Stop`), manual note editing (add/move/resize/delete in Piano Roll and Guitar Tab, plus Guitar Tab fret adjustment), keyboard shortcuts (`Ctrl/Cmd+S`, `Ctrl/Cmd+O`), settings audio previews (`Min Note Duration`, `Noise Gate`), standalone file drag-and-drop (Windows & macOS), and automatic debounced re-analysis with manual-edit confirmation.
  - Refresh `docs/preview.png` and `docs/preview-poly.png` so they reflect the updated UI (including the toolbar `Play`/`Stop` button). Verify links and rendered markdown in `README.md` reference existing image files.

---

## 9. Manual Validation Checkpoint

- [ ] 9.1 `[AGENT]` Run full automated workspace suite and crate-isolation check:
  - `cargo fmt --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - `scripts/check-isolation.ps1` (Windows)
- [ ] 9.2 `[USER]` Standalone playback & editing check (Windows `notefy.exe`):
  - Drag and drop a `.wav` file onto the idle standalone window -> verify analysis starts immediately without moving the mouse.
  - Press `Space` -> verify polyphonic sine-wave playback plays all notes and playhead advances; press `Space` again -> verify audio stops immediately.
  - Add, move, resize, and right-click delete notes in both Piano Roll and Guitar Tab (including vertical cross-string drag and `+`/`-` fret adjustment).
  - Press `Ctrl+S` -> verify Save MIDI dialog opens; press `Ctrl+O` -> verify Open Audio dialog opens.
  - Adjust `Min Note Duration` and `Noise Gate` sliders -> verify audible duration and volume preview tones play smoothly without clicks.
  - Change `Noise Gate` after a manual edit -> verify confirmation banner appears; click `Keep edits`, then change again and click `Re-analyze (discard edits)` to confirm notes regenerate.
- [ ] 9.3 `[USER]` VST3 / FL Studio check (Windows):
  - Load Notefy VST3 in FL Studio, record a short melody with `Follow Host` on -> verify `Play` button and `Space` are disabled.
  - Turn `Follow Host` off -> press `Space` to play back the recorded notes as sine waves.
  - Change `Min Note Duration` or `Noise Gate` -> verify live-recorded audio automatically re-analyzes into updated notes.
- [ ] 9.4 `[USER]` macOS standalone drop check (optional if macOS Apple Silicon machine available; otherwise verified by `macos-latest` CI build):
  - Drag and drop a `.wav` file from Finder onto the macOS standalone window -> verify hover overlay shows and file loads immediately.

---

## 10. Definition of Done

- [ ] 10.1 Every task checkbox above (`1.1` through `9.4` as applicable, with `[USER]` tests clearly reported) is ticked and all root `AGENTS.md` checks pass:
  - `cargo fmt --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - `scripts/check-isolation.ps1`
  - `openspec validate playback-editing-workflow --strict`
