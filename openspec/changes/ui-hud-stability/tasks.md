# Tasks: ui-hud-stability — Stop HUD Pitch/Tuning Bar Vertical Twitching

## 1. Constant-Geometry HUD Center Column

- [x] 1.1 In `crates/notefy-ui/src/hud.rs`, add `const PILLS_STRIP_HEIGHT: f32 = 22.0;`, unconditionally split `center_rect` at `split = (center_rect.top() + PILLS_STRIP_HEIGHT).min(center_rect.bottom())` so `bar_rect_area` never moves, and only assign `pills_rect` when `snapshot.active_notes.len() > 1`. Return `bar_rect` from `paint_tuning_bar` and record `tuning_bar: Rect` on `#[cfg(test)] HudButtonRects`. Verify `cargo test -p notefy-ui` compiles and existing HUD tests pass.
- [x] 1.2 Add unit tests `tuning_bar_and_conf_meter_do_not_shift_across_voice_counts` and `shrunken_hud_height_does_not_panic` in `crates/notefy-ui/src/hud.rs`. Verify `cargo test -p notefy-ui hud::tests` passes.

## Manual Validation Checkpoint

- [x] `[AGENT]` Run `cargo run -p notefy-ui --example preview -- --poly` (or capture screenshot with `--poly --screenshot`) and confirm the tuning bar stays rock-steady as upper notes enter and exit over the sustained bass.
- [ ] `[USER]` Play alternating single notes and chords in FL Studio / standalone with `Max Voices >= 4` and confirm the HUD cents tuning bar does not twitch vertically.
- [x] `[AGENT]` Run all workspace checks:
  - `cargo fmt --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - `powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1`

## Definition of Done

- Every task checkbox above is ticked.
- All `AGENTS.md` Section 2 workspace checks pass on the branch.
- Final report lists files changed, verification output, and remaining `[USER]` manual tests.
