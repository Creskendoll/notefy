# Tasks: p5 — Documentation & README Update

## 1. Update README & Project Docs

- [ ] 1.1 Update `README.md` intro, Features & Controls (`Max Voices`), CLI examples (`--chord`, `--max-voices`), UI Preview (`P` shortcut and `--poly` flag), Architecture (`PitchFrame`, `multi_f0`), and Scope & Limitations.
- [ ] 1.2 Optionally refresh `docs/preview.png` via `cargo run -p notefy-ui --example preview -- --poly --screenshot docs/preview.png` so the screenshot reflects the latest UI.
- [ ] 1.3 Update `AGENTS.md` and `openspec/config.yaml` scope/context lines to reflect polyphonic support (`max_voices: 1..=8`) while keeping guitar tabs out of scope.

## Manual Validation Checkpoint

- [ ] `[AGENT]` Verify every CLI command documented in `README.md` runs cleanly against the implemented workspace (`gen_test_wav --chord`, `analyze_wav --max-voices`, `preview -- --screenshot`).
- [ ] `[AGENT]` Run workspace checks:
  - `cargo fmt --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - `powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1`

## Definition of Done

- All task checkboxes above are ticked.
- All `AGENTS.md` Section 2 workspace checks pass on the branch.
- Report lists files changed and verification output.
