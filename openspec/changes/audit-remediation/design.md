# Design

## Context

See `proposal.md` for motivation and scope. This change resolves all P1, P2, and P3 findings from the `/ponytail-audit` repository and tooling audit across `notefy-dsp`, `notefy-plugin`, `notefy-ui`, `.github/workflows/`, and `scripts/` without adding dependencies, breaking crate isolation, or violating real-time audio-thread invariants (`process()` remains zero-alloc, lock-free, no I/O, no logging).

## Goals / Non-Goals

**Goals:**
- Pin every function signature, numeric bound, and data structure so multiple small coding agents can implement Wave 1 (8 parallel tracks) and Wave 2 (3 parallel tracks) simultaneously with zero file overlap and zero interface ambiguity.
- Preserve all existing DAW host parameter IDs, serialized preset JSON formats, and crate isolation boundaries.
- Keep every real-time audio path allocation-free (`assert_no_alloc`).

**Non-Goals:**
- Changing DSP pitch-detection algorithms or tuning thresholds beyond the specified bug/sanitization/precomputation fixes.
- Splitting `timeline::show_without_scrollbar` or `tab::show` into new files (keep surgical changes in existing files).
- Touching `openspec/changes/ui-ux-and-record-mode/`.

## Decisions

### 1. DSP MIDI Parser (`crates/notefy-dsp/src/midi.rs`)
- **Tempo map**: Use `tempos.sort_by_key(|t| t.0)` (stable sort). Ignore tempo meta events where `mpqn == 0`. Precompute cumulative segments:
  ```rust
  struct TempoSeg {
      tick: u64,
      start_sec: f64,
      mpqn: u32,
  }
  fn build_tempo_map(tempos: &[(u64, u32)], division: u16) -> Vec<TempoSeg>
  fn tick_to_sec(tick: u64, division: u16, map: &[TempoSeg]) -> f64
  ```
  `tick_to_sec` finds the last segment with `seg.tick <= tick` via `map.partition_point(|s| s.tick <= tick).saturating_sub(1)` (`O(log M)`).
- **FIFO note pairing**: Replace linear `Vec` scan with `HashMap<(u8, u8), VecDeque<(u64, usize)>>` keyed by `(channel, key)` for `O(1)` amortized pairing.
- **Status bytes & arithmetic**: Match `0x80..=0xEF` explicitly in `parse_track`; return `Err("unsupported MIDI status byte".into())` for `0xF1..=0xF6` and `0xF8..=0xFE`. Use `checked_add` for chunk slice bounds (`header_len`, `pos + 8`), `saturating_add` for accumulated ticks and `end.max(start.saturating_add(1))`. In `events_to_midi_bytes`, clamp `start_tick` to `u64::MAX - 1` before computing `end_tick = end_tick.max(start_tick + 1)`.
- **Test deduplication**: Keep the comprehensive MIDI test suite in `crates/notefy-dsp/tests/midi.rs` and delete the duplicate `#[cfg(test)] mod tests` block in `crates/notefy-dsp/src/midi.rs`.

### 2. DSP Core Correctness & Precomputation (`crates/notefy-dsp`)
- **`PitchDetector::prepare` (`src/pitch.rs`)**: Accept `sample_rate` only when `sample_rate.is_finite() && (1_000.0..=384_000.0).contains(&sample_rate)`. Outside this range, set `self.state = None` and return cleanly.
- **`TrackerConfig::sanitized` (`src/tracker.rs`)**:
  - `a4_hz`: if `!self.a4_hz.is_finite() || self.a4_hz <= 0.0`, set to `440.0`.
  - `hysteresis_cents`: if `!self.hysteresis_cents.is_finite()`, set to `15.0`, then `.clamp(0.0, 100.0)`.
