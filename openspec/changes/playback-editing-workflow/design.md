# Design

## Context

See `proposal.md` for motivation and scope. Notefy is a 3-crate Rust workspace (`notefy-dsp`, `notefy-ui`, `notefy-plugin`) with strict crate isolation and real-time audio-thread safety (no heap allocations, locks, blocking I/O, or logging in `process()`). Both the VST3/CLAP plugin and the standalone binary run `NotefyPlugin` + `nih_plug_egui` (`egui 0.31` via `egui-baseview`).

Currently:
- `AuditionPlayer` (`crates/notefy-plugin/src/audition.rs`) pre-renders a single `NoteEvent` into `pending: Vec<f32>` and streams it through `audition_tx -> audition_rx` (`AUDITION_RING_CAPACITY = 65_536`). `mix_audition()` adds samples into all output channels in `process_channels()`. There is no flush mechanism on the ring and no polyphonic timeline playback.
- `NoteHistory` (`crates/notefy-dsp/src/history.rs`) is a `VecDeque<NoteEvent>` sorted ascending by `start_sec` (assumed by `viewport::visible_events()`), with `remove_by_id` but no manual insert/update primitives.
- `UiPipeline` (`crates/notefy-plugin/src/pipeline.rs`) retains `loaded_clip: Option<LoadedClip>` for opened audio files, but does not retain raw PCM samples from live DAW recording (`NotefyPlugin::capture()` only pushes `PitchFrame`s).
- `win_drop` (`crates/notefy-plugin/src/editor.rs`) hooks Windows `WM_DROPFILES` but never calls `ctx.request_repaint()` on drop and has no macOS counterpart.

## Goals / Non-Goals

**Goals:**
- Pin every public struct, enum, method signature, constant, and algorithm formula so small implementation models have zero ambiguity.
- Preserve strict crate isolation (`notefy-dsp` has `std` + `realfft` only; `notefy-ui` has no `nih_plug`; `notefy-plugin` wires both) and zero-allocation RT audio safety (verified by `assert_no_alloc`).
- Partition implementation into clean parallel waves with disjoint file ownership so multiple agents can implement concurrently without merge conflicts.

**Non-Goals:**
- Undo/redo stack for manual note edits.
- Per-note manual `(string_idx, fret)` override storage in `TabCache`.
- Non-sine audio synthesis or playback of original recorded audio waveform.
- Linux standalone file drag-and-drop.

## Parallelization Architecture

To allow multiple small-model agents to implement concurrently with minimal merge conflicts, work is split into **3 waves**:

```
Wave 0 (Foundation — 1 agent, merges first):
  Shared contracts & data structures across crates:
  - crates/notefy-dsp/src/history.rs     (NoteHistory editing primitives)
  - crates/notefy-ui/src/lib.rs          (UiActions, NoteEditAction, VisualizerSnapshot, NotefyViewState fields)
  - crates/notefy-plugin/src/pipeline.rs (AudioShared atomics + UiPipeline state stubs/methods)

Wave 1 (6 Parallel Tracks — disjoint file ownership, up to 6 agents simultaneously):
  Track A (DSP/Audio Playback):          crates/notefy-plugin/src/audition.rs
  Track B (Piano Roll Editing):          crates/notefy-ui/src/timeline/viewport.rs, crates/notefy-ui/src/timeline.rs
  Track C (Guitar Tab Editing):          crates/notefy-ui/src/tab.rs
  Track D (Settings Feedback & Config):  crates/notefy-plugin/src/settings.rs, crates/notefy-plugin/src/clip.rs
  Track E (Audio Thread RT Hooks):       crates/notefy-plugin/src/lib.rs
  Track F (Platform File Drop Modules):  crates/notefy-plugin/src/platform_drop.rs (extracted from editor.rs win_drop + new mac_drop)

Wave 2 (UI & Editor Integration — 1 agent after Wave 1 merges):
  - crates/notefy-ui/src/lib.rs          (toolbar Play/Stop, shortcuts, re-analysis banner)
  - crates/notefy-plugin/src/pipeline.rs (wire live audio drain, playback stepping, edit application)
  - crates/notefy-plugin/src/editor.rs   (wire all UiActions, debounced re-analysis, platform_drop, settings previews)
```

