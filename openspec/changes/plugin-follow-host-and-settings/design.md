# Design: plugin-follow-host-and-settings — Top-Bar "Follow Host" Toggle, Auto-Record / 5s Silence Stop & Settings Reorder

## Architectural Context for Implementing Agent

- **Parameter ID stability:** In `crates/notefy-plugin/src/params.rs`, keep `#[id = "sync_transport"]` UNCHANGED. Only update the display string passed to `BoolParam::new("Follow Host", true)` (and in `with_sync_transport`).
- **Real-time audio thread untouched:** `crates/notefy-plugin/src/lib.rs` already runs `PitchDetector` continuously when `self.params.sync_transport.value() == false`. All auto-record / 5s silence logic runs on the UI thread inside `UiPipeline::pump_at` — zero audio-thread allocations, locks, or edits.

## 1. `notefy-ui` Top-Bar Button (`crates/notefy-ui/src/lib.rs` & `examples/preview.rs`)

1. Add `pub follow_host: bool` to `VisualizerSnapshot<'a>`.
2. Add `pub toggle_follow_host: bool` to `UiActions` (defaults to `false`).
3. Add `follow_host: egui::Rect` to `MenuRects` (`MenuRects::EMPTY` initializes it to `egui::Rect::NOTHING`).
4. In `draw_menu_bar`:
   After `File` (and alongside `"Auto-Focus"` from `ui-timeline-ux`), render:
   ```rust
   let fh = ui
       .selectable_label(snapshot.follow_host, "Follow Host")
       .on_hover_text("Sync recording with DAW transport; when off, auto-records on note input and stops after 5s of silence");
   rects.follow_host = fh.rect;
   if fh.clicked() {
       actions.toggle_follow_host = true;
   }
   ```
5. Update all `VisualizerSnapshot` struct literals in `crates/notefy-ui/src/lib.rs` tests (`follow_host: true`) and in `crates/notefy-ui/examples/preview.rs` (`follow_host: true`).

## 2. Host Parameter & Settings Reorder (`params.rs`, `settings.rs`)

1. In `crates/notefy-plugin/src/params.rs`:
   - Change `BoolParam::new("Sync Transport", true)` to `BoolParam::new("Follow Host", true)` (and same in `with_sync_transport`).
   - Update `param_ids_defaults_ranges_are_stable` test: `assert_eq!(sync_ptr.name(), "Follow Host");`.
2. In `crates/notefy-plugin/src/settings.rs`:
   - Export `pub const SETTINGS_ORDER: [&str; 7] = ["Max Voices", "Noise Gate", "Min Confidence", "Min Note Duration", "Accidentals", "Show Confidence Meter", "A4 Reference"];`.
   - Re-order the rows in `settings::show` to match `SETTINGS_ORDER` exactly, and remove the `"Sync Transport"` row completely.
   - In `settings::sync_pipeline(params: &NotefyParams, pipeline: &mut UiPipeline)`:
     Also call `pipeline.set_follow_host(params.sync_transport.value());`.

## 3. Auto-Record & 5s Silence Auto-Stop (`crates/notefy-plugin/src/pipeline.rs`)

### Constants & Fields on `UiPipeline`
```rust
/// Seconds of continuous silence before free-play (`follow_host == false`) auto-stops recording.
pub const AUTO_STOP_SILENCE_SEC: f64 = 5.0;
```
Add fields to `UiPipeline`:
```rust
/// Mirrors `params.sync_transport`: when false, auto-record on note and auto-stop after 5s silence.
follow_host: bool,
/// True while free-play auto-recording is actively advancing the timeline.
auto_recording: bool,
/// Playhead timestamp of the most recent frame with an active note during auto-recording.
last_active_playhead_sec: f64,
/// Playhead timestamp when continuous silence began during auto-recording.
silence_since_sec: Option<f64>,
```
Initialize in `UiPipeline::new`: `follow_host: true`, `auto_recording: false`, `last_active_playhead_sec: 0.0`, `silence_since_sec: None`.

