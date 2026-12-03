# Tasks

> **Parallel Execution Guide for Small Coding Agents**
>
> Priority prefixes: **`p1`** = Must Fix (crashes, unsafe/leak hazards, data loss, corruption bugs), **`p2`** = Should Fix (scale/memory bounds, hot-path perf, timeline edge cases, CI/tooling gaps), **`p3`** = Nice to Have (dead code, duplication, per-frame polish).
>
> - **Wave 1 (Sections 1–8) — 8 AGENTS IN PARALLEL (zero file overlap):**
>   - **Agent 1 (`p1-midi-hardening`)**: `crates/notefy-dsp/src/midi.rs`, `crates/notefy-dsp/tests/midi.rs`
>   - **Agent 2 (`p1-dsp-core-correctness`)**: `crates/notefy-dsp/src/tracker.rs`, `crates/notefy-dsp/src/tracker/tests.rs`, `crates/notefy-dsp/src/history.rs`, `crates/notefy-dsp/src/pitch.rs`, `crates/notefy-dsp/src/multi_f0.rs`, `crates/notefy-dsp/src/tab/solver.rs`, `crates/notefy-dsp/tests/pitch.rs`, `crates/notefy-dsp/tests/tab_solver.rs`, `crates/notefy-dsp/examples/analyze_wav.rs`
>   - **Agent 3 (`p2-dsp-library-lean`)**: `crates/notefy-dsp/src/tab/library.rs`, `crates/notefy-dsp/src/tab.rs`
>   - **Agent 4 (`p1-plugin-platform-drop`)**: `crates/notefy-plugin/src/platform_drop.rs`
>   - **Agent 5 (`p1-plugin-instruments-store`)**: `crates/notefy-plugin/src/instruments.rs`
>   - **Agent 6 (`p2-plugin-audition-perf`)**: `crates/notefy-plugin/src/audition.rs`
>   - **Agent 7 (`p1-ui-tab-hardening`)**: `crates/notefy-ui/src/tab.rs`, `crates/notefy-ui/src/tab/editor.rs`, `crates/notefy-ui/src/tab/tests.rs`
>   - **Agent 8 (`p2-tooling-ci`)**: `.github/workflows/ci.yml`, `.github/workflows/version-bump.yml`, `scripts/check-isolation.sh`
> - **Wave 2 (Sections 9–11) — 3 AGENTS IN PARALLEL after Wave 1 merges (zero file overlap):**
>   - **Agent 9 (`p1-plugin-editor-lifecycle`)**: `crates/notefy-plugin/src/editor.rs`, `crates/notefy-plugin/src/settings.rs` *(depends on Agent 4 `DropGuard` & Agent 5 `InstrumentStore`)*
>   - **Agent 10 (`p1-plugin-pipeline-clip`)**: `crates/notefy-plugin/src/clip.rs`, `crates/notefy-plugin/src/pipeline.rs`, `crates/notefy-plugin/src/pipeline/tests.rs`, `crates/notefy-plugin/src/lib.rs`
>   - **Agent 11 (`p2-ui-timeline-polish`)**: `crates/notefy-ui/src/timeline.rs`, `crates/notefy-ui/src/timeline/viewport.rs`, `crates/notefy-ui/src/timeline/tests.rs`, `crates/notefy-ui/src/lib.rs`, `crates/notefy-ui/src/hud.rs`, `crates/notefy-ui/src/tab.rs` *(depends on Agent 7)*
> - **Wave 3 (Section 12)** runs after Wave 2 merges for full workspace verification and manual checks.

## 1. p1-midi-hardening [WAVE 1 — PARALLEL WITH SECTIONS 2–8]

> **Owned files**: `crates/notefy-dsp/src/midi.rs`, `crates/notefy-dsp/tests/midi.rs`

