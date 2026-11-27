# Design: clip-progressive-ui — Loading Indicator & Progressive Note Drawing for Opened/Dropped Audio

## Architectural Context for Implementing Agent

- **Depends on Wave 1 (`clip-streaming-worker`) and Wave 2 (`plugin-follow-host-and-settings`):** `ClipAnalysisJob`, `ClipJobUpdate`, and `ClipSource` already exist in `crates/notefy-plugin/src/clip.rs`; `follow_host` already exists on `VisualizerSnapshot`.
- **Crate isolation:** `LoadingProgress` lives in `crates/notefy-ui/src/lib.rs` (pure `egui` / `std`, no `nih_plug`).

## 1. `LoadingProgress` & Top-Bar Indicator (`crates/notefy-ui/src/lib.rs`, `examples/preview.rs`)

### Public Struct & Snapshot Field (`crates/notefy-ui/src/lib.rs`)
```rust
/// Progress status for an audio file currently being decoded/analyzed in the background.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadingProgress {
    /// Display name of the file (e.g. `"piano.wav"`).
    pub label: String,
    /// `None` while decoding (indeterminate); `Some(0.0..=1.0)` during note analysis.
    pub progress: Option<f32>,
}
```
Add to `VisualizerSnapshot<'a>`:
```rust
/// Present while an opened or dragged-in audio file is being processed.
pub loading: Option<LoadingProgress>,
```
Add to `MenuRects`:
```rust
loading_bar: egui::Rect,
loading_fill: egui::Rect,
```
(Default `egui::Rect::NOTHING` in `MenuRects::EMPTY`.)

### Rendering in `draw_menu_bar`
Inside `egui::menu::bar(ui, |ui| { ... })`, after `File`, `Auto-Focus`, and `Follow Host`, add a right-aligned section when `let Some(loading) = &snapshot.loading`:
```rust
ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
    if let Some(raw_p) = loading.progress {
        let p = if raw_p.is_finite() { raw_p.clamp(0.0, 1.0) } else { 0.0 };
        let (bar_rect, _) = ui.allocate_exact_size(egui::vec2(64.0, 6.0), egui::Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(bar_rect, egui::CornerRadius::same(2), theme::BG);
        let fill_rect = egui::Rect::from_min_size(
            bar_rect.min,
            egui::vec2(bar_rect.width() * p, bar_rect.height()),
        );
        if p > 0.0 {
            painter.rect_filled(fill_rect, egui::CornerRadius::same(2), theme::ACCENT);
        }
        painter.rect_stroke(
            bar_rect,
            egui::CornerRadius::same(2),
            egui::Stroke::new(1.0_f32, theme::GRID),
            egui::StrokeKind::Inside,
        );
        rects.loading_bar = bar_rect;
        rects.loading_fill = fill_rect;
        ui.label(
            egui::RichText::new(format!("{} {:.0}%", loading.label, p * 100.0))
                .monospace()
                .size(11.0)
                .color(theme::TEXT_MUTED),
        );
    } else {
        ui.label(
            egui::RichText::new(format!("Loading {}...", loading.label))
                .monospace()
                .size(11.0)
                .color(theme::TEXT_MUTED),
        );
    }
    ui.add(egui::Spinner::new().size(12.0));
});
```
Update all `VisualizerSnapshot` literals in `crates/notefy-ui/src/lib.rs` tests and `crates/notefy-ui/examples/preview.rs` with `loading: None`.

## 2. Progressive Clip State in `UiPipeline` (`crates/notefy-plugin/src/pipeline.rs`)

Add field to `UiPipeline`:
```rust
/// Active background clip loading indicator; live frames are ignored while `Some`.
loading: Option<notefy_ui::LoadingProgress>,
```
Initialize `loading: None` in `UiPipeline::new`.