Every Wave 1 track owns a disjoint set of files and compiles against the Wave 0 signatures independently.

## Decisions

### Decision 1: Real-time Audition Flush & Streaming Polyphonic Playback (`note-playback`)

**Choice:**
1. Add `audition_flush_epoch: AtomicU32` to `AudioShared` (`crates/notefy-plugin/src/pipeline.rs`) and `last_flush_epoch: u32` to `NotefyPlugin` (`crates/notefy-plugin/src/lib.rs`).
   - On `stop()`, `seek()`, or new single-note audition, the UI thread clears `AuditionPlayer` local state and calls `shared.bump_audition_flush()` (`fetch_add(1, Ordering::Release)`).
   - At the start of `NotefyPlugin::mix_audition()`, if `shared.audition_flush_epoch() != self.last_flush_epoch`, update `self.last_flush_epoch` and drain `while self.audition_rx.pop().is_ok() {}` before mixing. This is strictly O(ring_size), lock-free, and zero-allocation.
2. Extend `AuditionPlayer` (`crates/notefy-plugin/src/audition.rs`) with a streaming polyphonic sequence synthesizer (`SequencePlayer` internal state) rather than pre-rendering the entire song into one huge `Vec<f32>`.
   - **Ring lookahead cap:** `PLAYBACK_LOOKAHEAD_SEC: f64 = 0.080` (80 ms, e.g. `3840` samples at `48000 Hz`). `pump_sequence()` only pushes samples while `ring_occupancy < lookahead_samples`, so UI playhead position stays within `<= 80 ms` of heard audio and stop/seek feels instant.
   - **Synthesis math per sample at `t = sample_index as f64 / sample_rate as f64`:**
     - Active notes are those with `ev.start_sec <= t && t < ev.end_sec`.
     - For each active note:
       - `cents = if ev.avg_cents.is_finite() { ev.avg_cents } else { 0.0 }`
       - `freq = midi_to_hz(ev.midi as f32 + cents / 100.0, a4_hz)` (skip if `!freq.is_finite() || freq <= 0.0`)
       - `local_t = t - ev.start_sec`
       - `note_dur = ev.end_sec - ev.start_sec`
       - `phase = std::f64::consts::TAU * f64::from(freq) * local_t`
       - `env = fade_sec(local_t, note_dur, FADE_SEC as f64)` where `FADE_SEC = 0.005` (`5 ms`) raised-cosine, clamped to `min(FADE_SEC, note_dur * 0.25)` for short notes.
       - `voice_sample = (phase.sin() as f32) * TONE_GAIN * env` (`TONE_GAIN = 0.2`).
     - If `active_count > 1`, multiply sum by `1.0 / (active_count as f32).sqrt()`. Clamp final sample to `[-1.0, 1.0]`.
   - **End-of-sequence:** `end_sec = max(ev.end_sec)` across all notes. Stop automatically when `current_sec >= end_sec + 0.050`.
   - **Wrap-to-zero:** When `start_sequence(events, start_sec, ...)` is called with `start_sec >= end_sec - 0.010`, reset `start_sec = 0.0`.
   - **Playhead sync:** `AuditionPlayer::playback_position_sec() -> Option<f64>` returns `Some((self.seq_sample_cursor.saturating_sub(ring_occupancy)) as f64 / sample_rate as f64)` clamped to `[0.0, end_sec]`. While playing, `UiPipeline` mirrors this into `playhead_sec` and requests continuous repaints (`ctx.request_repaint()`).

