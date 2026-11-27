# Proposal: p4 — Plugin Integration, Max Voices Parameter & Clip Analysis

## Why

With polyphonic DSP detection (`p2-a`), polyphonic tracking/history (`p2-b`), and polyphonic UI rendering (`p3`) in place, `notefy-plugin` must expose the user-facing `Max Voices` host parameter (`1..=8`, default `1`), switch its lock-free `rtrb` audio-to-UI channel to `PitchFrame`, and pass `max_voices` to both live `process()` capture and offline clip analysis.

## What Changes

- Add `#[id = "max_voices"] pub max_voices: IntParam` (`1..=8`, default `1`) to `NotefyParams` (`crates/notefy-plugin/src/params.rs`).
- Add `"Max Voices"` `ParamSlider` to `settings::show` and wire `max_voices` into `settings::tracker_config` (`crates/notefy-plugin/src/settings.rs`).
- Switch `NotefyPlugin` (`crates/notefy-plugin/src/lib.rs`), `editor::create` (`crates/notefy-plugin/src/editor.rs`), and `UiPipeline` (`crates/notefy-plugin/src/pipeline.rs`) from `rtrb::RingBuffer<PitchEstimate>` to `rtrb::RingBuffer<PitchFrame>`.
- In `NotefyPlugin::capture`, read `self.params.max_voices.value() as u8` via atomic `IntParam::value()`, call `self.detector.set_max_voices(...)`, and run `push_samples_poly` / `push_stereo_poly`.
- In `UiPipeline`, call `tracker.process_frame(&frame, &mut history)`, store `active_notes: Vec<NoteInfo>`, and pass `&self.active_notes` in `VisualizerSnapshot`.
- Update `crates/notefy-plugin/src/clip.rs` (`analyze_clip`) to use `config.max_voices` with `push_samples_poly` + `process_frame`.

## Dependencies & Ownership

- **Depends on:** `p2-a-multi-f0-detector`, `p2-b-poly-tracker-history`, `p3-poly-ui-hud`.
- **Owned crates/files:**
  - `crates/notefy-plugin/src/params.rs`
  - `crates/notefy-plugin/src/settings.rs`
  - `crates/notefy-plugin/src/editor.rs`
  - `crates/notefy-plugin/src/lib.rs`
  - `crates/notefy-plugin/src/pipeline.rs`
  - `crates/notefy-plugin/src/clip.rs`
- **Out of scope:**
  - Documentation & README updates (`p5-docs-and-readme`).
  - Guitar tab / fretboard mapping.

## Capabilities

### New Capabilities
- `max-voices-plugin-control`: Host-automatable `Max Voices` (`1..=8`) parameter wired end-to-end through the real-time audio thread, UI pipeline, Settings drawer, and offline clip analyzer.

### Modified Capabilities
- None.

## Impact

- Real-time audio thread (`NotefyPlugin::process`) remains allocation-free and lock-free (`rtrb::RingBuffer<PitchFrame>` + atomic `IntParam::value()`).
- Default `max_voices = 1` preserves exact monophonic MPM behavior for existing DAW projects.
