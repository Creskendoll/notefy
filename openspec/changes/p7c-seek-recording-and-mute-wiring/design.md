# Design: P7C — Seek-Bar Recording, Left-Anchored Playback & Mute-Safe Persistence Wiring

## Context
See `proposal.md` for motivation. This sync checkpoint merges `p7a-hud-menus-and-seekbar-ui` and `p7b-params-and-history-punchin` and wires them end-to-end in `crates/notefy-plugin/src/{lib.rs,pipeline.rs,editor.rs}`.

## Goals / Non-Goals
**Goals:**
- Guarantee that recording from song playback starts at `0.0 s` (or the user's seek bar position), identical to opening an audio file.
- Guarantee that muting/bypassing the plugin in FL Studio (which triggers `Plugin::reset()` / epoch bump) or reopening the editor NEVER wipes `NoteHistory`.
- Wire `UiActions::seek_to_sec` and `params.show_confidence_meter` cleanly in `editor.rs` without touching the real-time audio thread's zero-alloc / zero-lock invariant.

**Non-Goals:**
- Reading DAW bar/beat grid or song-position-pointer from `ProcessContext::transport().pos_samples()` (keep recording position explicitly controlled by Notefy's seek bar so looping/punch-in in FL Studio behaves predictably and DAW-agnostically).

## Decisions

### 1. Timeline-Anchored Timestamp Remapping (`crates/notefy-plugin/src/pipeline.rs`)
`PitchDetector` emits `PitchEstimate.timestamp_samples` starting from `0` after every `prepare()`/`reset()`. Previously, `UiPipeline` passed raw `PitchEstimate`s straight to `NoteTracker`, which caused two bugs:
1. Any epoch bump (`Plugin::reset()`, mute, reopen) forced `history.reset()` because timestamps went back to `0`.
2. Any silence processed before playback shifted the first note away from `0.0 s`.

**Solution (UI-thread only, zero audio-thread overhead):**
Add to `UiPipeline`:
```rust
playhead_sec: f64,                 // current timeline position (starts at 0.0)
record_anchor_playhead_sec: f64,   // playhead at the start of the current recording segment
record_anchor_raw_samples: Option<u64>, // first raw timestamp_samples of current segment
pending_punch_in: bool,            // true after seek_to(); triggers truncate_from on first new frame
```
- When `pump_at()` pops `est: PitchEstimate` from `self.consumer`:
  1. If `self.pending_punch_in` is `true`:
     - `self.history.truncate_from(self.playhead_sec);`
     - `self.pending_punch_in = false;`
  2. If `self.record_anchor_raw_samples` is `None`:
     - `self.record_anchor_raw_samples = Some(est.timestamp_samples);`
     - `self.record_anchor_playhead_sec = self.playhead_sec;`
  3. Compute remapped timeline time:
     ```rust
     let anchor_raw = self.record_anchor_raw_samples.unwrap();
     let delta_samples = est.timestamp_samples.saturating_sub(anchor_raw);
     let timeline_sec = self.record_anchor_playhead_sec + delta_samples as f64 / self.sample_rate as f64;
     let remapped_samples = (timeline_sec * self.sample_rate as f64).round().max(0.0) as u64;
     ```
     Pass `PitchEstimate { timestamp_samples: remapped_samples, ..est }` to `self.tracker.process(&remapped, &mut self.history)`.
  4. Update `self.playhead_sec = self.tracker.now_sec().max(self.playhead_sec);`
- When playback pauses (250 ms stall timeout) or `epoch` bumps / `just_opened`:
  - Call `self.tracker.finish(&mut self.history);`
  - Set `self.record_anchor_raw_samples = None;` (so the next playback segment seamlessly continues from `self.playhead_sec`!).
  - **NEVER** call `self.history.reset()` or `self.clear_clip()` on epoch bump or `just_opened`!
  - If `shared.sample_rate()` actually changed, call `self.tracker.set_sample_rate(new_sr)` (which only resets tracker state, not `NoteHistory`).
- `pub fn seek_to(&mut self, target_sec: f64)`:
  - If `!target_sec.is_finite()`, return.
  - `let target = target_sec.max(0.0);`
  - `self.tracker.finish(&mut self.history);`
  - `self.tracker.reset();`
  - `self.current_pitch = None;`
  - `self.playhead_sec = target;`
  - `self.record_anchor_raw_samples = None;`
  - `self.pending_punch_in = true;`
- On `UiActions { clear_history: true, .. }`:
  - `self.history.reset();`
  - `self.tracker.reset();`
  - `self.clear_clip();`
  - `self.playhead_sec = 0.0;`
  - `self.record_anchor_raw_samples = None;`
  - `self.pending_punch_in = false;`
- On `load_analyzed_clip(analyzed)`:
  - Loads clip events starting at `0.0`, sets `self.playhead_sec = 0.0` (so the playhead starts at the beginning of the loaded clip, matching recording!).
- `snapshot()` sets `now_sec: self.playhead_sec` (and removes `window_sec` parameter sync; passes `10.0` constant for the remaining struct field).

### 2. Audio Thread (`crates/notefy-plugin/src/lib.rs`)
- Keep `Plugin::reset()` resetting `self.detector.reset()` and bumping `self.shared.bump_epoch()` so the UI knows to drain stale ring items and re-anchor `record_anchor_raw_samples = None`.
- Because `UiPipeline` no longer wipes `NoteHistory` on epoch bump, FL Studio channel rack / mixer slot mute-unmute preserves all notes with zero extra atomics and zero audio-thread allocations.

### 3. Editor Wiring & Shim Cleanup (`crates/notefy-plugin/src/editor.rs`, `crates/notefy-ui/src/lib.rs`)
- In `editor.rs`:
  - Remove the `if state.params.sync_transport.value() { state.ui.set_frozen(...); }` block.
  - Call `state.ui.set_show_confidence_meter(state.params.show_confidence_meter.value());` before `state.ui.show(ui, &snapshot)`.
  - Handle `if let Some(sec) = actions.seek_to_sec { pipeline.seek_to(sec); }`.
- In `crates/notefy-ui/src/lib.rs`:
  - Remove the temporary `is_frozen`, `set_frozen`, and `set_follow_live` shims left over from `p7a`.

## Risks / Trade-offs
- [Floating-point rounding when converting `timeline_sec` to `remapped_samples`] → At 48 kHz, `u64` sample precision is `~20.8 µs` and `f64` mantissa stays exact past thousands of hours; `saturating_sub` guarantees monotonic non-decreasing timestamps within a recording segment.
- [Loading an audio clip then clicking seek bar] → While `loaded_clip.is_some()`, live audio is ignored so `seek_to` safely moves the visual playhead over the clip without modifying clip notes.
