# Design: P2 — Plugin Integration (Sync Checkpoint)

## Context
Merges `p1a`, `p1b`, `p1c`. First point where the audio → pitch → note → UI pipeline runs inside a plugin host. All message flow rules are in `CONTRACTS.md §6`; this document pins the code-level structure and the pitfalls of `nih_plug_egui`.

## Goals / Non-Goals

**Goals:**
- Real-time-safe audio thread (`PitchDetector` + `rtrb::Producer`, no allocation/locks).
- Smooth 60 fps UI draining `rtrb::Consumer` into `NoteTracker` + `NoteHistory` → `NotefyUi`.
- Correct behaviour across: editor closed/reopened, host `reset()`, sample-rate change, stalled `process()`.

**Non-Goals:** host parameter sliders (`p3a`), documentation (`p3b`).

## Decisions

### Shared structures (`pipeline.rs`)
```rust
pub struct AudioShared {                     // Arc<AudioShared> held by plugin + editor
    pub sample_rate_bits: AtomicU32,         // f32::to_bits, written in initialize()
    pub reset_epoch: AtomicU32,              // fetch_add(1) in initialize() and reset()
    pub dropped_frames: AtomicU32,           // diagnostics; incremented when push() fails
}
pub struct UiPipeline {                      // UI thread only, behind parking_lot::Mutex in the editor user state
    consumer: rtrb::Consumer<PitchEstimate>,
    tracker: NoteTracker,
    history: NoteHistory,                    // new(512, 60.0)
    current_pitch: Option<PitchEstimate>,
    epoch_seen: u32,
    just_opened: bool,                       // set true in editor `build` closure on every Editor::spawn()
    last_rx: std::time::Instant,
    config: TrackerConfig,                   // p3a replaces this with param-derived values
}
```
- `NotefyPlugin { params: Arc<NotefyParams>, shared: Arc<AudioShared>, detector: PitchDetector, producer: rtrb::Producer<PitchEstimate>, consumer: Option<rtrb::Consumer<PitchEstimate>>, was_editor_open: bool }`. `default()` creates `RingBuffer::new(256)`, keeps `producer`, stores `Some(consumer)`; `editor(&mut self, ...)` calls `self.consumer.take()` (`Plugin::editor` is queried once after construction, and `Plugin` requires `Send`, not `Sync`).
- **`initialize(layout, buffer_config, ctx)`**: `detector.prepare(buffer_config.sample_rate)`; store `sample_rate_bits`; `reset_epoch.fetch_add(1, Release)`; return `true`. This may run multiple times (sample-rate change) — allocation is allowed here.
- **`reset()`**: `detector.reset()`; `reset_epoch.fetch_add(1, Release)`.
- **`process()`**: read `let is_open = params.editor_state.is_open();`. If `!is_open`, set `was_editor_open = false` and return `Normal` immediately (detector skipped, saves CPU). If `is_open && !was_editor_open`, set `was_editor_open = true`, call `detector.reset()`, and `shared.reset_epoch.fetch_add(1, Release)` so stale pre-close samples in the detector ring are cleared. Then for 2-channel buffers `detector.push_stereo(l, r, cb)`, for mono `detector.push_samples(ch, cb)`, where `cb = |e| { if producer.push(e).is_err() { shared.dropped_frames.fetch_add(1, Relaxed); } }`. Samples are never modified. Use `buffer.as_slice_immutable()` / `buffer.as_slice()` (no allocation); do **not** collect into a `Vec`.
- **Editor `build` closure (runs on every `Editor::spawn()`)**: call `notefy_ui::apply_theme(ctx)` and set `pipeline.just_opened = true` (`update` is **not** called while the window is closed, so reopen must be flagged in `build` + via `was_editor_open` on the audio thread, never by polling `is_open()` inside `update`).
- **Editor `update` closure (every frame)**: lock the `UiPipeline` mutex (UI thread only) and:
  1. Load `epoch = shared.reset_epoch.load(Acquire)`. If `epoch != epoch_seen || std::mem::take(&mut just_opened)` → drain & discard the consumer, `tracker.set_sample_rate(f32::from_bits(shared.sample_rate_bits.load(Acquire)))` (which also resets the tracker), `history.reset()`, `current_pitch = None`, `epoch_seen = epoch`.
  2. Drain: `while let Ok(est) = consumer.pop() { tracker.process(&est, &mut history); current_pitch = est.is_voiced.then_some(est); last_rx = Instant::now(); }`; then `history.prune(tracker.now_sec())`.
  3. **Stall:** if `last_rx.elapsed() > 250 ms` and `tracker.active_note().is_some()` → `tracker.finish(&mut history)`; `current_pitch = None`.
  4. Build `VisualizerSnapshot { current_pitch, active_note: tracker.active_note(), events: history.events(), now_sec: tracker.now_sec(), sample_rate, accidental_style: cfg.accidental_style, window_sec: 10.0 }` and call `ui.show(...)`. Apply returned `UiActions`: `clear_history` → `history.clear()`; `toggle_accidental_style` → flip `config.accidental_style` and `tracker.set_config(config)`.
