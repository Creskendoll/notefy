# Design: P7B — Settings Cleanup, Transport-First Default & History Punch-In Helper

## Context
See `proposal.md` for motivation. This change owns `crates/notefy-dsp/src/history.rs` and `crates/notefy-plugin/src/{params.rs,settings.rs}` (plus test helper call sites in `crates/notefy-plugin/src/lib.rs`), staying 100% disjoint from `p7a-hud-menus-and-seekbar-ui` (`crates/notefy-ui/**`).

## Goals / Non-Goals
**Goals:**
- Provide a pure, chronological `NoteHistory::truncate_from(time_sec: f64)` helper for `p7c` seek-bar punch-in recording.
- Clean up `NotefyParams` and `settings.rs` to match the updated UX: remove `timeline_window_sec`, add `show_confidence_meter` (default `false`), default `sync_transport` to `true`, and keep `accidental_style` with a helpful hover tooltip.

**Non-Goals:**
- Wiring `show_confidence_meter` into `NotefyUi` or wiring `truncate_from` into `UiPipeline` (done in `p7c`).

## Decisions

### 1. `NoteHistory::truncate_from` (`crates/notefy-dsp/src/history.rs`)
```rust
/// Truncate history at `time_sec` for punch-in recording: drops events with
/// `start_sec >= time_sec` and trims any event spanning `time_sec` to end at `time_sec`.
/// Non-finite `time_sec` is a no-op; negative values clamp to `0.0`.
pub fn truncate_from(&mut self, time_sec: f64)
```
- Implementation:
  1. If `!time_sec.is_finite()`, return immediately.
  2. `let t = time_sec.max(0.0);`
  3. While `self.events.back().is_some_and(|ev| ev.start_sec >= t)`: `self.events.pop_back();`
  4. If `let Some(last) = self.events.back_mut()`: if `last.is_active || last.end_sec > t`, set `last.end_sec = t.max(last.start_sec)` and `last.is_active = false`.
- Because `NoteHistory` is strictly chronological by `start_sec`, popping from the back is `O(k)` where `k` is the number of truncated tail events, preserves strict ordering, and leaves zero active events so a fresh punch-in note can begin cleanly at `t`.

### 2. `NotefyParams` Changes (`crates/notefy-plugin/src/params.rs`)
- Final 7 host parameters (count remains 7; `window_sec` replaced by `show_confidence`):
  1. `#[id = "noise_gate"] noise_gate_db: FloatParam` (default `-50.0`, `-80.0..=-20.0`)
  2. `#[id = "min_confidence"] min_confidence: FloatParam` (default `0.60`, `0.30..=0.95`)
  3. `#[id = "a4_hz"] a4_hz: FloatParam` (default `440.0`, `415.0..=466.0`)
  4. `#[id = "min_note_ms"] min_note_ms: FloatParam` (default `40.0`, `10.0..=200.0`)
  5. `#[id = "accidental"] accidental_style: EnumParam<AccidentalStyleParam>` (default `Sharps`)
  6. `#[id = "sync_transport"] sync_transport: BoolParam` (default **`true`**, name `"Sync Transport"`)
  7. `#[id = "show_confidence"] show_confidence_meter: BoolParam` (default **`false`**, name `"Show Confidence Meter"`)
- Test helpers:
  - Replace `with_sync_transport` with `with_sync_transport_disabled(mut self) -> Self` (or `with_sync_transport(mut self, enabled: bool) -> Self`) so existing `lib.rs` tests testing both transport-synced and free-running behavior remain explicit and clear.
  - Remove the `timeline_window_sec` argument from `NotefyParams::new` and `with_test_values` (updating the two test call sites in `crates/notefy-plugin/src/lib.rs`).

### 3. Settings Panel (`crates/notefy-plugin/src/settings.rs`)
- Remove `pub fn window_sec(params: &NotefyParams) -> f32` and remove the `pipeline.set_window_sec(...)` call from `sync_pipeline`.
- Remove the `"Timeline Window"` row from `settings::show`.
- Add `"Show Confidence Meter"` checkbox row bound to `&params.show_confidence_meter` via `setter.begin_set_parameter` / `set_parameter` / `end_set_parameter`.
- On `"Accidentals"`, add `.on_hover_text("Display sharp (C#) or flat (Db) note names")` to both label and slider.
- Keep `"Sync Transport"` checkbox row (now checked by default) with label `"Follow host playback"`.

## Risks / Trade-offs
- [Changing `sync_transport` default to `true` affects existing unit tests in `crates/notefy-plugin/src/lib.rs`] → Update `process_channels_sync_disabled_captures_while_paused` and `process_block_10s_passthrough_and_rt_safe` in `lib.rs` to explicitly opt out via `with_sync_transport(false)` when testing non-synced behavior.
- [Removing `window_sec` from `NotefyParams` breaks old dev `.flp` snapshots saved during Iteration 1] → Acceptable before v1.0 release; DAW hosts ignore unknown saved param IDs gracefully.