**Exact `AuditionPlayer` signatures:**
```rust
pub const PLAYBACK_LOOKAHEAD_SEC: f64 = 0.080;
pub const GATE_PREVIEW_DURATION_SEC: f64 = 0.200;
pub const GATE_PREVIEW_MIN_GAIN: f32 = 0.0001;
pub const GATE_PREVIEW_MAX_GAIN: f32 = 0.25;

impl AuditionPlayer {
    pub fn start_sequence(
        &mut self,
        events: &[NoteEvent],
        start_sec: f64,
        sample_rate: f32,
        a4_hz: f32,
    ) -> bool; // returns false if events is empty or sample_rate invalid

    pub fn stop_sequence(&mut self);
    pub fn is_sequence_playing(&self) -> bool;
    /// Returns current heard playhead position while sequence is playing.
    pub fn sequence_playhead_sec(&self, ring_slots_occupied: usize) -> Option<f64>;

    /// Plays a sine tone at `a4_hz` for exact `duration_ms` (no 150 ms clamp), gain 0.2.
    pub fn trigger_duration_preview(&mut self, duration_ms: f32, sample_rate: f32, a4_hz: f32);

    /// Plays a 200 ms sine tone at `a4_hz` with linear gain `10^(db/20)` clamped to `[0.0001, 0.25]`.
    pub fn trigger_gate_preview(&mut self, noise_gate_db: f32, sample_rate: f32, a4_hz: f32);

    /// Existing `pump()` streams either single-tone `pending` OR active sequence up to lookahead.
    pub fn pump(&mut self, tx: &mut rtrb::Producer<f32>);
}
```

**Alternatives considered:**
- Pre-rendering the entire song into a `Vec<f32>`: rejected because a 10-minute song at 96 kHz would allocate ~230 MB and stutter the UI thread on Spacebar press.
- Synthesizing inside `process()` on the audio thread: rejected because sharing mutable `Vec<NoteEvent>` with the audio thread requires double-buffering/epoch swaps and adds complexity to the RT path; streaming over the existing `rtrb::Producer<f32>` with 80 ms lookahead keeps `process()` trivial and 100% allocation-free.

---

### Decision 2: `NoteHistory` Editing Primitives (`note-editing`)

**Choice:** Add 3 methods to `NoteHistory` (`crates/notefy-dsp/src/history.rs`) and a shared constant `pub const MIN_EDIT_NOTE_SEC: f64 = 0.020;`:

```rust
pub const MIN_EDIT_NOTE_SEC: f64 = 0.020;

impl NoteHistory {
    /// Returns `max(ev.id for ev in self.events).saturating_add(1).max(1)`.
    pub fn next_free_id(&self) -> u64;

    /// Inserts a completed (`is_active = false`) manual note, sanitizing bounds
    /// (`start_sec >= 0.0`, `end_sec >= start_sec + MIN_EDIT_NOTE_SEC`, `midi <= 127`),
    /// assigning `next_free_id()` if `ev.id == 0` or collides, and inserting at the
    /// sorted position by `start_sec`. Returns the assigned `id`, or `None` if
    /// `start_sec` or `end_sec` is non-finite.
    pub fn insert_manual_note(&mut self, ev: NoteEvent) -> Option<u64>;

    /// Updates `midi`, `start_sec`, and `end_sec` for an existing completed (`!is_active`)
    /// note with `id`. Re-sorts into ascending `start_sec` order if `start_sec` changed.
    /// Rejects non-finite bounds or active notes (returns `false`).
    pub fn update_note(&mut self, id: u64, midi: u8, start_sec: f64, end_sec: f64) -> bool;
}
```

**Why:** `viewport::visible_events()` uses `partition_point` assuming `events` is sorted by `start_sec`. Keeping the invariant enforced inside `NoteHistory` guarantees UI views never break binary search.

---

### Decision 3: Unified `NoteEditAction` Contract Between `notefy-ui` and `notefy-plugin` (`note-editing`)

**Choice:** Define a single enum in `crates/notefy-ui/src/lib.rs` carried on `UiActions`:

```rust
#[derive(Debug, Clone, PartialEq)]
pub enum NoteEditAction {
    /// Create a new completed note (host assigns final `id`, sets `avg_cents = 0.0`, `confidence = 1.0`).
    Create {
        midi: u8,
        start_sec: f64,
        end_sec: f64,
    },
    /// Update an existing completed note's pitch and/or time bounds.
    Update {
        id: u64,
        midi: u8,
        start_sec: f64,
        end_sec: f64,
    },
}
```

And extend `UiActions`:
```rust
pub struct UiActions {
    // ... existing fields ...
    pub toggle_playback: bool,
    pub note_edit: Option<NoteEditAction>,
    pub confirm_reanalysis: bool,
    pub dismiss_reanalysis: bool,
}
```

And extend `VisualizerSnapshot`:
```rust
pub struct VisualizerSnapshot<'a> {
    // ... existing fields ...
    /// True while polyphonic timeline playback is running.
    pub is_playing: bool,
    /// True when a detection setting changed while manual edits exist, awaiting user decision.
    pub reanalysis_pending_confirm: bool,
}
```