- **`NoteTracker::enforce_max_voices` (`src/tracker.rs`)**: Assign priority `0u8` to `SlotState::Candidate` and `1u8` to `SlotState::Active` so `.min_by(...)` evicts oldest candidates before lowest-confidence active notes. Close evicted `Active` notes with `history.close_event(act.id, act.last_valid_sec)`.
- **Tracker/History ID sync (`src/tracker.rs`)**: In `confirm_candidate`, compute `let id = self.next_id.max(history.next_free_id()); self.next_id = id + 1;` so tracker IDs never collide with manual notes inserted via `NoteHistory::insert_manual_note`.
- **`NoteHistory::begin_event` (`src/history.rs`)**: If `self.events.back().is_some_and(|b| b.start_sec > ev.start_sec)`, insert at `let idx = self.events.partition_point(|e| e.start_sec <= ev.start_sec); self.events.insert(idx, ev);` instead of `push_back`.
- **`MultiF0Workspace` (`src/multi_f0.rs`)**:
  - Change constructor to `pub fn new(win_len: usize, sample_rate: f32) -> Self`.
  - Precompute `cand_bins: Vec<[(usize, usize); NUM_HARMONICS]>` in `new()` using `bin_scale = win_len as f32 / sample_rate` and the existing `±3%` / `±1 bin` half-width formula. `analyze()` reads `self.cand_bins[cand_idx][h]` with zero `floor`/`ceil` calls.
  - When the sub-octave guard switches `best_i = sub_i`, recompute `confidence = (sub_sal / total_sal).clamp(0.0, 1.0)`.
- **`tab::solver::solve` (`src/tab/solver.rs`)**: Only early-return `TabArrangement::default()` when `events.is_empty()`. When `profile.strings.is_empty()`, count every event with `ev.start_sec.is_finite()` into `omitted_count` and return `TabArrangement { variants: Vec::new(), omitted_count }`.
- **`InstrumentLibrary::from_json_lossy` (`src/tab/library.rs`)**: Add private `const BUILTIN_IDS: &[&str]` and `const BUILTIN_NAMES: &[&str]` (or helper checking `&self.custom` by reference + static built-in metadata) so `find_id_exists` and `ensure_unique_name` perform zero `builtin_entries()` clones. Delete unused `InstrumentError::InvalidFormat`. Restrict internal `tab.rs` solver constants (`MAX_CLUSTER_FRETS`, `CHORD_WINDOW_SEC`, `OVERLAP_TOLERANCE_SEC`, `MAX_ZONE_CANDIDATES`, `MIN_VARIANT_MEAN_GAP`, `MAX_ENUMERATED_VOICINGS`) to `pub(crate)`.
- **`examples/analyze_wav.rs`**: Set `config.max_voices = max_voices;` and call `tracker.process_frame(&frame, &mut history)` under `--notes`.

### 3. Plugin Platform Lifecycle & Persistence (`crates/notefy-plugin`)
- **Cross-platform `rfd` dialog (`src/editor.rs`)**:
  - Under `#[cfg(target_os = "windows")]`, keep `std::thread::spawn` in `start_dialog` to avoid FL Studio Win32 message-loop re-entrancy.
  - Under `#[cfg(not(target_os = "windows"))]`, run `pick(kind)` directly on the calling thread inside `start_dialog`, write `*dialogs.result.lock() = Some((kind, path))`, clear `dialogs.open.store(false, Ordering::Release)`, and call `ctx.request_repaint()`.
- **DAW preset reload (`src/editor.rs`)**:
  - Add `last_persisted_instrument: String` to `EditorUserState`, initialized from `params.tab_instrument.read().clone()` in `editor::create()`.
  - At the top of the `update` closure, read `let current_persisted = state.params.tab_instrument.read().clone();`. If `current_persisted != state.last_persisted_instrument`, reload `state.instruments = InstrumentStore::load_with_persisted(&current_persisted)` (bumping `revision` to `prev_rev + 1`) and update `state.last_persisted_instrument = current_persisted`.
  - Also update `state.last_persisted_instrument` whenever `apply_instrument_action` writes to `params.tab_instrument`.