- **Mutex rule:** `parking_lot::Mutex` locked **only** on the UI thread; the audio thread never touches it. `create_egui_editor`'s `T` must be `Send + Sync`; the `Mutex<UiPipeline>` satisfies it (`Consumer` is `Send`).
- **Logging:** no `nih_log!` in `process()`. `dropped_frames` is displayed in a small debug label in debug builds only.

### `analyze_wav --notes`
Same code path as the plugin: `PitchDetector::push_*` → `NoteTracker::process` → `NoteHistory`; prints `start_sec end_sec label cents confidence` per completed event and a final count. Uses `TrackerConfig::default()`.

### Automated e2e test (`tests/pipeline.rs`)
Generate in memory: pluck/saw melody `E2 0.5 s, G2 0.5 s, A2 0.5 s, silence 0.3 s, A0 0.8 s, A4 0.5 s, C6 0.4 s` at 44.1 **and** 48 kHz, push in blocks of 512 (and 64) → detector → tracker. Expect exactly 6 events with the right `midi` (40, 43, 45, 21, 69, 84), `start_sec` within ±60 ms for short-window notes (≥ 75 Hz) and ±100 ms for long-window notes (< 75 Hz, i.e. A0; matches `CONTRACTS.md §3` / `PLAN.md` ~85 ms long-window lag), `end_sec` within ±100 ms, and no extra events. This test is the gate for Checkpoint 2.

## Implementation notes (verified 2026-11-27)

`VERIFICATION.md` is the full report. Differences from the decisions above:

- `UiPipeline` carries a `sample_rate: f32` field so `VisualizerSnapshot::sample_rate` can be built without reading the atomic every frame (the design omitted it).
- The stall rule also clears `current_pitch` when no active note exists, so the HUD goes to `--` without waiting for the next frame.
- The test seam is `process_block(&mut [f32], &mut [f32])` (`lib.rs`). The `process_buffer(&mut Buffer)` seam promised by `p1-fixes` was never created because that change merged as planning only; `p2-fixes` reconciles the two.
- `SHORT_ACCEPT_MIN_HZ` in `crates/notefy-dsp/src/pitch.rs` was lowered from 110 Hz to 75 Hz so E2–A2 use the short window and meet the ±60 ms start tolerance in this change's spec. This is a cross-crate DSP change and must stay listed in the final report.
- `pipeline.rs` has no public way to update `TrackerConfig` or `window_sec`. `p3a` assumes both, so `p2-fixes` adds and freezes that API before p3a starts.

## Risks / Trade-offs
- **Interface mismatches between `p1a`/`p1b`/`p1c`** are resolved here; every fix must be reported so contracts stay truthful (update `CONTRACTS.md` if a signature changed).
- **FL Studio smart-disable / transport behaviour:** handled by the 250 ms stall rule; must be verified by the user.
- **Hop 256 vs. UI frame rate:** ~3 estimates per 16 ms frame at 48 kHz; ring capacity 256 gives ~1.4 s slack against UI throttling (FL Studio may throttle hidden editors). Overflow drops frames (never blocks); stale data is discarded when the editor reopens.
- **Scale factor:** `nih_plug_egui` uses scale factor 1.0 on Windows/Linux; text may look small on HiDPI Windows. Note it in the report; a fix (UI scale setting) is a later iteration.