- [x] 1.1 `p1-midi-tempo-and-status`: In `crates/notefy-dsp/src/midi.rs`, switch `tempos.sort_unstable_by_key(|t| t.0)` to `tempos.sort_by_key(|t| t.0)`, ignore `mpqn == 0` tempo meta events, match `0x80..=0xEF` explicitly and return `Err("unsupported MIDI status byte".into())` for `0xF1..=0xF6` and `0xF8..=0xFE`, use `checked_add` for chunk slice bounds (`header_len`, `pos + 8`), use `saturating_add` for accumulated ticks and `end.max(start.saturating_add(1))`, and clamp `start_tick <= u64::MAX - 1` in `events_to_midi_bytes`. Verify with `cargo test -p notefy-dsp --test midi`.
- [x] 1.2 `p2-midi-complexity-and-tests`: In `crates/notefy-dsp/src/midi.rs`, replace `pending` linear scan with `HashMap<(u8, u8), VecDeque<(u64, usize)>>` for `O(1)` FIFO pairing, precompute cumulative `Vec<TempoSeg>` with `partition_point` lookup (`O(log M)`), and delete the duplicate `#[cfg(test)] mod tests` block from `src/midi.rs`. In `crates/notefy-dsp/tests/midi.rs`, add tests `tick_zero_tempo_override_survives_32_changes`, `zero_mpqn_tempo_is_ignored`, `rejects_system_realtime_0xf8_and_truncated_sysex`, `extreme_timestamps_and_max_ticks_do_not_panic`, and `large_midi_10k_notes_5k_tempos_parses_fast`. Verify with `cargo test -p notefy-dsp --test midi`.

## 2. p1-dsp-core-correctness [WAVE 1 — PARALLEL WITH SECTIONS 1, 3–8]

> **Owned files**: `crates/notefy-dsp/src/tracker.rs`, `crates/notefy-dsp/src/tracker/tests.rs`, `crates/notefy-dsp/src/history.rs`, `crates/notefy-dsp/src/pitch.rs`, `crates/notefy-dsp/src/multi_f0.rs`, `crates/notefy-dsp/src/tab/solver.rs`, `crates/notefy-dsp/tests/pitch.rs`, `crates/notefy-dsp/tests/tab_solver.rs`, `crates/notefy-dsp/examples/analyze_wav.rs`

- [x] 2.1 `p1-tracker-eviction-sanitize-ids`: In `crates/notefy-dsp/src/tracker.rs`, fix `enforce_max_voices` to assign `Candidate => 0u8` and `Active => 1u8` and close evicted actives at `act.last_valid_sec`; sanitize `TrackerConfig.a4_hz` (`440.0` if non-finite or `<= 0.0`) and clamp `hysteresis_cents` to `0.0..=100.0` (fallback `15.0`); in `confirm_candidate`, allocate `let id = self.next_id.max(history.next_free_id()); self.next_id = id + 1;`. Add tests `enforce_max_voices_evicts_candidates_before_active`, `sanitized_config_fixes_nan_a4_and_extreme_hysteresis`, and `tracker_ids_never_collide_with_manual_notes` in `crates/notefy-dsp/src/tracker/tests.rs`. Verify with `cargo test -p notefy-dsp tracker::tests`.
- [x] 2.2 `p1-history-sorted-begin`: In `crates/notefy-dsp/src/history.rs`, update `NoteHistory::begin_event` to insert via `partition_point(|e| e.start_sec <= ev.start_sec)` whenever `self.events.back().is_some_and(|b| b.start_sec > ev.start_sec)`. Add test `begin_event_preserves_sorted_order_with_manual_notes` in `src/history.rs`. Verify with `cargo test -p notefy-dsp history::tests`.
- [x] 2.3 `p1-pitch-sample-rate-and-solver`: In `crates/notefy-dsp/src/pitch.rs`, guard `PitchDetector::prepare` to require `sample_rate.is_finite() && (1_000.0..=384_000.0).contains(&sample_rate)` (setting `self.state = None` otherwise), and pass `sample_rate` into `MultiF0Workspace::new(win_len, sample_rate)`. In `crates/notefy-dsp/src/tab/solver.rs`, return `omitted_count` equal to finite-onset events when `profile.strings.is_empty()`. Add tests `prepare_rejects_extreme_and_invalid_sample_rates` (`tests/pitch.rs`) and `empty_strings_profile_counts_all_finite_events_omitted` (`tests/tab_solver.rs`). Verify with `cargo test -p notefy-dsp --test pitch --test tab_solver`.
- [x] 2.4 `p2-multi-f0-bins-and-confidence`: In `crates/notefy-dsp/src/multi_f0.rs`, precompute `cand_bins: Vec<[(usize, usize); NUM_HARMONICS]>` in `MultiF0Workspace::new(win_len, sample_rate)` and use it in `analyze()` with zero `floor`/`ceil` calls; recompute `confidence = (sub_sal / total_sal).clamp(0.0, 1.0)` when the sub-octave guard switches `best_i = sub_i`. In `crates/notefy-dsp/examples/analyze_wav.rs`, set `config.max_voices = max_voices` and call `tracker.process_frame(&frame, &mut history)` under `--notes`. Verify with `cargo test -p notefy-dsp --test multi_f0 --test no_alloc` and `cargo check -p notefy-dsp --examples`.