- **Multi-instance `InstrumentStore::save_to_disk` (`src/instruments.rs`)**:
  - Write to `path.with_file_name(format!("instruments.{}.{}.tmp", std::process::id(), self.revision))` before `std::fs::rename(&tmp, path)`.
  - Add private `fn merge_disk_custom_entries(&mut self, deleted_id: Option<&str>)`: before saving custom mutations (`SaveAsNew`, `UpdateCustom`, `RenameCustom`, `DeleteCustom`), read existing `instruments.json` if present, parse via `InstrumentLibrary::from_json_lossy`, and import any custom entry whose `id` is not in `self.library` and not equal to `deleted_id`.
  - On `InstrumentAction::Select`, set `library_mutated = false` so selecting an instrument updates `working_profile` and `params.tab_instrument` without overwriting `instruments.json` on disk.
- **`platform_drop.rs` Win32 & macOS safety**:
  - **Win32**: Return immediately if `parent.is_null()` in `win_drop::install`. Insert a placeholder/guard or install `old_proc` before returning; add `pub struct DropGuard` holding registered `Vec<isize>` HWNDs whose `Drop` restores `old_proc` via `SetWindowLongPtrW` if `wnd_proc` is still installed and removes the entry from `subclasses()`. In `WM_DROPFILES`, drop `Vec::with_capacity(count as usize)` (use `Vec::with_capacity(1)`), capture `let written = DragQueryFileW(...) as usize`, and `buf.truncate(written.min(len))`.
  - **macOS**: Change `mac_drop::install(...) -> DropGuard` returning a `DropGuard { ns_view_key: usize }` whose `Drop` removes `self.ns_view_key` from `states().lock()`. Store `Option<platform_drop::DropGuard>` in the editor handle wrapper returned by `Editor::spawn` in `src/editor.rs` (Wave 2 Agent 9 wires it into `editor.rs`).
- **Per-frame & lean cleanup (`src/editor.rs`, `src/settings.rs`)**:
  - Gate `SettingsProbe` struct and all probe writes in `src/settings.rs` behind `#[cfg(test)]`.
  - Move `state.drop_state.set_ctx(ctx.clone())` from `update` into `build` in `src/editor.rs`.
  - Replace `EditorUserState::reanalysis_job: Mutex<bool>` with a plain `bool` (stored inside `clip_job: Mutex<Option<(ClipAnalysisJob, bool)>>`).

### 4. Plugin Pipeline, Clip Decode & Audition (`crates/notefy-plugin`)
- **`live_audio` alignment (`src/pipeline.rs`)**:
  - On auto-stop trim (`playhead_sec = self.last_active_playhead_sec`), truncate `self.live_audio.truncate((self.last_active_playhead_sec * f64::from(self.live_audio_sample_rate)).round().max(0.0) as usize)`.
  - On `pending_punch_in` (`self.history.truncate_from(self.playhead_sec)`), truncate `self.live_audio.truncate((self.playhead_sec * f64::from(self.live_audio_sample_rate)).round().max(0.0) as usize)`.
- **Polyphonic active-voice integrity (`src/pipeline.rs`)**:
  - In `apply_clip_progress`: when syncing progressive events into `self.history`, replace the history contents directly via `self.history.reset()` followed by inserting each event in order without calling global `close_active` (only call `self.history.close_event(ev.id, ev.end_sec)` for events where `!ev.is_active`).
  - In `delete_note_id`: when `was_active` is true, call `self.tracker.finish(&mut self.history);` immediately before `self.tracker.reset();` so sibling active voices close cleanly.
