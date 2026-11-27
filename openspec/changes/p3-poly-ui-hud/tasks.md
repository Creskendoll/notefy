# Tasks: p3 — Polyphonic UI HUD & Timeline

## 1. Extend VisualizerSnapshot & HUD

- [x] 1.1 Add `pub active_notes: &'a [NoteInfo]` to `VisualizerSnapshot<'a>` in `crates/notefy-ui/src/lib.rs` and update all `VisualizerSnapshot` struct literals in `crates/notefy-ui/src/lib.rs` tests, `crates/notefy-ui/examples/preview.rs`, and `crates/notefy-plugin/src/pipeline.rs` (`active_notes: &[]`).
- [x] 1.2 Update `crates/notefy-ui/src/hud.rs` to resolve primary note via `active_note.or_else(|| active_notes.first().copied())` in both `paint_note_readout` and `paint_tuning_bar`, and paint compact rounded note pill badges (using `egui::Painter` and `theme::ACTIVE_NOTE` border) in the top 22 px strip of `center_rect` when `active_notes.len() > 1`, keeping the `<= 1` layout unchanged.
- [x] 1.3 Add unit/egui tests in `crates/notefy-ui/src/hud.rs` (or `lib.rs`) verifying `hud_renders_multiple_active_notes_without_panic` and `hud_single_note_fallback`.

## 2. Timeline Bounds & Preview

- [x] 2.1 Update `max_event_end` and `visible_events` in `crates/notefy-ui/src/timeline.rs` to handle overlapping concurrent active/long notes. Add unit tests `max_event_end_handles_overlapping_active_and_closed_events` and `visible_events_keeps_long_polyphonic_note_spanning_window`.
- [x] 2.2 Add polyphonic chord demo toggle (`P` key and `--poly` CLI flag) to `crates/notefy-ui/examples/preview.rs`.

## Manual Validation Checkpoint

- [x] `[AGENT]` Run `cargo run -p notefy-ui --example preview -- --poly --screenshot target/preview_poly.png` and `cargo test -p notefy-ui`.
- [ ] `[USER]` Run `cargo run -p notefy-ui --example preview`, press `P`, and confirm chord pills in the HUD and overlapping notes on the piano roll render cleanly.
- [x] `[AGENT]` Run workspace checks:
  - `cargo fmt --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - `powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1`

## Definition of Done

- All task checkboxes above are ticked.
- All `AGENTS.md` Section 2 workspace checks pass on the branch.
- Report lists files changed and verification output.
