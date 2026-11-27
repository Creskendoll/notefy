# Design: P7A — HUD Menus, Confidence Meter Relocation, Hover Cleanup & Playlist Seek Bar UI

## Context
See `proposal.md` for user-reported issues. `crates/notefy-ui` must stay free of `nih_plug` (`openspec/CONTRACTS.md` §1) and must keep `notefy-plugin` compiling cleanly on this parallel branch before `p7c` merges `p7a` and `p7b`.

## Goals / Non-Goals
**Goals:**
- Pin exact `notefy-ui` public surface additions (`UiActions::seek_to_sec`, `NotefyUi::set_show_confidence_meter`).
- Pin exact layout geometry for the top `File` menu bar, optional confidence bar under the tuning bar, and FL Studio-style top seek bar / time ruler.
- Pin left-anchored playback viewport auto-scroll rules so recording from `0.0 s` matches opened audio files.

**Non-Goals:**
- Changing `VisualizerSnapshot` struct fields (avoids breaking `notefy-plugin` on parallel branches).
- Implementing punch-in truncation or plugin transport anchoring (owned by `p7b` and `p7c`).

## Decisions

### 1. Public API Surface (`crates/notefy-ui/src/lib.rs`)
- `UiActions`:
  - Add `pub seek_to_sec: Option<f64>` (default `None`). Emitted on the frame(s) the user clicks or drags the seek bar.
- `NotefyUi`:
  - Add `pub fn set_show_confidence_meter(&mut self, show: bool)` (default `false` in `NotefyUi::new()`).
  - Add `pub fn show_confidence_meter(&self) -> bool`.
  - Keep `pub fn is_frozen(&self) -> bool` (always returns `false`), `pub fn set_frozen(&mut self, _frozen: bool, _now_sec: f64)` (no-op), and `pub fn set_follow_live(&mut self, follow: bool)` (maps to internal `follow_playhead`) as temporary compatibility shims so `notefy-plugin` compiles on this branch; `p7c` removes `set_frozen` after removing its call in `editor.rs`.

### 2. Traditional Top Menu Bar (`crates/notefy-ui/src/lib.rs`, `hud.rs`, `theme.rs`)
- Add `pub const MENU_BAR_HEIGHT: f32 = 24.0;` in `theme.rs`.
- Render a full-width top strip (`PANEL_BG` fill + 1 px `GRID` bottom separator) at the top of `NotefyUi::show` using `egui::menu::bar(ui, |ui| { ... })`:
  - `ui.menu_button("File", |ui| { ... })`:
    - `if ui.button("Open Audio...").clicked() { actions.open_audio = true; ui.close_menu(); }`
    - `if ui.add_enabled(!snapshot.events.is_empty(), egui::Button::new("Export MIDI...")).clicked() { actions.export_midi = true; ui.close_menu(); }`
- Remove `Open`, `MIDI`, `Freeze`, and `Live` buttons from `hud::draw_right_controls`. The right-hand HUD controls now contain only `Clear` (`48 x 26 px`) and `#`/`b` (`28 x 26 px`), shrinking `controls_w` from `268.0` to `96.0` px and giving the center pitch bar generous width even at `480 px`.

### 3. Opt-In Confidence Meter Under Note Pitch Bar (`crates/notefy-ui/src/hud.rs`)
- Remove `paint_signal_meters` from `draw_right_controls`.
- In `paint_tuning_bar(painter, center_rect, snapshot, show_confidence_meter)`:
  - When `show_confidence_meter == false` (default): center the tuning bar vertically in `center_rect` with `-50c / 0 / +50c` labels below.
  - When `show_confidence_meter == true`: shift the tuning bar slightly up (`rect.top() + 18.0`), render the `-50c / 0 / +50c` labels below it, and render a compact confidence bar (`height = 6.0 px`, `BG` track, `ACCENT` fill, `"CONF"` left / `"{pct:.0}%"` right in `10.0 pt` monospace) directly beneath the scale labels within `center_rect`.