Add setter/getter:
```rust
pub fn set_follow_host(&mut self, follow_host: bool) {
    if self.follow_host == follow_host {
        return;
    }
    self.follow_host = follow_host;
    if !follow_host {
        // Switching to free-play: close any in-progress host segment and arm idle state.
        self.tracker.finish(&mut self.history);
        self.active_notes.clear();
        self.current_pitch = None;
        self.record_anchor_raw_samples = None;
        self.auto_recording = false;
        self.silence_since_sec = None;
        self.last_active_playhead_sec = self.playhead_sec;
    } else {
        // Switching back to Follow Host: re-anchor on next host frame.
        self.auto_recording = false;
        self.silence_since_sec = None;
        self.record_anchor_raw_samples = None;
    }
}

pub fn follow_host(&self) -> bool {
    self.follow_host
}
```

### Frame Loop in `UiPipeline::pump_at`
Inside `while let Ok(frame) = self.consumer.pop()`:
1. If `!self.follow_host`:
   - If `!self.auto_recording`:
     - If `frame.voice_count == 0`:
       - `self.current_pitch = None;`
       - `self.last_rx = now;`
       - `continue;` (do NOT advance `playhead_sec`, do NOT punch-in, do NOT feed tracker).
     - Else (`frame.voice_count > 0`):
       - Start auto-recording!
       - `self.auto_recording = true;`
       - `self.record_anchor_raw_samples = None;` (re-anchors below to this frame's `timestamp_samples` at `self.playhead_sec`)
       - `self.last_active_playhead_sec = self.playhead_sec;`
       - `self.silence_since_sec = None;`
2. Run existing punch-in, anchor, remap, `tracker.process_frame`, `current_pitch`, `active_notes`, `playhead_sec`, `last_rx`.
3. If `!self.follow_host && self.auto_recording`:
   - If `!self.active_notes.is_empty()` || `frame.voice_count > 0`:
     - `if !self.active_notes.is_empty() { self.last_active_playhead_sec = self.playhead_sec; }`
     - `self.silence_since_sec = None;`
   - Else (silent frame & no active notes):
     - `let since = *self.silence_since_sec.get_or_insert(self.playhead_sec);`
     - `if self.playhead_sec - since >= AUTO_STOP_SILENCE_SEC`:
       - Auto-stop and trim trailing silence:
       - `self.tracker.finish(&mut self.history);`
       - `self.tracker.reset();`
       - `self.active_notes.clear();`
       - `self.current_pitch = None;`
       - `self.playhead_sec = self.last_active_playhead_sec;`
       - `self.record_anchor_raw_samples = None;`
       - `self.auto_recording = false;`
       - `self.silence_since_sec = None;`
4. Also reset `self.auto_recording = false; self.silence_since_sec = None; self.last_active_playhead_sec = self.playhead_sec;` in:
   - epoch change / `just_opened`
   - `seek_to`
   - `load_analyzed_clip`
   - `apply_actions(clear_history)`
   - `STALL_TIMEOUT` branch
5. In `UiPipeline::snapshot()`: set `follow_host: self.follow_host`.

## 4. Editor Wiring (`crates/notefy-plugin/src/editor.rs`)

After `state.ui.show(ui, &snapshot)` returns `actions`:
```rust
if actions.toggle_follow_host {
    let next = !state.params.sync_transport.value();
    setter.begin_set_parameter(&state.params.sync_transport);
    setter.set_parameter(&state.params.sync_transport, next);
    setter.end_set_parameter(&state.params.sync_transport);
    settings::sync_pipeline(&state.params, &mut pipeline);
}
```

## Unit Tests

- `crates/notefy-ui/src/lib.rs`:
  - `follow_host_button_emits_one_frame_toggle_pulse`
- `crates/notefy-plugin/src/settings.rs`:
  - `settings_order_matches_priority_list`
- `crates/notefy-plugin/src/pipeline.rs`:
  - `free_play_silence_does_not_advance_playhead`
  - `free_play_auto_starts_on_note_and_auto_stops_after_5s_silence_trimming_tail`
  - `free_play_short_silence_under_5s_keeps_recording`
  - `free_play_next_note_after_auto_stop_appends_at_last_note_end`