**Geometry & Gesture Rules (zero ambiguity):**
- **Constants** (in `crates/notefy-ui/src/timeline/viewport.rs`, reused by `timeline.rs` and `tab.rs`):
  - `pub const NOTE_EDGE_GRAB_PX: f32 = 6.0;`
  - `pub const NOTE_MIN_RESIZE_WIDTH_PX: f32 = 14.0;`
  - `pub const DEFAULT_NEW_NOTE_SEC: f64 = 0.25;`
  - `pub const MIN_EDIT_NOTE_SEC: f64 = 0.020;`
  - `pub const DRAG_THRESHOLD_PX: f32 = 4.0;`
- **New `viewport.rs` helpers:**
  - `pub fn y_to_midi(y: f32, rect: egui::Rect, lo_midi: f32, hi_midi: f32) -> u8`: exact inverse of `midi_to_y`, rounded to nearest integer and clamped to `0..=127`.
  - `pub enum NoteHitZone { Body, LeftEdge, RightEdge }`
  - `pub fn hit_test_note_zone(pos: egui::Pos2, note_rect: egui::Rect) -> Option<NoteHitZone>`: returns `None` if `!note_rect.contains(pos)`; returns `Body` if `note_rect.width() <= NOTE_MIN_RESIZE_WIDTH_PX`; otherwise `LeftEdge` if `pos.x - note_rect.min.x <= NOTE_EDGE_GRAB_PX`, `RightEdge` if `note_rect.max.x - pos.x <= NOTE_EDGE_GRAB_PX`, else `Body`.
- **Piano Roll (`crates/notefy-ui/src/timeline.rs`) drag state** (stored in `NotefyViewState`):
  - `pub(crate) piano_drag: Option<PianoDragState>` where:
    ```rust
    pub(crate) enum PianoDragKind {
        Create { anchor_sec: f64, midi: u8 },
        Move { id: u64, orig_midi: u8, orig_start: f64, orig_end: f64, grab_offset_sec: f64 },
        ResizeLeft { id: u64, midi: u8, orig_end: f64 },
        ResizeRight { id: u64, midi: u8, orig_start: f64 },
    }
    pub(crate) struct PianoDragState {
        pub kind: PianoDragKind,
        pub current_midi: u8,
        pub current_start: f64,
        pub current_end: f64,
        pub origin_pos: egui::Pos2,
        pub moved: bool,
    }
    ```
  - During an active drag, paint the live preview rectangle in-place (hiding/dimming the original note for Move/Resize) so the user gets smooth 60 fps visual feedback without mutating `NoteHistory` every frame; on pointer release (`!pointer_down`), emit `NoteEditAction::Create` or `NoteEditAction::Update` and `actions.audition_note` (for Create/Move).
  - Simple primary click on an existing note (`!moved`, i.e., drag distance `< DRAG_THRESHOLD_PX`): preserves existing single-click audition (`actions.audition_note = Some(ev)`).
  - Simple primary click on empty space (`!moved`): creates a `DEFAULT_NEW_NOTE_SEC` (`0.25 s`) note at `(time, midi)` and auditions it.
  - Note: Keep existing `double_clicked()` auto-frame reset only when `Shift` is held OR when double-clicking the ruler/gutter, OR only on empty space? **Decision:** Move auto-frame reset to double-click on the piano-key gutter (`gutter_rect`) so single/rapid clicks on the canvas always create notes cleanly without accidentally resetting zoom.