## 3. p2-dsp-library-lean [WAVE 1 — PARALLEL WITH SECTIONS 1–2, 4–8]

> **Owned files**: `crates/notefy-dsp/src/tab/library.rs`, `crates/notefy-dsp/src/tab.rs`

- [x] 3.1 `p2-library-linear-load-and-surrogate-test`: In `crates/notefy-dsp/src/tab/library.rs`, eliminate per-item `builtin_entries()` allocations and `self.custom` clones inside `from_json_lossy`, `find`, and `ensure_unique_name` using static built-in ID/name tables and `&self.custom` iteration; update `parser_decodes_unicode_surrogate_pair` to parse literal `\uD834\uDD1E` (not raw UTF-8 `"𝄞"`); add `from_json_lossy_handles_200_custom_entries_fast`. Verify with `cargo test -p notefy-dsp tab::library::tests`.
- [x] 3.2 `p3-dsp-tab-visibility-cleanup`: Delete unused `InstrumentError::InvalidFormat` in `crates/notefy-dsp/src/tab/library.rs`, and restrict internal solver constants (`MAX_CLUSTER_FRETS`, `CHORD_WINDOW_SEC`, `OVERLAP_TOLERANCE_SEC`, `MAX_ZONE_CANDIDATES`, `MIN_VARIANT_MEAN_GAP`, `MAX_ENUMERATED_VOICINGS`) in `crates/notefy-dsp/src/tab.rs` to `pub(crate)`. Verify with `cargo test -p notefy-dsp` and `cargo clippy --workspace --all-targets -- -D warnings`.

## 4. p1-plugin-platform-drop [WAVE 1 — PARALLEL WITH SECTIONS 1–3, 5–8]

> **Owned files**: `crates/notefy-plugin/src/platform_drop.rs`

- [x] 4.1 `p1-platform-drop-win32-and-macos-guard`: In `crates/notefy-plugin/src/platform_drop.rs`, define platform-neutral `pub struct DropGuard` returned by `install(...)`. On Windows (`win_drop`), return early if `parent.is_null()`, restore `old_proc` and remove `subclasses()` entries in `DropGuard::drop`, replace `Vec::with_capacity(count as usize)` with `Vec::with_capacity(1)`, and truncate `buf` to the actual `written` length from `DragQueryFileW`. On macOS (`mac_drop`), have `DropGuard::drop` remove `ns_view as usize` from `states().lock()`. Add unit tests `win_drop_null_parent_is_noop` (cfg Windows) and `drop_guard_is_send_and_cleans_up`. Verify with `cargo test -p notefy-plugin platform_drop`.

## 5. p1-plugin-instruments-store [WAVE 1 — PARALLEL WITH SECTIONS 1–4, 6–8]

> **Owned files**: `crates/notefy-plugin/src/instruments.rs`

- [x] 5.1 `p1-instruments-atomic-merge-and-tests`: In `crates/notefy-plugin/src/instruments.rs`, write `save_to_disk()` to `instruments.<pid>.<rev>.tmp` before renaming; add `merge_disk_custom_entries(&mut self, deleted_id: Option<&str>)` before writing custom mutations; stop writing disk on `InstrumentAction::Select`. Add unit tests `two_instances_do_not_clobber_custom_instruments`, `select_and_edit_working_do_not_overwrite_disk`, and `update_rename_delete_custom_roundtrip`. Verify with `cargo test -p notefy-plugin instruments::tests`.

