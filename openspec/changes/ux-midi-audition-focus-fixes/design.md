# Design

## Context

See [proposal.md](proposal.md) for motivation. All five changes operate on the UI thread, offline clip loader, or pure-Rust `notefy-dsp` crate; the real-time `process()` audio thread is untouched.

## Goals / Non-Goals

**Goals:**
- Reliable `"Standard MIDI File"` clipboard export + clear FL Studio paste guidance.
- Pure-`std` SMF Format 0/1 import via `File -> Open MIDI...` and drag-and-drop.
- Consistent isolated-pitch note audition regardless of whether an audio clip is loaded.
- `60.0` px compact top HUD with all elements fitting cleanly.
- Zero retained `egui` keyboard focus on non-text widgets so host Spacebar transport works after clicking any button.

**Non-Goals:**
- No FL Studio proprietary internal clipboard format (violates DAW-agnostic invariant).
- No spectral source separation on audio clips.
- No new external crate dependencies.

## Decisions

### 1. Copy MIDI (`crates/notefy-plugin/src/clip.rs`, `editor.rs`, `notefy-ui/src/lib.rs`)
- **Clipboard owner**: Change `copy_midi_to_clipboard` signature on Windows to `pub fn copy_midi_to_clipboard(events: &[NoteEvent], tempo_bpm: f64) -> Result<(), String>` (keeping public signature stable) and pass `GetActiveWindow()` (from `user32`) or `ptr::null_mut()` to `OpenClipboard`? Decision: use `GetForegroundWindow()` / `GetActiveWindow()` fallback `ptr::null_mut()` inside `win_clipboard::set_midi`? Actually `OpenClipboard(ptr::null_mut())` is standard when no delayed rendering is used; keep `OpenClipboard(ptr::null_mut())` and also verify `EmptyClipboard()` + `SetClipboardData(format, mem)` succeed.
- **UX**: Add `.on_hover_text("Copy notes as Standard MIDI File (in FL Studio: Piano Roll menu -> File -> Paste from MIDI clipboard / Shift+Ctrl+V)")` on the `Copy MIDI` button in `notefy-ui/src/lib.rs`.
- **Alternative rejected**: Writing FL Studio's undocumented internal `.flp` score clipboard format — violates DAW-agnostic constraint.

### 2. Open & Drag-Drop MIDI (`crates/notefy-dsp/src/midi.rs`, `notefy-plugin/src/clip.rs`, `pipeline.rs`, `editor.rs`, `notefy-ui/src/lib.rs`)
- **Parser signature** in `crates/notefy-dsp/src/midi.rs`:
  `pub fn midi_bytes_to_events(bytes: &[u8]) -> Result<Vec<NoteEvent>, String>`
  - Validates `MThd` (6-byte header), format `0` or `1`, positive PPQN division (SMPTE negative division returns `Err("SMPTE timecode MIDI files are not supported")`).
  - Collects tempo changes `(abs_tick: u64, mpqn: u32)` across all tracks (default `500_000` µs/quarter = 120 BPM) and converts ticks to seconds using a sorted tempo map.
  - Tracks active notes per `(channel, pitch)` (with running status support, `0x9n` vel>0 = NoteOn, `0x9n` vel=0 or `0x8n` = NoteOff). Unclosed notes at track end are closed at the track's final tick (minimum 1 tick duration).
  - Sorts resulting `NoteEvent`s by `(start_sec, midi)`, assigns sequential `id: 1..`, `avg_cents: 0.0`, `confidence: 1.0`, `is_active: false`.
