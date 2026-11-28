# Proposal: cleanup-ui — notefy-ui file split, dead fields & test consolidation

## Dependencies & Scope

- **Depends on:** nothing technically; run after `cleanup-dsp` (no shared files). Must land **before** `cleanup-plugin`.
- **Owned files:** `crates/notefy-ui/src/{lib.rs, timeline.rs, hud.rs}`, `crates/notefy-ui/examples/preview.rs`, plus the **two-line** snapshot-literal edit and the `window_sec` removal in `crates/notefy-plugin/src/pipeline.rs` that the field removal forces.
- **Out of scope:** visual/layout changes; decomposing `timeline::show()` (see below); changing `MenuRects`.

## Why

- `timeline.rs` is 2,524 L: lines 1–940 are pure geometry/zoom/hit-test helpers, 941–1606 is the 665-line egui `show()`, 1608–2524 is tests. `lib.rs` is 1,862 L, of which ~1,420 are tests. Target is ~1,000 L per file, soft.
- `VisualizerSnapshot::{sample_rate, window_sec}` are never read by the UI (only set, and asserted by a test that checks `window_sec` does **not** change the zoom). `NotefyUi::set_auto_focus` has no caller; `last_render_now` is a `#[cfg(test)]` field that is only written.
- `horizontal_zoom_center` is `apply_horizontal_zoom` with a fixed cursor of `0.5`; the bodies are otherwise identical.

## What Changes

1. **Split `timeline.rs` by job** (2018-style module, so `timeline::` paths stay valid):
   - `timeline/viewport.rs`: everything pure — spans, clamps, zoom/pan, auto-frame, ruler, scrollbar thumb, off-screen summary, hit-test, `visible_events`. ~900 L.
   - `timeline.rs`: painting, `show()`, `paint_*` helpers, re-exports (`pub(crate) use viewport::*` or an explicit list). ~700 L. **`show()` stays one function**; its decomposition is out of scope.
   - `timeline/tests.rs`: the existing tests (916 L).
2. **`lib.rs`:** remove `VisualizerSnapshot::{sample_rate, window_sec}` (update all struct literals: `lib.rs`, `hud.rs` and `timeline` tests, `examples/preview.rs`, and `notefy-plugin/src/pipeline.rs::snapshot()` together with its now-dead `window_sec` field, `window_sec()`/`set_window_sec()` and the test that exercises them); delete `set_auto_focus` and `last_render_now`; move tests to `src/tests.rs` (`#[cfg(test)] mod tests;`).
3. **Test helpers:** `lib.rs` already has `run_frame*` helpers. Make them `pub(crate)` in `src/tests.rs` and reuse them from `hud.rs` and `timeline/tests.rs` instead of each building its own `egui::Context` + `RawInput`. No new harness module.
4. `horizontal_zoom_center` delegates to `apply_horizontal_zoom`.
5. Delete `active_row_colors_use_seek_bar_accent` (asserts a constant equals the same constant expression).

## Dropped from the first draft (and why)

- **`ruler_label` "minute rollover" fix:** unreachable. Ticks are `ceil(start/step)*step + k*step` with integer steps ≥ 1, so `t` is always integer-valued when `step >= 1`; `59.9` never occurs.
- **`auto_frame` taking `vis`, stack arrays in `compute_offscreen`, no `vec![Pos2;3]`:** UI thread, tiny inputs (`Vec::new()` doesn't allocate when empty; `visible_events` is a binary search plus one bounded scan). Changes the `OffscreenSummary` type and every test that asserts on it for no measurable gain.
- **`show()` decomposition into 7 helpers:** a large, untested egui refactor; the file-size goal is met without it.
- **Gating `MenuRects`, redundant scrollbar-corner fill, "duplicate" badge blocks:** nitpicks, no unverified claims kept.

## Impact

- Public struct change: `VisualizerSnapshot` loses 2 fields (workspace-internal only).
- No visual change.