### 4. FL Studio Playlist-Style Seek Bar & Playhead (`crates/notefy-ui/src/timeline.rs`, `theme.rs`)
- Add `pub const RULER_HEIGHT: f32 = 22.0;` in `theme.rs`.
- Layout in `timeline::show`:
  1. Top strip (`RULER_HEIGHT`): left `GUTTER_WIDTH` is a blank `PANEL_BG` corner cap; right `ruler_rect` (same X range as `canvas_rect`) is allocated with `Sense::click_and_drag()`.
  2. Middle (`canvas_h = avail.y - RULER_HEIGHT - scrollbar_h`): pitch gutter + piano-roll canvas.
  3. Bottom (`scrollbar_h`): horizontal scrollbar.
- Ruler ticks & labels:
  - Choose clean tick interval from `[0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0]` so adjacent labels stay at least `55.0 px` apart.
  - Format labels as `m:ss` (or `m:ss.d` when step `< 1.0`).
- Seek interaction:
  - Pure helper `pub(crate) fn x_to_time(x: f32, view_start_sec: f64, view_span_sec: f32, rect: Rect) -> f64` mapping `rect.left() -> view_start_sec`, `rect.right() -> view_start_sec + view_span_sec`, clamped `>= 0.0`, NaN-safe.
  - If `ruler_resp.clicked_by(PointerButton::Primary)` or `ruler_resp.dragged_by(PointerButton::Primary)`: read pointer `pos.x`, compute `t = x_to_time(pos.x, view_start_sec, span, ruler_rect)`, set `seek_to_sec = Some(t)`, and set `state.follow_playhead = true`.
- Playhead rendering:
  - Draw downward-pointing triangle handle (width `10 px`, height `8 px`, `theme::ACCENT`) in `ruler_rect` at `px = time_to_x(playhead_sec, view_end_sec, span, ruler_rect)` whenever `playhead_sec` is within `[view_start_sec, view_end_sec]`.
  - Draw the vertical `2.0 px` `theme::ACCENT` playhead line through `canvas_rect` at `px` (only when within `[canvas_rect.left(), canvas_rect.right()]`), replacing the old hardcoded `canvas_rect.right() - 1.0` line.
- Left-anchored auto-follow viewport:
  - `NotefyViewState` initializes `view_start_sec = 0.0`, `view_span_sec = DEFAULT_WINDOW_SEC (10.0)`, `follow_playhead = true`.
  - Whenever `state.follow_playhead` is `true`:
    - If `playhead_sec > state.view_start_sec + span as f64`: set `state.view_start_sec = (playhead_sec - span as f64).max(0.0)`.
    - If `playhead_sec < state.view_start_sec`: set `state.view_start_sec = playhead_sec.max(0.0)`.
    - Otherwise (e.g., `playhead_sec` in `[0.0, 10.0]` when `view_start_sec == 0.0`), keep `view_start_sec` stationary so notes paint left-to-right from the left edge!
  - Manual horizontal pan/zoom sets `state.follow_playhead = false`; pressing `End` or clicking the seek bar re-enables `state.follow_playhead = true`.

### 5. No Fixed Finite Window & Hover Cleanup (`crates/notefy-ui/src/timeline.rs`)
- Remove the `snapshot.window_sec` sync block (`last_param_window_sec` is no longer used to override `view_span_sec`).
- Compute dynamic max zoom span as `max_span = total_duration_sec.max(theme::MAX_WINDOW_SEC as f64) as f32` so recordings of arbitrary length can be zoomed out completely.
- In the hover tooltip (`Id::new("notefy_note_tooltip")`), remove the `rel_start -> rel_end (dur_ms)` label and its dead calculations; keep only `ui.strong(label)` and `ui.label(format!("Cents: {cents:+.1} c | Conf: {conf_pct:.0}%"))`.

## Risks / Trade-offs
- [Existing `notefy-ui` unit tests assert `Freeze` and `Live` button rects and `window_sec` sync] → Update those tests in `crates/notefy-ui/src/{lib.rs,timeline.rs}` to cover the `File` menu, opt-in confidence meter, seek bar click/drag, left-anchored viewport, and tooltip cleanup.
- [`NotefyUi::set_frozen` still called by `notefy-plugin/src/editor.rs` until `p7c`] → Keep no-op shim in `p7a`; remove in `p7c`.