- **UI / Editor wiring**:
  - `UiActions`: add `pub open_midi: bool`.
  - `MenuRects`: add `open_midi: egui::Rect` (for tests).
  - `File` menu: add `Open MIDI...` right after `Open Audio...`.
  - `DialogKind`: add `OpenMidi` using `rfd::FileDialog::new().add_filter("MIDI", &["mid", "midi"]).pick_file()`.
  - `UiPipeline`: add `pub fn load_midi_events(&mut self, events: Vec<NoteEvent>)` which drains `consumer`, calls `reset_board()`, inserts all events into `self.history` (calling `begin_event` + `close_active(ev.end_sec)`), sets `self.loaded_clip = None`, and sets `self.playhead_sec` to the max `end_sec` (or `0.0` if empty).
  - **Drag-and-drop routing** in `editor.rs`: helper `is_midi_path(path: &Path) -> bool` checking extension `mid` or `midi` (case-insensitive). Both `state.drops` (`WM_DROPFILES`) and `actions.dropped_audio` route `.mid`/`.midi` paths (or bytes with `.mid`/`.midi` name) to `midi_bytes_to_events` -> `pipeline.load_midi_events(...)`; all other files go to `start_clip_job(...)`.

### 3. Isolated Note Audition (`crates/notefy-plugin/src/audition.rs`, `pipeline.rs`)
- **Decision**: In `AuditionPlayer::trigger`, always call `self.render_tone(&event, host_rate, a4_hz)` regardless of whether `clip` is `Some` or `None`.
- Keep `trigger` signature unchanged (or ignore `_clip`) to minimize diff, and update `audition_clip_slice_matches_duration_and_fades_edges` / `clicking_note_triggers_audition_through_process_channels` tests to assert isolated synthesized tone output.
- **Alternative rejected**: Bandpass-filtering `LoadedClip::samples` — still bleeds overlapping harmonics in polyphonic audio and introduces filter ringing.

### 4. Compact 60 px HUD (`crates/notefy-ui/src/theme.rs`, `hud.rs`)
- **Constants**:
  - `theme::HUD_HEIGHT = 60.0` (was `120.0`).
  - `hud::PILLS_STRIP_HEIGHT = 16.0` (was `22.0`).
  - `hud::show_inner`: vertical padding `4.0` (was `8.0`), leaving `52.0` px inner height.
  - `paint_note_readout`: `note_font_size = (rect.height() * 0.54).clamp(18.0, 30.0)`, `hz_text`/`cents_text` `FontId::monospace(11.0)`.
  - `paint_tuning_bar`: `bar_h = 10.0_f32.min(rect.height() * 0.34)`, `LABEL_GAP = 2.0`, `LABEL_H = 11.0`, `CONF_TEXT_H = 0.0` (place `"Conf 85%"` inline or omit label text when compact, or `CONF_BAR_H = 5.0` with `CONF_TEXT_H = 10.0` if `stack_h <= rect.height()` — concretely: `bar_h = 10.0`, `LABEL_GAP = 2.0`, `LABEL_H = 10.0`, `CONF_GAP = 2.0`, `CONF_BAR_H = 5.0` = `29.0` px total, which fits inside `52.0 - 16.0 = 36.0` px with `7.0` px to spare! Put the `"Conf XX%"` text at the right of the confidence bar or at `9.5` px font).

### 5. Host Spacebar Passthrough (`crates/notefy-ui/src/lib.rs`, `crates/notefy-plugin/src/editor.rs`)
- **Decision**: At the end of `NotefyUi::show` (and also after `settings::show` / `ResizableWindow::show` in `editor.rs`), if `let Some(id) = ctx.memory(|m| m.focused()) { ctx.memory_mut(|m| m.surrender_focus(id)); }`.
- **Rationale**: Notefy has zero text-input widgets. Surrendering `egui` focus every frame ensures `Button`, `SelectableLabel`, and `CollapsingHeader` never hold `egui` keyboard focus, so `ctx.wants_keyboard_input()` stays `false` and `Space` passes through `baseview` to FL Studio's transport, matching the horizontal scrollbar (`Sense::drag()`).

## Risks / Trade-offs

- [FL Studio `Ctrl+V` expectation] → Users expecting `Ctrl+V` to paste MIDI in FL Studio Piano Roll will still need `File -> Paste from MIDI clipboard` (`Shift+Ctrl+V`); mitigated by explicit tooltip on `Copy MIDI`.
- [Compact HUD confidence text legibility] → At `60 px` total HUD height, confidence percentage text must be compact (`9.5 px` or inline) to avoid overlapping the `-50c / 0 / +50c` labels; verified by unit tests checking rect non-overlap inside `60 px`.
