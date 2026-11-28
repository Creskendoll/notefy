# Proposal: cleanup-plugin — notefy-plugin clip perf, pipeline dedupe & dead code

## Dependencies & Scope

- **Depends on:** `cleanup-ui` merged first (it removes `window_sec` and the snapshot fields from `pipeline.rs`).
- **Owned files:** `crates/notefy-plugin/src/{lib.rs, pipeline.rs, clip.rs, editor.rs, settings.rs, audition.rs}`.
- **Out of scope:** feature work; `Cargo.toml` pins (`egui-baseview` stays for `windows_keyboard_workaround`); extracting Win32 FFI into new files (see below).

## Why

- `pipeline.rs` is 1,302 L with ~790 L of tests. Soft target is ~1,000 L per file.
- `clip.rs::decode_audio` allocates a new `SampleBuffer` for every packet.
- `clip::run_job` sends a full `events.to_vec()` `Progress` on the last chunk and then another full clone in `Finished`. The worker is faster than real time, so many queued `Progress` messages pile up between UI frames and `apply_clip_progress` rebuilds the whole `NoteHistory` for each one.
- `analyze_clip` is a second copy of the analysis loop that only tests (and the dead `analyze_audio_file`) call.
- Verified dead: `analyze_audio_file`, `ClipAnalysisJob::name`/`name()` (no `.name()` caller outside `params.rs`), `ClipJobUpdate::Progress::duration_sec` (ignored by `..` in `poll_clip_job`), `settings::SETTINGS_ORDER` (only its own test), the `toggle_accidental_style` branch in `UiPipeline::apply_actions` (the editor handles that action itself and passes only `clear_history`/`delete_note_id`, `editor.rs:236-243`), the `target_os = "macos"` dialog branch (macOS is unsupported per `AGENTS.md`).
- `begin_clip_load` doesn't reset `last_active_playhead_sec`. After a failed load, a later auto-stop can rewind the playhead to a stale value.

## What Changes

1. **`clip.rs`:** reuse one `Option<SampleBuffer<f32>>` across packets (reallocate when `decoded.capacity()` or spec grows/changes); don't send the final-chunk `Progress` (`processed < total_samples` in the emit condition); delete `analyze_audio_file`, `ClipAnalysisJob::name`, `Progress::duration_sec`; delete `analyze_clip` and make its 2 tests go through `ClipAnalysisJob::spawn` with a small drain-to-`Finished` test helper. That removes the duplicate loop with no new production abstraction.
2. **`editor.rs`:** `poll_clip_job` drains the queue, keeps only the **latest** `Progress`, applies it once per frame, and skips it entirely if `Finished`/`Failed`/disconnect is in the same drain. Move the drain into `fn drain_clip_job(job: &ClipAnalysisJob, pipeline: &mut UiPipeline) -> bool /* still running */` so it is testable without building `EditorUserState`. Delete the macOS branch in `start_dialog`.
3. **`pipeline.rs`:**
   - `fn reset_board(&mut self)` for the three near-identical blocks: `apply_actions(clear_history)`, `begin_clip_load`, `load_analyzed_clip` (reset `history`, `tracker`, `active_notes`, `current_pitch`, `playhead_sec = 0`, `record_anchor_raw_samples`, `pending_punch_in`, `auto_recording`, `silence_since_sec`, `last_active_playhead_sec = 0`). Draining the audio ring stays at the call sites (`clear_history` doesn't drain today; `clear_history` also gains `current_pitch = None`, which is harmless). This also fixes the `begin_clip_load` drift.
   - **Do not** use it for the epoch/mute reset, `seek_to`, or the stall timeout: those set `last_active_playhead_sec = self.playhead_sec` on purpose. `0.0` there would make a later auto-stop rewind the playhead to 0.
   - Keep the two bulk-load loops separate: `apply_clip_progress` leaves active events open, `load_analyzed_clip` closes all.
   - Delete the dead `toggle_accidental_style` branch and `style_toggle_flips_names`.
   - Move tests to `src/pipeline/tests.rs` (`#[cfg(test)] mod tests;`).
4. **`settings.rs`:** delete `SETTINGS_ORDER` and `settings_order_matches_priority_list`.
5. **`lib.rs` tests:** delete `vst3_class_id_is_16_bytes` (`VST3_CLASS_ID: [u8; 16]` already fixes the length at compile time). **Keep** the three passthrough tests but make `assert_passthrough` call `process_channels(.., editor_open = true, ..)` so they actually run the detector: bit-exact passthrough is the plugin's core promise, and with the editor closed `capture` returns early so today's tests prove nothing.
6. **Win32:** keep the one-line duplicate-`HWND` guard in `win_drop::install` (`if subclasses().lock().contains_key(&(child as isize)) { return; }` before `SetWindowLongPtrW`). It can't be unit-tested (no Win32 harness); no code path is known to call `install` twice for one `HWND`, so it is defensive only.

## Dropped from the first draft (and why)

- **Extracting `win_clipboard.rs` / `win_drop.rs`:** `clip.rs` (739 L) and `editor.rs` (554 L) are under the size target. The move touches ~300 lines of `unsafe` code with no behavior test, and CI is Linux (`clippy -D warnings`), where a missed `cfg` leaves unused imports (`DropQueue`, `GuiContext`) and fails the build. Revisit only if those files grow.
- **Splitting `create()`'s update closure into `handle_ui_actions`/`handle_file_drops`:** needs nih-plug/egui borrow juggling, has no tests, no measurable gain.
- **`UiPipeline::events()` accessor to avoid `snapshot().events.to_vec()`:** the clone happens once per button click.
- **Pruning `host_playing_defaults_true_and_roundtrips`:** it pins the default (`true`) that makes sync-transport work; keep.
- **Moving `lib.rs` tests:** 825 L, under target.
- **`take_audition_tx` → `pub(crate)`:** nitpick.

## Impact

- No user-visible change except: a failed clip load no longer leaves a stale auto-stop anchor, and long clips load with far fewer history rebuilds.