## 6. p2-plugin-audition-perf [WAVE 1 — PARALLEL WITH SECTIONS 1–5, 7–8]

> **Owned files**: `crates/notefy-plugin/src/audition.rs`

- [x] 6.1 `p2-audition-windowed-precomputed`: In `crates/notefy-plugin/src/audition.rs`, precompute `PrecomputedNote { start_sec, end_sec, freq_hz }` sorted by `start_sec` in `start_sequence()`, and filter only events overlapping the current `<= 80 ms` chunk into a reusable `active_buf` once per `pump_sequence()` call (zero `powf` per sample). Add test `pump_sequence_3000_notes_stays_fast_and_finite`. Verify with `cargo test -p notefy-plugin audition::tests`.

## 7. p1-ui-tab-hardening [WAVE 1 — PARALLEL WITH SECTIONS 1–6, 8]

> **Owned files**: `crates/notefy-ui/src/tab.rs`, `crates/notefy-ui/src/tab/editor.rs`, `crates/notefy-ui/src/tab/tests.rs`

- [x] 7.1 `p1-tab-panic-drag-and-shortcuts`: In `crates/notefy-ui/src/tab.rs`, guard `profile.strings.is_empty()` and clamp/cancel out-of-bounds `string_idx` across `TabDragState::midi_and_string`, drag preview, and keyboard edit; end drag on `!primary_down() || button_released(Primary)` and read `interact_pos().or(latest_pos()).or(hover_pos())`; require `!ctrl && !command && !alt` for `+`/`=`/`-` fret edits; move badge hit-testing/click/drag/right-click onto `canvas_resp` so `Ctrl+Right-Click` calls `timeline::apply_zoom_to_fit` (never deletes) and wheel/middle-drag work over badges. Verify with `cargo test -p notefy-ui tab::tests`.
- [x] 7.2 `p1-tab-editor-prompt-and-escape`: In `crates/notefy-ui/src/tab/editor.rs` and `crates/notefy-ui/src/tab.rs`, extract shared `pub(super) fn select_instrument` that resets `instrument_editor.prompt = NamePrompt::None` and `error = None` (and reset on `Delete`); fix Escape cancel in `draw_name_prompt` to check `(response.has_focus() || response.lost_focus()) && key_pressed(Key::Escape)`; wire `remove_string` and `set_string_midi` from `draw_strings` (removing `#[cfg(test)]`-only dead wrappers). Verify with `cargo test -p notefy-ui tab::tests`.
- [x] 7.3 `p2-tab-60fps-culling-and-tests`: In `crates/notefy-ui/src/tab.rs`, cache `event_index: HashMap<u64, usize>` and `variant_fret_bounds: Vec<Option<(u8, u8)>>` in `TabCache::update`, cull `variant.notes` to `[view_start_sec, view_end_sec]`, compute badge hover tooltips lazily, remove redundant `if expanded` branch, and consume `edit_state.pending_created.take()` after one frame. Add headless tests in `crates/notefy-ui/src/tab/tests.rs`: `shrinking_string_count_mid_drag_does_not_panic`, `releasing_drag_outside_window_ends_drag`, `ctrl_plus_minus_does_not_edit_selected_tab_note`, `ctrl_right_click_over_badge_zooms_without_deleting`, `wheel_over_badge_zooms_timeline`, `editor_rename_resets_on_switch_and_cancels_on_escape`, and `tab_culls_2000_notes_with_unsorted_manual_note`. Verify with `cargo test -p notefy-ui tab::tests`.

## 8. p2-tooling-ci [WAVE 1 — PARALLEL WITH SECTIONS 1–7]

> **Owned files**: `.github/workflows/ci.yml`, `.github/workflows/version-bump.yml`, `scripts/check-isolation.sh`

- [x] 8.1 `p2-ci-pr-windows-and-isolation`: In `.github/workflows/ci.yml`, add `pull_request:` with the same `paths-ignore` as `push:`, and update `bundle-windows` to run `cargo test --workspace` and `powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1`. In `.github/workflows/version-bump.yml`, add `timeout-minutes: 10` to `jobs.bump`. In `scripts/check-isolation.sh`, capture `cargo tree` outputs into shell variables before piping to `grep` so `cargo tree` errors fail closed. Verify with `powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1` and YAML syntax check.

