# Tasks: cleanup-ui

## 1. Split and move

- [x] 1.1 Record `cargo test -p notefy-ui -- --list` (before). Split `crates/notefy-ui/src/timeline.rs` into `timeline.rs` + `timeline/viewport.rs` per design Decision 1, move its tests to `timeline/tests.rs`. `show()` is moved untouched. Verify `cargo test -p notefy-ui`.
- [x] 1.2 Move `lib.rs` tests to `src/tests.rs`; make the `run_frame*` helpers `pub(crate)`; switch `hud.rs` and `timeline/tests.rs` to them. Verify `cargo test -p notefy-ui`.
- [x] 1.3 `horizontal_zoom_center` delegates to `apply_horizontal_zoom(state, factor, 0.5, render_now, max_event_end_sec)`.

## 2. Dead fields

- [x] 2.1 Remove `VisualizerSnapshot::{sample_rate, window_sec}` following design Decision 3, including the `notefy-plugin/src/pipeline.rs` edits and `examples/preview.rs`. Verify `cargo check --workspace --all-targets`.
- [x] 2.2 Delete `NotefyUi::set_auto_focus` and `last_render_now` (grep tests and `preview.rs` first).

## 3. Tests

- [x] 3.1 Delete `active_row_colors_use_seek_bar_accent`.
- [x] 3.2 Add the gap tests from design Decision 4 that are still missing after listing.

## 4. Verification

- [x] 4.1 `[AGENT]` `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1`. Push so Linux CI runs too.
- [x] 4.2 `[AGENT]` `timeline.rs`, `timeline/viewport.rs`, `lib.rs` are under ~1,000 lines (`src/tests.rs` may exceed; soft target).
- [ ] 4.3 `[USER]` Standalone smoke test: zoom, pan, scrollbar drag, off-screen badges, note click audition, Auto-Focus toggle.

## Definition of Done

All boxes ticked, 4.1 green on Windows and Linux CI, final report lists files changed, test names removed/added, and the remaining `[USER]` test.
