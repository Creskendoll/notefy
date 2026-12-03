# Proposal

## Why

A full repository and tooling audit (`/ponytail-audit`) uncovered concrete P1 bugs (macOS file-dialog crashes, Win32/macOS drag-and-drop unsafe/leak hazards, multi-instance instrument clobbering, DAW preset desync, polyphonic history/live-audio corruption, MIDI tempo-map corruption, Guitar Tab out-of-bounds panics and stuck drags), P2 scalability and CI gaps (unbounded audio decode, O(N²) tab/MIDI/audition loops, missing `pull_request` and Windows workspace CI checks), and P3 dead-code/duplication debt. Fixing them through a prioritized, zero-overlap OpenSpec plan lets multiple small coding agents execute fixes in parallel without merge conflicts.

## What Changes

- **P1 — DSP MIDI hardening (`notefy-dsp`)**: Stable tempo-map sorting, zero-tempo (`mpqn == 0`) guard, explicit System Common/Real-Time (`0xF*`) rejection, checked/saturating arithmetic, `u64::MAX` export clamping, O(1) FIFO note pairing, and O(log M) cumulative tempo lookup.
- **P1 — DSP core correctness (`notefy-dsp`)**: Fix `NoteTracker::enforce_max_voices` to evict `Candidate` slots before `Active` notes and close evicted actives at `last_valid_sec`; sanitize `TrackerConfig.a4_hz` and cap `hysteresis_cents`; sync tracker IDs with `NoteHistory::next_free_id()`; preserve sorted order in `NoteHistory::begin_event`; guard `PitchDetector::prepare` against extreme sample rates; recompute confidence on `MultiF0Workspace` sub-octave switch and precompute bin ranges; fix `tab::solver::solve` `omitted_count` for empty `profile.strings`; wire `--max-voices` in `analyze_wav --notes`.
- **P1 — Plugin platform & persistence safety (`notefy-plugin`)**: Gate `rfd` background-thread dialog spawning to Windows so macOS runs on the AppKit main thread; reload `InstrumentStore` when `params.tab_instrument` changes after DAW state restore; use unique atomic temp paths and reload/merge custom entries in `InstrumentStore::save_to_disk()`; fix `platform_drop.rs` Win32 null/subclass/truncation hazards and add a macOS drop guard that removes `NSView` entries from `STATES` on close.
- **P1 — Plugin pipeline & clip integrity (`notefy-plugin`)**: Truncate `live_audio` on auto-stop silence trim and `pending_punch_in`; fix polyphonic `apply_clip_progress` and `delete_note_id` active-voice handling; clear stale `reanalysis_due_at` and `reanalysis_pending_confirm` when loading a new clip/MIDI; add cancellation, duration cap, and non-finite sanitization to `decode_audio()`; change `AnalyzedClip.clip` to `Arc<LoadedClip>` to eliminate full-buffer clones during re-analysis.
- **P1 — UI Guitar Tab & Instrument Editor safety (`notefy-ui`)**: Prevent out-of-bounds panics when instrument string count shrinks mid-drag; fix stuck drags when releasing mouse outside window; block `Ctrl+Plus`/`Ctrl+Minus` from mutating selected tab notes and `Ctrl+Right-Click` from deleting fret badges; allow wheel/middle-drag over fret badges; reset Rename prompt on instrument switch and fix `Escape` cancel; cull off-screen tab notes, cache event indices and variant fret bounds, and eliminate per-badge heap allocations.
- **P2 — Plugin audition & DSP library scale (`notefy-plugin`, `notefy-dsp`)**: Precompute sorted `(start_sec, end_sec, freq_hz)` and filter to the active 80 ms lookahead window in `AuditionPlayer::pump_sequence()`; make `InstrumentLibrary::from_json_lossy` O(N) without rebuilding built-ins per item; fix the surrogate-pair unit test to exercise `\uD834\uDD1E`.
- **P2 — UI timeline edge cases & layout (`notefy-ui`)**: Remove the early return in `timeline::show_without_scrollbar` that hides the ruler and transport buttons at tiny heights; use `ruler_tick_step` for vertical grid lines past 512 s; block right-click delete on active notes; sanitize `PianoDragKind` bounds and verify note existence on release; compute `max_event_end` once per frame.
- **P2 — CI & isolation tooling (`.github/workflows/`, `scripts/`)**: Trigger `ci.yml` on `pull_request` as well as `push`; run full `cargo test --workspace` and `scripts/check-isolation.ps1` on Windows CI; add `timeout-minutes: 10` to `version-bump.yml`; fail closed in `scripts/check-isolation.sh` if `cargo tree` errors.
- **P3 — Lean cleanup (`notefy-dsp`, `notefy-ui`, `notefy-plugin`)**: Remove dead `AudioShared::host_playing` plumbing, unused `InstrumentError::InvalidFormat`, duplicate inline MIDI tests, duplicate `tab.rs`/`viewport.rs` constants and hit-zone helper, dead `max_span_sec`, test-only dead wrappers, stale `#[allow(dead_code)]`, release-mode `SettingsProbe` writes, per-frame `drop_state.set_ctx()` lock, and `EditorUserState::reanalysis_job: Mutex<bool>`.