## 9. p1-plugin-editor-lifecycle [WAVE 2 — PARALLEL WITH SECTIONS 10–11; AFTER WAVE 1]

> **Owned files**: `crates/notefy-plugin/src/editor.rs`, `crates/notefy-plugin/src/settings.rs`

- [ ] 9.1 `p1-editor-macos-dialog-preset-sync-and-drop-guard`: In `crates/notefy-plugin/src/editor.rs`, gate `std::thread::spawn` in `start_dialog` to `#[cfg(target_os = "windows")]` and run `pick(kind)` directly on the calling thread for `#[cfg(not(target_os = "windows"))]`; track `last_persisted_instrument: String` on `EditorUserState` and reload `InstrumentStore` (bumping `revision`) whenever `*params.tab_instrument.read()` changes; clear `reanalysis_due_at = None` and `reanalysis_pending_confirm = false` in `start_clip_job`; store `Option<platform_drop::DropGuard>` inside the editor handle returned by `Editor::spawn`. Add unit tests `editor_reloads_instrument_store_on_preset_change` and `start_clip_job_clears_pending_reanalysis_state`. Verify with `cargo test -p notefy-plugin editor::tests`.
- [ ] 9.2 `p3-editor-settings-per-frame-cleanup`: In `crates/notefy-plugin/src/settings.rs`, gate `SettingsProbe` and all probe writes behind `#[cfg(test)]`. In `crates/notefy-plugin/src/editor.rs`, move `state.drop_state.set_ctx(ctx.clone())` from `update` into `build`, and replace `reanalysis_job: Mutex<bool>` with a `bool` stored alongside `ClipAnalysisJob` in `clip_job`. Verify with `cargo test -p notefy-plugin settings::tests editor::tests`.

## 10. p1-plugin-pipeline-clip [WAVE 2 — PARALLEL WITH SECTIONS 9, 11; AFTER WAVE 1]

> **Owned files**: `crates/notefy-plugin/src/clip.rs`, `crates/notefy-plugin/src/pipeline.rs`, `crates/notefy-plugin/src/pipeline/tests.rs`, `crates/notefy-plugin/src/lib.rs`

- [ ] 10.1 `p1-pipeline-live-audio-and-poly-integrity`: In `crates/notefy-plugin/src/pipeline.rs`, truncate `self.live_audio` on auto-stop silence trim (`last_active_playhead_sec`) and on `pending_punch_in` (`playhead_sec`); fix `apply_clip_progress` so closed notes do not globally close sibling active voices; in `delete_note_id`, call `self.tracker.finish(&mut self.history)` before `self.tracker.reset()`. Add tests `auto_stop_trims_live_audio_to_last_active_playhead`, `punch_in_truncates_live_audio_at_seek_position`, `apply_clip_progress_preserves_sibling_active_voice`, and `delete_active_poly_note_closes_sibling_voices` in `crates/notefy-plugin/src/pipeline/tests.rs`. Verify with `cargo test -p notefy-plugin pipeline::tests`.
- [ ] 10.2 `p2-clip-bounded-cancel-and-arc`: In `crates/notefy-plugin/src/clip.rs`, add `pub const MAX_CLIP_AUDIO_SEC: f64 = 600.0;`, update `decode_audio(path: &Path, cancel: &AtomicBool)` to check `cancel` per packet, cap samples at `MAX_CLIP_AUDIO_SEC`, and replace non-finite samples with `0.0`; change `AnalyzedClip.clip` to `Arc<LoadedClip>` and update `pipeline.rs` callers so re-analysis performs zero buffer clones. Add tests `decode_audio_respects_cancel_flag` and `decode_audio_sanitizes_non_finite_samples`. Verify with `cargo test -p notefy-plugin clip::tests pipeline::tests`.
- [ ] 10.3 `p3-remove-dead-host-playing`: Remove dead `AudioShared::host_playing`, `set_host_playing`, `host_playing()` in `crates/notefy-plugin/src/pipeline.rs` and the unused `host_playing` parameter on `process_channels` in `crates/notefy-plugin/src/lib.rs`, updating unit tests accordingly. Verify with `cargo test -p notefy-plugin`.