- **Guitar Tab (`crates/notefy-ui/src/tab.rs`) drag & selection state** (stored in `NotefyViewState`):
  - `pub(crate) selected_tab_note_id: Option<u64>`
  - `pub(crate) tab_drag: Option<TabDragState>` (same pattern as `PianoDragState`, storing `orig_string_idx: usize`, `orig_fret: u8`, `orig_start: f64`, `orig_end: f64`, `current_string_idx: usize`, `current_start: f64`, `current_end: f64`).
  - Vertical drag across strings maps pointer `y` to nearest `target_string_idx` (`0..string_count`) using the inverse of `string_y()`, and computes `new_midi = (profile.strings[target_string_idx] as u16 + orig_fret as u16).min(127) as u8`.
  - Empty-space primary click on string `s` at time `t >= 0.0` emits `NoteEditAction::Create { midi: profile.strings[s], start_sec: t, end_sec: t + DEFAULT_NEW_NOTE_SEC }` and selects the newly created note.
  - Fret adjustment on `selected_tab_note_id` (when `!ctx.wants_keyboard_input()`):
    - `ArrowUp` or `+` / `=` key: `new_fret = (cur_fret + 1).min(profile.max_fret)`
    - `ArrowDown` or `-` key: `new_fret = cur_fret.saturating_sub(1)`
    - Emits `NoteEditAction::Update { id, midi: (open_midi + new_fret).min(127), start_sec, end_sec }` and `actions.audition_note`.
  - Right-click on a tab badge emits `actions.delete_note_id = Some(ev.id)`.

---

### Decision 4: Keyboard Shortcuts (`keyboard-shortcuts` & `note-playback`)

**Choice:** Handle global shortcuts in `NotefyUi::show()` (`crates/notefy-ui/src/lib.rs`) before rendering panels, strictly guarded by `if !ctx.wants_keyboard_input()`:
- `Space` (no `ctrl`/`command`/`alt`): if `playback_allowed && !snapshot.events.is_empty()` -> `actions.toggle_playback = true` (where `playback_allowed = self.state.standalone || !snapshot.follow_host`).
- `Ctrl/Cmd + S` (`i.modifiers.command && !i.modifiers.alt && !i.modifiers.shift && i.key_pressed(egui::Key::S)`): if `!snapshot.events.is_empty()` -> `actions.export_midi = true`.
- `Ctrl/Cmd + O` (`i.modifiers.command && !i.modifiers.alt && !i.modifiers.shift && i.key_pressed(egui::Key::O)`): `actions.open_audio = true`.
- Update `File` menu button labels/shortcuts using `egui::Button::new("Open Audio...").shortcut_text(shortcut_label("O"))` and `egui::Button::new("Export MIDI...").shortcut_text(shortcut_label("S"))`, where `shortcut_label(k)` returns `Cmd+{k}` on macOS (`cfg!(target_os = "macos")`) and `Ctrl+{k}` otherwise.

---

### Decision 5: Settings Audio Feedback (`settings-audio-feedback`)

**Choice:** Change `settings::show()` (`crates/notefy-plugin/src/settings.rs`) to return `SettingsFeedback`:

```rust
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct SettingsFeedback {
    /// `Some(min_note_ms)` when the user interacted with Min Note Duration (dragged or released).
    pub preview_duration_ms: Option<f32>,
    /// `Some(noise_gate_db)` when the user interacted with Noise Gate (dragged or released).
    pub preview_gate_db: Option<f32>,
    /// True if the interaction was a final release/commit (bypasses 250 ms drag throttle).
    pub immediate: bool,
}
```

In `EditorUserState` (`crates/notefy-plugin/src/editor.rs`), track `last_preview_at: Option<Instant>` and `last_preview_value: Option<(u8, i32)>` (kind + quantized value).
- Throttle interval: `const PREVIEW_THROTTLE_MS: u64 = 250;`.
- If `feedback.immediate` is `true`, OR (`value changed` AND `elapsed >= 250 ms`):
  - Stop any active sequence playback (`pipeline.stop_playback(&shared)`), flush the ring, and trigger `pipeline.trigger_duration_preview(ms, a4_hz)` or `pipeline.trigger_gate_preview(db, a4_hz)`.

---

### Decision 6: Lock-Free Live Audio Capture & Auto Re-analysis (`auto-reanalysis`)