## Capabilities

### New Capabilities

- `dsp-midi-parser`: Deterministic, bounded, and hardened SMF MIDI parsing and export in `notefy-dsp`.
- `dsp-note-tracking`: Sanitized pitch detection, voice-priority tracking, ordered note history, precomputed multi-F0 analysis, and O(N) instrument library deserialization in `notefy-dsp`.
- `plugin-platform-lifecycle`: Cross-platform file dialog threading, safe Win32/macOS drag-and-drop lifecycle, DAW preset state sync, and multi-instance-safe instrument persistence in `notefy-plugin`.
- `plugin-pipeline-and-audio`: Synchronized live-audio capture trimming, polyphonic clip/delete integrity, bounded cancellable audio decoding, zero-clone re-analysis, and scalable audition playback in `notefy-plugin`.
- `ui-tab-and-timeline`: Panic-free, modifier-safe, culled Guitar Tab and Instrument Editor interactions plus robust timeline rendering in `notefy-ui`.
- `ci-and-isolation-tooling`: PR-gated CI checks, Windows workspace test/isolation coverage, workflow timeouts, and fail-closed crate isolation verification.

### Modified Capabilities

_(None — `openspec/specs/` currently has no main specs.)_

## Impact

- **Dependencies**: Zero new crate dependencies. Retains pinned `nih_plug` / `nih_plug_egui` / `egui-baseview` git revisions and `egui 0.31`.
- **Owned crates and files**:
  - `crates/notefy-dsp`: `src/midi.rs`, `src/tracker.rs`, `src/tracker/tests.rs`, `src/history.rs`, `src/pitch.rs`, `src/multi_f0.rs`, `src/tab.rs`, `src/tab/solver.rs`, `src/tab/library.rs`, `tests/midi.rs`, `tests/pitch.rs`, `tests/tab_solver.rs`, `examples/analyze_wav.rs`
  - `crates/notefy-plugin`: `src/platform_drop.rs`, `src/instruments.rs`, `src/audition.rs`, `src/editor.rs`, `src/settings.rs`, `src/clip.rs`, `src/pipeline.rs`, `src/pipeline/tests.rs`, `src/lib.rs`
  - `crates/notefy-ui`: `src/tab.rs`, `src/tab/editor.rs`, `src/tab/tests.rs`, `src/timeline.rs`, `src/timeline/viewport.rs`, `src/timeline/tests.rs`, `src/lib.rs`, `src/hud.rs`
  - Tooling: `.github/workflows/ci.yml`, `.github/workflows/version-bump.yml`, `scripts/check-isolation.sh`
- **Out of scope**:
  - Changes to `openspec/changes/ui-ux-and-record-mode/` or any in-flight feature work unrelated to audit findings.
  - Breaking changes to DAW parameter IDs, serialized preset JSON schemas, or `notefy-dsp` crate isolation rules.
  - Refactoring `timeline::show_without_scrollbar` or `tab::show` into new modules purely for line count (only surgical, scoped helper extractions where needed).
  - Removing `egui-baseview` from `crates/notefy-plugin/Cargo.toml` (required for Cargo feature unification of `windows_keyboard_workaround`).
