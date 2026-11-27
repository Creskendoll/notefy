# Tasks: clip-streaming-worker — Background Streaming Audio Clip Analyzer

## 1. Background Streaming Worker

- [ ] 1.1 In `crates/notefy-plugin/src/clip.rs`, add `PROGRESS_EMIT_CHUNKS = 16`, `ClipSource`, `ClipJobUpdate`, and `ClipAnalysisJob` (`spawn`, `name`, `try_recv`, `cancel`, `Drop`) implementing background decode + chunked analysis with `Arc<AtomicBool>` cancellation and `on_update` wakeup callback. Verify `cargo test -p notefy-plugin clip::tests` compiles and existing clip tests pass.
- [ ] 1.2 Add unit tests `streaming_job_emits_progress_and_finished_for_wav`, `streaming_job_emits_failed_on_corrupt_bytes`, and `streaming_job_cancel_stops_before_finished` in `crates/notefy-plugin/src/clip.rs`. Verify `cargo test -p notefy-plugin clip::tests` passes.

## Manual Validation Checkpoint

- [ ] `[AGENT]` Run all workspace checks:
  - `cargo fmt --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - `powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1`

## Definition of Done

- Every task checkbox above is ticked.
- All `AGENTS.md` Section 2 workspace checks pass on the branch.
- Final report lists files changed and verification output (end-to-end UI loading validation happens in Wave 3 `clip-progressive-ui`).
