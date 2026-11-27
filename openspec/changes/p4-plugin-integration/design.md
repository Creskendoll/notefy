# Design: p4 — Plugin Integration, Max Voices Parameter & Clip Analysis

## Architectural Context for Implementing Agent

- **Pinned deps:** `nih_plug` / `nih_plug_egui` are pinned git revisions in `Cargo.toml` — never switch to crates.io.
- **Parameter IDs:** Existing IDs in `NotefyParams` (`noise_gate`, `min_confidence`, `a4_hz`, `min_note_ms`, `accidental`, `sync_transport`, `show_confidence`) MUST NOT be renamed.

## Pinned Parameter & Settings (`params.rs`, `settings.rs`)

In `crates/notefy-plugin/src/params.rs`:
```rust
#[id = "max_voices"]
pub max_voices: IntParam,
```
Initialized in `NotefyParams::new`:
```rust
max_voices: IntParam::new("Max Voices", 1, IntRange::Linear { min: 1, max: MAX_VOICES as i32 }),
```
Add `#[cfg(test)] pub(crate) fn with_max_voices(mut self, max_voices: i32) -> Self` helper for tests, and update existing tests in `params.rs`:
- `param_ids_defaults_ranges_are_stable`: update `assert_eq!(map.len(), 8, ...)` and assert `"max_voices"` has name `"Max Voices"`, default `1.0`, min `1.0`, max `8.0`.
- `params_state_roundtrip`: add `("max_voices", 4.0)` to `target_values`.

In `crates/notefy-plugin/src/settings.rs`:
- `tracker_config(params: &NotefyParams) -> TrackerConfig`: set `max_voices: params.max_voices.value().clamp(1, MAX_VOICES as i32) as u8`.
- `show(ui, params, setter)`: add row `ui.label("Max Voices")` + `ui.add(ParamSlider::for_param(&params.max_voices, setter))` with hover tooltip `"1 = monophonic MPM; 2-8 = polyphonic multi-F0"`.

## Pinned Pipeline, Editor & Plugin (`editor.rs`, `lib.rs`, `pipeline.rs`, `clip.rs`)

- **`editor.rs`:**
  - Change `editor::create` signature from `consumer: rtrb::Consumer<PitchEstimate>` to `consumer: rtrb::Consumer<PitchFrame>` (and import `notefy_dsp::PitchFrame`).
- **`lib.rs`:**
  - Change `producer: rtrb::Producer<PitchFrame>` and `consumer: Option<rtrb::Consumer<PitchFrame>>` (`RING_CAPACITY = 256`).
  - In `prepare_detector()`: re-apply both `set_noise_gate_db(...)` and `set_max_voices(...)` after `prepare()`.
  - In `capture()`:
    ```rust
    self.detector.set_noise_gate_db(self.params.noise_gate_db.value());
    let voices = self.params.max_voices.value().clamp(1, MAX_VOICES as i32) as u8;
    self.detector.set_max_voices(voices);
    ```
    Call `self.detector.push_stereo_poly(left, right, &mut on_frame)` / `push_samples_poly(mono, &mut on_frame)`.
  - Update `CLAP_DESCRIPTION` to `Some("Real-time monophonic & polyphonic note visualizer")`.
  - Update existing tests in `lib.rs` (`initialize_preserves_noise_gate_param`, `buffer_size_sweep_produces_continuous_estimates`) where `consumer.pop()` yields `PitchFrame` (`frame.voice_count > 0` instead of `est.is_voiced`).
- **`pipeline.rs`:**
  - `UiPipeline` holds `consumer: rtrb::Consumer<PitchFrame>` and `active_notes: Vec<NoteInfo>`.
  - Update `remap(&self, frame: PitchFrame) -> PitchFrame` (replacing `PitchEstimate`).
  - On each popped `PitchFrame`:
    - `self.current_pitch = (frame.voice_count > 0).then(|| frame.primary_estimate());` (clears to `None` on silence).
    - `self.tracker.process_frame(&remapped, &mut self.history);`
    - `self.active_notes = self.tracker.active_notes();`
  - **Clear `self.active_notes.clear()`** on every reset/stop path:
    1. Epoch change / `just_opened` in `pump_at`
    2. `self.loaded_clip.is_some()` early return in `pump_at`
    3. `STALL_TIMEOUT` in `pump_at` (trigger when `!self.active_notes.is_empty() || self.current_pitch.is_some()`)
    4. `load_analyzed_clip`
    5. `seek_to` and `apply_actions(clear_history)`
  - In `apply_actions(delete_note_id)`: check `let was_active = self.history.events().iter().any(|ev| ev.is_active && ev.id == id);` (do NOT use `self.history.active()`, which only inspects the most recent active event); if `was_active`, call `self.tracker.reset(); self.active_notes.clear();`.
  - `snapshot()` passes `active_note: self.active_notes.first().copied()` and `active_notes: &self.active_notes`.
  - Update existing `pipeline.rs` test helpers (`voiced`, `unvoiced`, `make_pipeline`, `push_note`, `recorded_notes_pipe`) to use `PitchFrame` (`PitchFrame::from_mono(...)`).
- **`clip.rs`:**
  - `analyze_clip` sets `detector.set_max_voices(config.max_voices)` and feeds `detector.push_samples_poly(chunk, |frame| tracker.process_frame(&frame, &mut history))`.
