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
In `crates/notefy-plugin/src/settings.rs`:
- `tracker_config(params: &NotefyParams) -> TrackerConfig`: set `max_voices: params.max_voices.value().clamp(1, MAX_VOICES as i32) as u8`.
- `show(ui, params, setter)`: add row `ui.label("Max Voices")` + `ui.add(ParamSlider::for_param(&params.max_voices, setter))` with hover tooltip `"1 = monophonic MPM; 2-8 = polyphonic multi-F0"`.

## Pinned Pipeline & Plugin (`lib.rs`, `pipeline.rs`, `clip.rs`)

- **`lib.rs`:**
  - Change `producer: rtrb::Producer<PitchFrame>` and `consumer: Option<rtrb::Consumer<PitchFrame>>` (`RING_CAPACITY = 256`).
  - In `capture()`:
    ```rust
    self.detector.set_noise_gate_db(self.params.noise_gate_db.value());
    let voices = self.params.max_voices.value().clamp(1, MAX_VOICES as i32) as u8;
    self.detector.set_max_voices(voices);
    ```
    Call `self.detector.push_stereo_poly(left, right, &mut on_frame)` / `push_samples_poly(mono, &mut on_frame)`.
- **`pipeline.rs`:**
  - `UiPipeline` holds `consumer: rtrb::Consumer<PitchFrame>` and `active_notes: Vec<NoteInfo>`.
  - On each popped `PitchFrame`:
    - `self.current_pitch = Some(frame.primary_estimate())` (if `frame.voice_count > 0`).
    - `self.tracker.process_frame(&frame, &mut self.history)`.
    - Update `self.active_notes = self.tracker.active_notes()`.
  - `snapshot()` passes `active_note: self.active_notes.first().copied()` and `active_notes: &self.active_notes`.
- **`clip.rs`:**
  - `analyze_clip` sets `detector.set_max_voices(config.max_voices)` and feeds `detector.push_samples_poly(chunk, |frame| tracker.process_frame(&frame, &mut history))`.
