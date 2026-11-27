# Proposal: P4B — Timeline Navigation, Growing Board & FL Studio Keybinds

- **Read first:** `openspec/PLAN.md`, `openspec/CONTRACTS.md` (§5.5, §7)
- **Depends on:** `p3a-host-parameters`, `p3b-docs-and-packaging` (current `main`)
- **Parallelizable with:** `p4a-permanent-history`
- **Owned Crates / Files:** `crates/notefy-ui/src/{lib.rs,timeline.rs,hud.rs,theme.rs}`, `crates/notefy-ui/examples/preview.rs` (do not edit `Cargo.toml` or `Cargo.lock`)

## Why
Currently the timeline renders a fixed-width `[now - window_sec, now]` window where older notes scroll off the left edge and cannot be revisited, and there is no horizontal panning or zooming. Users need to navigate their full captured note history using familiar FL Studio Piano Roll navigation shortcuts and controls as the timeline grows continuously.

## What Changes
- **Growing timeline span:** Track `total_duration_sec = max(render_now, last_event_end_sec, view_span_sec as f64)` so the timeline board expands as more notes are captured instead of discarding older time regions.
- **Navigable viewport:** Replace the fixed `[render_now - window_sec, render_now]` window with `view_start_sec: f64`, `view_span_sec: f32` (default `10.0`, range `0.5..=3600.0` s), and `follow_live: bool` (default `true`).
- **FL Studio default navigation shortcuts & controls:**
  - `Mouse Wheel` → vertical scroll (semitones)
  - `Shift + Mouse Wheel` → horizontal scroll (time)
  - `Ctrl + Mouse Wheel` → Playlist-style horizontal compression/zoom centered at cursor X (wheel **down** shows more seconds / narrower note blocks; wheel **up** zooms back in), read from egui's Ctrl+wheel zoom channel
  - `Alt + Mouse Wheel` → vertical zoom centered at cursor Y
  - `Middle Mouse Drag` → simultaneous 2D pan (horizontal time + vertical semitones)
  - `Ctrl + Right-Click` → zoom-to-fit all captured notes (or reset to 10 s live view if empty)
  - `Home` / `End` → jump to `0.0 s` / snap to live edge (`follow_live = true`); `Ctrl + =` / `Ctrl + -` → horizontal zoom in/out
- **Horizontal scrollbar & Live indicator:** Add a draggable horizontal scrollbar at the bottom of the timeline and a `Live` follow toggle button in the HUD so users can see their position in the full recording and snap back to live.
- **External freeze helper:** Add `NotefyUi::set_frozen(&mut self, frozen: bool, now_sec: f64)` so `p4c-transport-sync` can synchronize freeze/play state from DAW transport without changing `VisualizerSnapshot`.
- **Ctrl+wheel regression coverage:** drive real egui `MouseWheel` events (Ctrl, both directions) through the timeline widget, not just the pure zoom helper; horizontal zoom must not change vertical scale, the egui global UI zoom, or the persisted timeline parameter.

**Out of Scope:**
- Guitar tab / fretboard mapping (Iteration 2).
- Host transport sync (`p4c-transport-sync`), audio clip drag-and-drop (`p5`), MIDI export (`p5`), note click playback (`p6`).

## Capabilities

### New Capabilities
- `timeline-navigation`: Navigable, growing-width piano-roll timeline with horizontal/vertical scroll and zoom, FL Studio default keybinds, horizontal scrollbar, and live-follow toggle.

### Modified Capabilities
<!-- None: openspec/specs/ has no existing specs. -->

## Impact
- Modifies `crates/notefy-ui/` only (`lib.rs`, `timeline.rs`, `hud.rs`, `theme.rs`, `examples/preview.rs`).
- Keeps `NotefyUi::new()`, `NotefyUi::show()`, `NotefyUi::is_frozen()`, `VisualizerSnapshot`, and `UiActions` backward-compatible.