## 11. p2-ui-timeline-polish [WAVE 2 — PARALLEL WITH SECTIONS 9–10; AFTER WAVE 1]

> **Owned files**: `crates/notefy-ui/src/timeline.rs`, `crates/notefy-ui/src/timeline/viewport.rs`, `crates/notefy-ui/src/timeline/tests.rs`, `crates/notefy-ui/src/lib.rs`, `crates/notefy-ui/src/hud.rs`, `crates/notefy-ui/src/tab.rs`

- [ ] 11.1 `p2-timeline-ruler-grid-and-guards`: In `crates/notefy-ui/src/timeline.rs`, remove the `avail.y <= 1.0` early return so the ruler and `[|<][▶]` buttons always render (gating only the piano canvas on `state.show_piano && avail.y > 1.0`); compute vertical grid spacing with `ruler_tick_step` so spans `> 512 s` render cleanly; guard right-click/right-drag delete with `if !ev.is_active`; sanitize `PianoDragKind` `start_sec`/`end_sec` with `finite_or` + `MIN_EDIT_NOTE_SEC` and verify event existence + `!is_active` on drag release. Compute `max_ev_end` once in `NotefyUi::show` (`src/lib.rs`) and pass it to `timeline` and `tab`. Add tests `tiny_height_with_show_piano_keeps_ruler_and_play_button`, `long_span_1000s_renders_grid_lines_past_512s`, `right_click_active_note_does_not_delete`, and `hud_survives_nan_frequency_and_cents` (`src/hud.rs`). Verify with `cargo test -p notefy-ui`.
- [ ] 11.2 `p3-ui-dedup-and-dead-code`: Reuse `timeline::NoteHitZone`, `timeline::hit_test_note_zone`, and editing constants in `crates/notefy-ui/src/tab.rs`; delete dead `max_span_sec` in `crates/notefy-ui/src/timeline/viewport.rs`, redundant gutter fill in `crates/notefy-ui/src/timeline.rs`, and stale `#[allow(dead_code)]` attributes in `src/tab.rs` and `src/lib.rs`. Verify with `cargo test -p notefy-ui` and `cargo clippy -p notefy-ui --all-targets -- -D warnings`.

## 12. Verification & Manual Validation Checkpoint [WAVE 3 — AFTER WAVE 2 MERGES]

- [ ] 12.1 `[AGENT]` `p1-workspace-verification`: Run full workspace verification on Windows after all Wave 1 and Wave 2 tracks merge:
  - `cargo fmt --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - `powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1`
- [ ] 12.2 `[USER]` `p1-manual-validation`: Manual verification in FL Studio / standalone (each has an automated stand-in above):
  - Open two Notefy instances in FL Studio; save a custom tuning in Instance A, select a preset in Instance B, reload project, and verify Instance A's custom tuning persists and DAW preset restores the saved instrument.
  - Record two phrases with a pause >= `Silence Auto-Stop`, then tweak `Noise Gate`: verify re-analyzed notes align with the timeline without shifting late.
  - In Guitar Tab, hover a fret badge and test `Ctrl+Wheel` zoom, `Shift+Wheel` pan, `Ctrl+Right-Click` zoom-to-fit (must not delete), and `Ctrl+Plus`/`Ctrl+Minus` with a selected badge (must not shift pitch).
  - Open Tune → Rename → press `Escape`: verify Rename prompt closes immediately.
  - *(macOS CI / optional macOS hardware)* Open Audio / Export MIDI in standalone or DAW on macOS: verify native file dialog opens without crashing.

## Definition of Done

Per root `AGENTS.md`:
1. Every task checkbox in this `tasks.md` (Sections 1–12) is ticked (or `[USER]` steps explicitly listed as remaining manual checks in the final report).
2. All workspace checks pass on the branch:
   - `cargo fmt --check`
   - `cargo clippy --workspace --all-targets -- -D warnings`
   - `cargo test --workspace`
   - `scripts/check-isolation.ps1`
3. Final report lists: files changed, verification performed, and remaining `[USER]` manual tests.