- **Bounded cancellable `decode_audio` & zero-clone re-analysis (`src/clip.rs`, `src/pipeline.rs`)**:
  - Pin `pub const MAX_CLIP_AUDIO_SEC: f64 = 600.0;`.
  - Signature: `pub fn decode_audio(path: &Path, cancel: &AtomicBool) -> Result<LoadedClip, String>`. Check `if cancel.load(Ordering::Relaxed) { return Err("cancelled".into()); }` on every packet. Cap accumulated mono samples at `(f64::from(sample_rate) * MAX_CLIP_AUDIO_SEC) as usize`. Sanitize each mono sample: `if s.is_finite() { s } else { 0.0 }`.
  - Change `AnalyzedClip.clip` from `LoadedClip` to `Arc<LoadedClip>`, eliminating `Arc::try_unwrap` clones during re-analysis.
- **Stale reanalysis banner (`src/editor.rs`)**: In `start_clip_job`, set `reanalysis_due_at = None` and `reanalysis_pending_confirm = false`.
- **Dead `host_playing` removal (`src/pipeline.rs`, `src/lib.rs`)**: Remove `AudioShared::host_playing`, `set_host_playing`, `host_playing()`, and the unused `host_playing` parameter on `process_channels` (updating unit tests in `lib.rs` and `pipeline/tests.rs`).
- **Audition playback scaling (`src/audition.rs`)**:
  - Store `struct PrecomputedNote { start_sec: f64, end_sec: f64, freq_hz: f32 }` sorted by `start_sec` in `SequenceState`.
  - In `pump_sequence`, compute `[win_start, win_end]` for the current chunk (`<= 80 ms`), find the first index where `start_sec <= win_end` via `partition_point` (keeping a reusable `active_buf: Vec<PrecomputedNote>` on `SequenceState` populated once per `pump_sequence` call with events where `end_sec > win_start && start_sec <= win_end`), and synthesize samples iterating only over `active_buf` with precomputed `freq_hz`.

### 5. UI Guitar Tab, Instrument Editor & Timeline (`crates/notefy-ui`)
- **Tab panic & stuck drag (`src/tab.rs`)**:
  - In `TabDragState::midi_and_string`, `tab::show` preview rendering, and `handle_keyboard_edit`, return `None` / cancel drag if `profile.strings.is_empty()` or `string_idx >= profile.strings.len()`.
  - In `handle_canvas_edit`, end drag on `!ui.input(|i| i.pointer.primary_down()) || ui.input(|i| i.pointer.button_released(egui::PointerButton::Primary))`. In `update_drag_preview`, read `ui.input(|i| i.pointer.interact_pos().or_else(|| i.pointer.latest_pos()).or_else(|| i.pointer.hover_pos()))`.
- **Tab shortcuts & pointer navigation (`src/tab.rs`)**:
  - In `handle_keyboard_edit`, require `!input.modifiers.ctrl && !input.modifiers.command && !input.modifiers.alt`.
  - Move badge hit-testing and click/drag/right-click handling onto `canvas_resp` (mirroring `timeline.rs`), OR check `canvas_rect.contains(hover_pos)` for wheel/middle-drag and guard `Ctrl+Right-Click` over badges to call `timeline::apply_zoom_to_fit` instead of deleting. **Decision**: Handle badge hit-testing on `canvas_resp` directly (single interaction rect, zero per-badge `ui.interact`, automatically fixes wheel/middle-drag, `Ctrl+Right-Click`, and per-badge `Id` allocations simultaneously).
- **Tab 60fps culling & cache (`src/tab.rs`)**:
  - Add `event_index: HashMap<u64, usize>` and `variant_fret_bounds: Vec<Option<(u8, u8)>>` to `TabCache`, populated once in `TabCache::update`.
  - Cull `variant.notes` to `end_sec >= view_start_sec && start_sec <= view_end_sec` before painting.
  - Compute badge hover tooltip only for the single hovered badge (at most 1 per frame).
  - Consume `edit_state.pending_created.take()` after checking it once per frame.
