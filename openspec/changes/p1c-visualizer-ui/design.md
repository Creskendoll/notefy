# Design: P1C — Note Visualizer UI

## Context
Runs in parallel with `p1a` and `p1b` after p0 defines `VisualizerSnapshot`, `UiActions`, `NotefyUi`, `apply_theme` (`CONTRACTS.md §5.5`) and the `midi_*` helpers in `notefy-dsp::types`. `NotefyUi::show` is called every frame (~60 fps) by `nih_plug_egui` and by the preview.

## Goals / Non-Goals

**Goals:**
- Smooth 60 fps `egui::Painter` rendering with low CPU (< 3% of a core with 512 visible events).
- High-contrast dark theme suited to FL Studio's UI.
- Coordinate math and state transitions as **pure functions** → unit-testable without a GUI.
- Standalone visual preview using synthetic data.

**Non-Goals:** audio processing, `nih_plug` bindings, guitar tab rendering, parameter sliders (Settings panel is in `notefy-plugin`, p3a).

## Decisions

### Layout (min window 480×300, default 900×520)
- **HUD** strip on top (height ≈ 120 px, fixed): left = big note label (`A4`, ~64 px font) with Hz below (`440.8 Hz`, 1 decimal) and signed cents (`+3 c`); centre = horizontal tuning bar `-50c … +50c` (needle position = `cents_to_frac(cents) ∈ [0,1]`; colour green ≤ ±5c, amber ≤ ±15c, red beyond); right = level/confidence bar (confidence 0..1 fill, `rms_db` −80..0 as thin meter) and buttons `Freeze` (toggle), `Clear`, `#`/`b` (shows the current style, click ⇒ `toggle_accidental_style`).
- **Timeline** fills the rest. Left gutter 48 px with note labels (every octave C label bold, every semitone grid line, black-key rows slightly darker). The playhead is the right edge.
- Idle (`active_note == None`): note label `--`, needle hidden, timeline untouched.
- All colors/sizes are constants in `theme.rs` (palette: bg `#14161A`, grid `#262A31`, octave line `#3A404A`, text `#E6E8EB`, accent `#4FC3F7`, active note `#FFB74D`, completed notes hued by pitch class (12-colour wheel, saturation 55%, value 85%)).

### Pure functions (in `timeline.rs`, `pub(crate)`, each with unit tests)
```rust
pub(crate) fn time_to_x(t: f64, now: f64, window_sec: f32, rect: Rect) -> f32;           // right edge = now
pub(crate) fn midi_to_y(midi: f32, lo: f32, hi: f32, rect: Rect) -> f32;                  // hi at top; rows are centered on integer midi
pub(crate) fn visible_events<'a>(ev: &'a [NoteEvent], now: f64, window_sec: f32) -> &'a [NoteEvent]; // binary search, events are chronological
pub(crate) fn auto_frame(current: (f32, f32), events: &[NoteEvent], now: f64, window_sec: f32, dt: f32) -> (f32, f32);
pub(crate) fn hit_test(events: &[NoteEvent], pos: Pos2, now: f64, window_sec: f32, lo: f32, hi: f32, rect: Rect) -> Option<usize>;
pub(crate) fn cents_to_frac(cents: f32) -> f32;                                           // -50→0.0, 0→0.5, +50→1.0, clamped
```
- **Auto-framing:** target range = [min_visible_midi − 2, max_visible_midi + 2] over events visible in the window (only the active note if there are none, else default C3–C5); expand to at least **24 semitones** span (centered), clamp to MIDI 21–108 (A0–C8). Smooth with `v += (target − v) · (1 − exp(−dt/0.15))` for both ends. If there is nothing to show keep the last range.
- **Manual vertical override:** mouse wheel over the timeline shifts both ends by `scroll_y / 40` semitones and sets `manual = true` (auto-framing off); **double-click** re-enables auto-framing. Scrolling beyond A0/C8 is clamped.
- **Rendering:** events are drawn as rounded rects (`rounding 3`), height 0.8 of a semitone row; completed notes use the pitch-class colour at 85% alpha, the active note uses the accent colour and extends to the playhead (`end = now`); min block width 2 px (very short events remain visible); labels (`midi_to_label`) drawn inside blocks only if width ≥ 28 px, clipped to the block. Only events inside the time window are painted (`visible_events`).
- **Tooltips:** on hover show `Note label`, start→end seconds relative to now (`−2.31 s → −1.80 s`), duration ms, `avg_cents` (signed), confidence %.
- **Gutter:** labels via `midi_to_label` using `snapshot.accidental_style`.

### State (`NotefyViewState`, private to the crate, owned by `NotefyUi`)
`frozen: bool`, `frozen_now_sec: f64`, `view: (f32, f32)`, `manual_view: bool`. `Freeze` ON captures `frozen_now_sec = snapshot.now_sec` and the timeline uses it instead of `snapshot.now_sec`; the HUD keeps updating live while frozen (active note readout is *not* frozen — only the timeline scroll). OFF resumes live time. `Clear` and `#`/`b` only set the corresponding `UiActions` flag for one frame (`show()` returns it); the host applies them. The UI never mutates the snapshot.

### Robustness
`show()` must not panic for: empty events; NaN/inf times; `end_sec < start_sec`; midi outside 0..=127; `window_sec ≤ 0` (treated as 10.0); `sample_rate ≤ 0`; 100 000 events (draw only the visible slice); rect of zero size.

### Preview (`examples/preview.rs`, `eframe 0.31`)
Builds a looping 16-second scripted melody (E2…A4 walking line with a vibrato note, a legato run, a rest, extremes A0 and C7), advances a synthetic `now_sec` with wall-clock time, keeps the last note active. Keys: `Space` = toggle silence (stop adding notes, active note closes), `L` = long-note test, `E` = emit edge-case snapshot (NaN/empty/huge). Honors `UiActions` (clear removes synthetic events; toggle flips `AccidentalStyle`). Window title shows FPS.

## Risks / Trade-offs
- **egui version alignment:** `notefy-ui` must use `egui 0.31` (pinned by p0) — the version `nih_plug_egui` re-exports — so `p2` compiles without duplicate-crate conflicts. `scripts/check-isolation.sh` enforces it.
- **HiDPI/scale:** egui points; no pixel math. Test the preview at 100% and 200% (`WINIT_X11_SCALE_FACTOR=2`).
- **Continuous repaint:** `nih_plug_egui` redraws continuously; the preview must call `ctx.request_repaint()`. `show()` itself must not call `request_repaint` in a way that burns CPU when the plugin window is closed (it's not called then).
