# Tasks: p1c-visualizer-ui

> Read `openspec/PLAN.md` and `openspec/CONTRACTS.md` first. Work in worktree/branch `p1c-visualizer-ui` from tag `checkpoint-0`. Do **not** edit `Cargo.toml`, `Cargo.lock`, or change public signatures in `lib.rs`.

## 1. Theme & Pure Geometry

- [ ] 1.1 `theme.rs`: palette + layout constants (`design.md`), `apply_theme(ctx)` (dark visuals, rounding, spacing).
- [ ] 1.2 `timeline.rs` pure functions `time_to_x`, `midi_to_y`, `visible_events`, `auto_frame`, `hit_test`, `cents_to_frac` (put `cents_to_frac` in `hud.rs`) with unit tests: `time_to_x_right_edge_is_now`, `midi_to_y_orientation_and_rows`, `visible_events_excludes_old_and_future`, `auto_frame_bass_to_treble_converges`, `auto_frame_min_span_24_and_clamped_a0_c8`, `hit_test_picks_correct_event`, `cents_to_frac_values`.

## 2. HUD & Timeline Rendering

- [ ] 2.1 `hud.rs`: note readout, Hz, cents, tuning bar with colour thresholds, level/confidence bar, Freeze/Clear/`#`/`b` buttons.
- [ ] 2.2 `timeline.rs` painter: gutter labels, semitone/octave grid, blocks (pitch-class colours, rounded, min width), active-note highlight to the playhead, labels when wide enough, tooltips, mouse-wheel scroll + double-click reset.
- [ ] 2.3 `lib.rs` bodies: `NotefyViewState` (freeze/frozen_now/view/manual), `NotefyUi::show` wiring HUD + timeline, one-frame `UiActions` flags, `is_frozen`.
- [ ] 2.4 Unit tests: `freeze_uses_frozen_now`, `unfreeze_resumes_live`, `actions_are_one_frame_pulses` (use `egui::Context::run` with synthetic `RawInput` and injected pointer clicks, or factor the state logic into pure functions), `show_survives_hostile_snapshots` (empty, NaN/inf, `end < start`, midi 0/127/200, `window_sec ≤ 0`, zero-size rect, 100 000 events within time budget).

## 3. Standalone Preview & Checkpoint 1C

- [ ] 3.1 `examples/preview.rs` as in `design.md` (scripted 16 s loop incl. A0 and C7, vibrato note, legato run, rest, key hooks `Space`/`L`/`E`, FPS in window title, honours `UiActions`).
- [ ] 3.2 `cargo fmt --check`, `cargo clippy -p notefy-ui --all-targets -- -D warnings`, `cargo test -p notefy-ui`.
- [ ] 3.3 `scripts/check-isolation.sh` still passes (no `nih_plug`, single egui).
- [ ] 3.4 **[AGENT, needs a display]** `cargo run -p notefy-ui --example preview --release`: verify smooth scrolling, Freeze/Clear/`#`/`b`, tooltips, wheel scroll + double-click, resizing down to 480×300, no panic on `E`. Attach a screenshot (or state "no display available" and leave it to the user).
- [ ] 3.5 **[USER]** Look at the preview at 100% and 200% scaling and judge readability/aesthetics; send tweak requests (colors, sizes) before p2 starts if desired.

## 4. Definition of Done

- [ ] 4.1 Only `crates/notefy-ui/**` changed. Final report per `PLAN.md` protocol item 5, listing any contract gap worked around locally.