In `pump_at`:
Change `if self.loaded_clip.is_some()` guard to:
```rust
if self.loaded_clip.is_some() || self.loading.is_some() {
    while self.consumer.pop().is_ok() {}
    self.current_pitch = None;
    self.active_notes.clear();
    self.last_rx = now;
    return;
}
```
Add methods on `UiPipeline`:
```rust
/// Begin progressive loading of a new audio clip: clears the board and sets indeterminate loading.
pub fn begin_clip_load(&mut self, name: String) {
    while self.consumer.pop().is_ok() {}
    self.history.reset();
    self.tracker.reset();
    self.current_pitch = None;
    self.active_notes.clear();
    self.loaded_clip = None;
    self.playhead_sec = 0.0;
    self.record_anchor_raw_samples = None;
    self.pending_punch_in = false;
    self.auto_recording = false;
    self.silence_since_sec = None;
    self.loading = Some(notefy_ui::LoadingProgress {
        label: name,
        progress: None,
    });
}

/// Apply an incremental chunk snapshot from `ClipAnalysisJob` so notes draw gradually.
pub fn apply_clip_progress(&mut self, progress: f32, events: Vec<NoteEvent>, analyzed_sec: f64) {
    let clamped = if progress.is_finite() { progress.clamp(0.0, 1.0) } else { 0.0 };
    if let Some(loading) = &mut self.loading {
        loading.progress = Some(clamped);
    }
    self.history.reset();
    for ev in events {
        let is_active = ev.is_active;
        let end_sec = ev.end_sec;
        self.history.begin_event(ev);
        if !is_active {
            self.history.close_active(end_sec);
        }
    }
    if analyzed_sec.is_finite() {
        self.playhead_sec = analyzed_sec.max(0.0);
    }
}

/// Finalize clip loading: install completed events & `LoadedClip`, reset playhead to `0.0`, clear loading.
pub fn finish_clip_load(&mut self, analyzed: AnalyzedClip) {
    self.loading = None;
    self.load_analyzed_clip(analyzed);
}

/// Abort/fail clip loading and clear the loading indicator.
pub fn fail_clip_load(&mut self) {
    self.loading = None;
}
```
In `apply_actions(clear_history)`: also clear `self.loading = None;`.
In `snapshot()`: pass `loading: self.loading.clone()`.

## 3. Non-Blocking Editor Wiring (`crates/notefy-plugin/src/editor.rs`)

Add `clip_job: Mutex<Option<ClipAnalysisJob>>` to `EditorUserState` (initialized `Mutex::new(None)`).

Add helper:
```rust
fn start_clip_job(
    state: &EditorUserState,
    pipeline: &mut UiPipeline,
    name: String,
    source: ClipSource,
    config: TrackerConfig,
    noise_gate_db: f32,
    ctx: &egui::Context,
) {
    let wakeup_ctx = ctx.clone();
    let job = ClipAnalysisJob::spawn(
        name.clone(),
        source,
        config,
        noise_gate_db,
        Box::new(move || wakeup_ctx.request_repaint()),
    );
    // Dropping any previous job cancels it via `Drop`.
    *state.clip_job.lock() = Some(job);
    pipeline.begin_clip_load(name);
    ctx.request_repaint();
}
```
In `editor::create`'s update closure:
1. **Poll active `clip_job` right after `pipeline.pump(&state.shared)`:**
   Drain all available updates via `while let Ok(update) = job.try_recv()`:
   - `ClipJobUpdate::Decoding` → keep indeterminate loading.
   - `ClipJobUpdate::Progress { progress, events, analyzed_sec, .. }` → `pipeline.apply_clip_progress(progress, events, analyzed_sec);`
   - `ClipJobUpdate::Finished(analyzed)` → `pipeline.finish_clip_load(analyzed);` and mark job done (`*clip_job = None`).
   - `ClipJobUpdate::Failed(err)` → `nih_plug::nih_log!("Notefy: {err}"); pipeline.fail_clip_load();` and mark job done.
   - On `TryRecvError::Disconnected` → `pipeline.fail_clip_load();` and mark job done.
   - If a job is still running, call `ctx.request_repaint();` so the spinner animates smoothly.
2. **Cancel on `Clear`:** When `actions.clear_history` is true, set `*state.clip_job.lock() = None;` (cancels in-flight job).
3. **Replace synchronous `load_file` / `decode_audio` + `analyze_clip` calls:**
   - `DialogKind::OpenAudio` → `start_clip_job(..., ClipSource::Path(path), ...)`
   - Win32 `dropped_paths` (use the last dropped path if multiple) → `start_clip_job(..., ClipSource::Path(path), ...)`
   - `actions.dropped_audio` → construct `ClipSource::Path(p)` if `path.is_some()` else `ClipSource::Bytes(b)` and call `start_clip_job(...)`.

## Unit Tests

- `crates/notefy-ui/src/lib.rs`:
  - `loading_indicator_renders_determinate_bar_and_clamps_hostile_values`
- `crates/notefy-plugin/src/pipeline.rs`:
  - `progressive_clip_load_updates_events_and_ignores_live_frames`
  - `clear_history_cancels_loading_state`
