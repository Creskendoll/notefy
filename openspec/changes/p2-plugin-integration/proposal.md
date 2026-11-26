# Proposal: P2 — Plugin Integration (Sync Checkpoint)

- **Read first:** `openspec/PLAN.md`, `openspec/CONTRACTS.md` (§6 threading model is the heart of this change)
- **Depends on:** `p1a-pitch-detection-dsp`, `p1b-note-tracker-dsp`, `p1c-visualizer-ui` (all merged into main; start from the merge, not from `checkpoint-0`)
- **Blocks:** `p3a-host-parameters`, `p3b-docs-and-packaging`
- **Owned Crates / Files:** `crates/notefy-plugin/src/{lib,editor,pipeline}.rs`, `crates/notefy-dsp/examples/analyze_wav.rs` (extend), `crates/notefy-dsp/tests/pipeline.rs` (new). p2 **may** touch other crates' files to repair interface mismatches, but must list every such fix in its report.

## Why
This is the **sync checkpoint** that wires the three parallel branches into a working end-to-end VST3/CLAP/standalone plugin so the user can test real instrument audio in FL Studio before parameter polish and packaging. It is also where any contract gaps found by Phase 1 get cleaned up (see each Phase-1 report's "workarounds" list).

## What Changes
- `pipeline.rs`: the audio-thread/UI-thread glue — `rtrb` channel of `PitchEstimate` (capacity 256), shared atomics (`sample_rate_bits`, `reset_epoch`, `dropped_frames`), and a UI-side `UiPipeline { consumer, tracker, history, last_rx: Instant, epoch_seen }` with `fn pump(&mut self, ...)` and `fn snapshot(&mut self) -> VisualizerSnapshot<'_>` (details in `design.md`).
- `lib.rs`: `NotefyPlugin` creates the channel in `default()`, owns the `PitchDetector` + `Producer`; `initialize()` calls `detector.prepare(sr)`, publishes the sample rate, bumps the epoch; `reset()` resets the detector and bumps the epoch; `process()` feeds the detector (skipping it while the editor is closed) and pushes estimates, dropping on full.
- `editor.rs`: egui editor closure draining the ring into `NoteTracker`/`NoteHistory`, building `VisualizerSnapshot`, calling `NotefyUi::show`, applying `UiActions` (`clear_history` → `history.clear()`, `toggle_accidental_style` → plugin-local style state), stall handling (`tracker.finish()` after 250 ms without estimates).
- `analyze_wav.rs`: new `--notes` flag runs `PitchDetector → NoteTracker → NoteHistory` and prints timestamped events.
- `tests/pipeline.rs`: automated end-to-end test (synthetic melody WAV-less: generate samples in memory → detector → tracker → expected `NoteEvent`s).

**Out of Scope:**
- Host-persisted parameters and the Settings panel (`p3a-host-parameters`); until then the accidental style is plugin-local and a4/min-confidence/etc. use `TrackerConfig::default()`.
- README/CI (`p3b-docs-and-packaging`).
- Guitar tabs (Iteration 2).

## Capabilities

### New Capabilities
- `audio-to-ui-pipeline`: Lock-free streaming from `PitchDetector` (audio thread) to `NoteTracker`/`NoteHistory`/`NotefyUi` (editor thread) with reset, stall and editor-closed handling, plus an automated end-to-end test.

## Impact
- Modifies `crates/notefy-plugin/`, `analyze_wav.rs`, adds `tests/pipeline.rs`.
- Unlocks `p3a` and `p3b` once Checkpoint 2 passes and `checkpoint-2` is tagged.
