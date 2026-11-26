# Tasks: p3b-docs-and-packaging

> Read `openspec/PLAN.md`, `openspec/CONTRACTS.md` §1 and `p3b/design.md` first. Branch `p3b-docs-and-packaging` from tag `checkpoint-2`. Touch only `README.md`, `.github/workflows/ci.yml` (and optional `docs/`). No Rust/Cargo changes.

## 1. README

- [ ] 1.1 Write `README.md` per the structure in `design.md` (Iteration 1 scope + supported range/limitations, Iteration 2 roadmap, crate architecture, commands, standalone flags, bundling, license).
- [ ] 1.2 Document FL Studio install paths (Windows `C:\Program Files\Common Files\VST3`, macOS `/Library/Audio/Plug-Ins/VST3`, Linux `~/.vst3`), Plugin Manager scan steps, "insert it as a mixer effect", macOS quarantine note, CLAP/Reaper/Ableton notes. Mark unverifiable steps.
- [ ] 1.3 **[AGENT]** Execute every command in the README on Linux (`cargo test --workspace`, `gen_test_wav`, `analyze_wav`, `analyze_wav --notes`, `cargo xtask bundle notefy-plugin --release`, standalone `--help`) and fix any mismatch; list the verified commands in the final report.

## 2. CI

- [ ] 2.1 Write `.github/workflows/ci.yml` (matrix ubuntu/windows/macos; fmt, clippy, test, isolation (Linux), bundle, upload artifacts `Notefy-${{ runner.os }}`; rust-cache; Linux deps via `scripts/linux-deps.sh`).
- [ ] 2.2 Validate: YAML parses (`python3 -c "import yaml,sys; yaml.safe_load(open('.github/workflows/ci.yml'))"`), run `actionlint` if available, and run the same cargo commands locally on Linux.

## 3. Final Checkpoint

- [ ] 3.1 `cargo test --workspace` and `cargo xtask bundle notefy-plugin --release` still pass (no Rust changes were made).
- [ ] 3.2 **[USER]** Push to GitHub (create the remote; the repo currently has none), confirm the workflow is green on all three OSes, download `Notefy-Windows` (or macOS) and use it for the FL Studio test of p0/p2/p3a if not already done.

## 4. Definition of Done

- [ ] 4.1 Final report per `PLAN.md` protocol item 5 (files changed = README + workflow only).
