# Tasks: p3 — Polyphonic UI HUD & Timeline

## 1. Extend VisualizerSnapshot & HUD

- [ ] 1.1 Add `pub active_notes: &'a [NoteInfo]` to `VisualizerSnapshot<'a>` in `crates/notefy-ui/src/lib.rs` and update `VisualizerSnapshot` literals in `crates/notefy-ui` tests and `crates/notefy-plugin/src/pipeline.rs` (`active_notes: &[]`).
- [ ] 1.2 Update `crates/notefy-ui/src/hud.rs` to render compact note pill badges for all `active_notes` when `active_notes.len() > 1`, keeping the `<= 1` layout unchanged.
- [ ] 1.3 Add unit/egui tests in `crates/notefy-ui/src/hud.rs` (or `lib.rs`) verifying `hud_renders_multiple_active_notes_without_panic` and `hud_single_note_fallback`.

## 2. Timeline Bounds & Preview

- [ ] 2.1 Update `max_event_end` in `crates/notefy-ui/src/timeline.rs` to scan all events and treat any `is_active == true` event as ending at `render_now`. Add unit test `max_event_end_handles_overlapping_active_and_closed_events`.
- [ ] 2.2 Add polyphonic chord demo toggle (`P` key) to `crates/notefy-ui/examples/preview.rs`.

## Manual Validation Checkpoint

- [ ] `[AGENT]` Run `cargo run -p notefy-ui --example preview -- --screenshot target/preview_poly.png` and `cargo test -p notefy-ui`.
- [ ] `[USER]` Run `cargo run -p notefy-ui --example preview`, press `P`, and confirm chord pills in the HUD and overlapping notes on the piano roll render cleanly.
- [ ] `[AGENT]` Run workspace checks:
  - `cargo fmt --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - `powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1`

## Definition of Done

- All task checkboxes above are ticked.
- All `AGENTS.md` Section 2 workspace checks pass on the branch.
- Report lists files changed and verification output.