**Choice:**
1. **Lock-free live audio capture ring:**
   - Add `pub const AUDIO_CAPTURE_RING_CAPACITY: usize = 65_536;` (~1.36 s at 48 kHz) in `crates/notefy-plugin/src/pipeline.rs`.
   - `NotefyPlugin` holds `audio_capture_tx: rtrb::Producer<f32>` and `audio_capture_rx: Option<rtrb::Consumer<f32>>` (passed to `UiPipeline`).
   - Inside `NotefyPlugin::capture()`, right after pushing samples into `self.detector`:
     - For stereo `[left, right, ..]`: for `i in 0..left.len().min(right.len())`, push `0.5 * (left[i] + right[i])` into `audio_capture_tx` (ignore `Err` on full ring — never block/allocate).
     - For mono `[mono]`: for `&s in mono`, push `s` into `audio_capture_tx`.
   - `UiPipeline` owns `live_audio: Vec<f32>`, `live_audio_sample_rate: f32`, `has_manual_edits: bool`.
   - Maximum cap: `pub const MAX_LIVE_AUDIO_SEC: f64 = 600.0;` (`max_samples = (sample_rate as f64 * MAX_LIVE_AUDIO_SEC) as usize`).
   - During `UiPipeline::pump_at()`:
     - When `loaded_clip.is_some()` or `loading.is_some()`, drain and discard `audio_capture_rx`.
     - Otherwise, drain `audio_capture_rx` into `self.live_audio` while `self.live_audio.len() < max_samples` (only while `follow_host` is true OR `auto_recording` is true, so idle silence in free-play mode isn't accumulated unnecessarily).
     - Reset `live_audio.clear()` on `clear_history()`, `load_midi_events()`, `begin_clip_load()`, or sample rate change.
2. **Zero-decode re-analysis (`crates/notefy-plugin/src/clip.rs`):**
   - Store `loaded_clip: Option<Arc<LoadedClip>>` in `UiPipeline` (cheap `Arc::clone` to hand to worker thread).
   - Add `ClipSource::Decoded(Arc<LoadedClip>)` to `ClipSource`. In `run_job()`, `ClipSource::Decoded(clip)` skips `decode_audio()` completely and runs `PitchDetector` + `NoteTracker` directly over `clip.samples`.
   - For live-recorded audio, `UiPipeline::reanalysis_source(&self) -> Option<Arc<LoadedClip>>` returns `self.loaded_clip.clone()` if present, else if `!self.live_audio.is_empty()` returns `Some(Arc::new(LoadedClip { name: "Recorded Audio".to_owned(), sample_rate: self.live_audio_sample_rate, samples: self.live_audio.clone() }))`.
   - Add `is_reanalysis: bool` (or `preserve_live_audio: bool`) on `ClipAnalysisJob` completion so finishing a live-audio re-analysis updates `history` without overwriting `loaded_clip` or clearing `live_audio`.
3. **Detection settings fingerprint & 150 ms debounce (`crates/notefy-plugin/src/settings.rs` & `editor.rs`):**
   - Define in `settings.rs`:
     ```rust
     #[derive(Debug, Clone, Copy, PartialEq)]
     pub struct DetectionSettings {
         pub noise_gate_db: f32,
         pub max_voices: u8,
         pub min_confidence: f32,
         pub min_note_ms: f32,
         pub a4_hz: f32,
     }
     pub fn detection_settings(params: &NotefyParams) -> DetectionSettings;
     ```
   - `const REANALYSIS_DEBOUNCE_MS: u64 = 150;`
   - In `EditorUserState`, track `last_detection_settings: DetectionSettings`, `reanalysis_due_at: Option<Instant>`, and `reanalysis_pending_confirm: bool`.
   - On each frame, if `current != last_detection_settings`:
     - Update `last_detection_settings = current`.
     - If `pipeline.has_reanalysis_audio()` and `!pipeline.is_actively_recording()`:
       - If `pipeline.has_manual_edits()`: set `reanalysis_pending_confirm = true` and `reanalysis_due_at = None`.
       - Else: set `reanalysis_due_at = Some(Instant::now() + Duration::from_millis(150))`.
   - When `reanalysis_due_at` elapses: spawn `ClipAnalysisJob::spawn(..., ClipSource::Decoded(clip), ...)` (dropping any in-flight job, which cancels it via `Arc<AtomicBool>`).
   - When `actions.confirm_reanalysis`: set `reanalysis_pending_confirm = false`, `pipeline.clear_manual_edits()`, and spawn `ClipAnalysisJob` immediately.
   - When `actions.dismiss_reanalysis`: set `reanalysis_pending_confirm = false`.

---

### Decision 7: Cross-Platform Standalone File Drop (`standalone-file-drop`)

**Choice:** Extract `win_drop` out of `crates/notefy-plugin/src/editor.rs` into a dedicated `crates/notefy-plugin/src/platform_drop.rs` module containing both `win_drop` (`#[cfg(target_os = "windows")]`) and `mac_drop` (`#[cfg(target_os = "macos")]`), sharing a unified `DropState`:

```rust
#[derive(Default)]
pub struct DropState {
    pub paths: parking_lot::Mutex<Vec<std::path::PathBuf>>,
    pub hovering: std::sync::atomic::AtomicBool,
    pub repaint_ctx: parking_lot::Mutex<Option<egui::Context>>,
}
```

- On first `update()` frame in `editor.rs`, store `drop_state.set_ctx(ctx.clone())`.
- **Windows (`win_drop`):**
  - On `WM_DROPFILES`: push paths to `drop_state.paths`, clear `hovering`, and call `drop_state.request_repaint()` so an idle standalone window wakes up immediately.
  - In `install(parent, drop_state, is_standalone)`: in standalone mode, also ensure `parent` itself (even if its class name is not `Baseview-*`) has `RevokeDragDrop` + `DragAcceptFiles(parent, 1)` + `subclass(parent, ...)`, in addition to any `Baseview-*` child.
- **macOS (`mac_drop`):**
  - Use direct Objective-C runtime C FFI (`#[link(name = "objc")]`, `#[link(name = "AppKit", kind = "framework")]`) with zero new Cargo dependencies:
    - Register a custom `NSView` subclass (`NotefyDropOverlayView`) or swizzle/add a transparent full-bounds child `NSView` onto the `ParentWindowHandle::AppKitNsView(ns_view)` that calls `registerForDraggedTypes:@[NSPasteboardTypeFileURL]`.
    - Implement `draggingEntered:` (checks pasteboard for `NSPasteboardTypeFileURL`; sets `hovering = true`, calls `request_repaint()`, returns `NSDragOperationCopy = 1`, or `0` if no file URL), `draggingExited:` (sets `hovering = false`, calls `request_repaint()`), and `performDragOperation:` (extracts file URL paths via `NSURL.path`, pushes to `drop_state.paths`, sets `hovering = false`, calls `request_repaint()`, returns `YES`).
    - Override `hitTest:` on the transparent child view to return `nil` for normal mouse events so it never intercepts clicks/drags meant for `egui-baseview`, while still receiving AppKit drag-and-drop (or install the dragging methods on the spawned `NSView` directly via `class_addMethod` / subclassing). **Pinned approach:** attach a lightweight `NotefyDropView` subview OR swizzle `draggingEntered:` / `draggingExited:` / `performDragOperation:` on the `baseview` `NSView` class itself and call `registerForDraggedTypes:` on the view instance — swizzling/adding methods on the `baseview` `NSView` avoids any `hitTest:` interference and mirrors `win_drop`'s `GWLP_WNDPROC` subclassing cleanly.
- **UI Hover Overlay (`crates/notefy-ui/src/lib.rs`):**
  - Add `pub external_file_hovering: bool` to `VisualizerSnapshot` (populated from `drop_state.is_hovering()`), and pass `external_file_hovering || !i.raw.hovered_files.is_empty()` to `timeline::paint_drop_overlay()`.

## Risks / Trade-offs

- **[Risk] Audio-thread capture ring overflow if UI thread stalls (e.g. modal dialog open during live recording)** → Mitigation: `audio_capture_tx.push()` drops samples silently on `Err` (never blocks or allocates). Re-analysis still works on captured audio; `assert_no_alloc` test verifies RT safety.
- **[Risk] Swizzling `NSView` drag methods on macOS inside a DAW could affect other views of the same class** → Mitigation: Only install `mac_drop` when `is_standalone == true` (matching the spec scope: standalone mode), and key the `DropState` map by `ns_view as usize` so unrelated views forward to the original implementation.
- **[Risk] Double-click auto-frame reset moved from canvas to gutter** → Mitigation: Gutter double-click + existing `Ctrl+Right-Click` zoom-to-fit remain available, while canvas primary clicks cleanly create notes without accidental camera resets.
- **[Risk] Polyphonic playback phase drift across long songs if using `f32` phase accumulation** → Mitigation: Compute `phase = TAU * f64::from(freq) * local_t` in `f64` directly from `(sample_cursor, ev.start_sec)`, guaranteeing zero cumulative phase drift.