- **Instrument Editor prompt (`src/tab/editor.rs`, `src/tab.rs`)**:
  - Reset `state.instrument_editor.prompt = NamePrompt::None; state.instrument_editor.error = None;` inside a shared `pub(super) fn select_instrument(...)` helper called by both `tab.rs` and `tab/editor.rs`, and on `Delete`.
  - Change Escape detection in `draw_name_prompt` to `(response.has_focus() || response.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Escape))`.
  - Delete unused `#[cfg(test)]`-only `remove_string` / `set_string_midi` wrappers (or call them from `draw_strings` — **Decision**: call them from `draw_strings` so the existing unit tests exercise the real production code path).
- **Timeline edge cases & deduplication (`src/timeline.rs`, `src/timeline/viewport.rs`, `src/lib.rs`, `src/hud.rs`)**:
  - Remove the `avail.y <= 1.0` early return in `show_without_scrollbar`; gate only the piano pitch-gutter + note-canvas block on `state.show_piano && avail.x > theme::GUTTER_WIDTH + 1.0 && avail.y > 1.0`.
  - Compute vertical grid step via `ruler_tick_step((canvas_rect.width() / span).max(0.0))` and remove the `guard < 256` cap at `2.0 s`.
  - Guard right-click/right-drag delete with `if !ev.is_active`.
  - Sanitize `PianoDragKind` `start_sec`/`end_sec` with `finite_or` + `MIN_EDIT_NOTE_SEC`, and on drag release require `snapshot.events.iter().any(|e| e.id == id && !e.is_active)`.
  - Compute `max_ev_end` once in `NotefyUi::show` and pass `max_ev_end: f64` into `timeline::show_without_scrollbar`, `tab::show`, and `timeline::show_scrollbar`.
  - Reuse `timeline::NoteHitZone`, `timeline::hit_test_note_zone`, and editing constants in `tab.rs`; delete dead `max_span_sec`, redundant scrollbar gutter fill, and stale `#[allow(dead_code)]`.

### 6. CI & Isolation Tooling (`.github/workflows/`, `scripts/`)
- `.github/workflows/ci.yml`: Add `pull_request:` alongside `push:` with identical `paths-ignore`. In `bundle-windows`, replace `cargo test -p notefy-plugin` with `cargo test --workspace` and add `powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1`.
- `.github/workflows/version-bump.yml`: Add `timeout-minutes: 10` to `jobs.bump`.
- `scripts/check-isolation.sh`: Capture `dsp_tree=$(cargo tree -p notefy-dsp)`, `ui_tree=$(cargo tree -p notefy-ui)`, and `all_tree=$(cargo tree)` before grepping so `set -euo pipefail` fails immediately on `cargo tree` errors.

## Risks / Trade-offs

- **Windows vs macOS `platform_drop` compilation**: `mac_drop::DropGuard` only compiles on `target_os = "macos"`, while local dev runs on Windows. → **Mitigation**: Define a platform-neutral `pub struct DropGuard` wrapper in `platform_drop.rs` with `#[cfg(target_os = "windows")]` and `#[cfg(target_os = "macos")]` internals (and a no-op `#[cfg(not(any(target_os = "windows", target_os = "macos")))]` stub) so `editor.rs` compiles identically on all three OSes; macOS CI builds verify `mac_drop`.
- **Single-rect badge hit-testing in `tab.rs`**: Replacing per-badge `ui.interact` with `canvas_resp` hit-testing changes how headless tests interact with badges if they query egui widget IDs. → **Mitigation**: Keep `last_badge_rects` / `last_canvas_rect` test probes intact and update any affected assertions in `tab/tests.rs` within Agent 7's scope.
- **Multi-instance `instruments.json` merge**: Merging disk entries on write is lock-free best-effort across processes; simultaneous writes within the same millisecond still serialize via atomic rename, and unique `.tmp` names prevent corrupt partial writes. → **Mitigation**: Acceptable for desktop DAW plugin instances; no OS file-lock dependency needed.
