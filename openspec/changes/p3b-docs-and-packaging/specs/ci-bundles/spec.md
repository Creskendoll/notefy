# Spec Delta

## Purpose
Defines the GitHub Actions CI workflow producing verified VST3 and CLAP bundles across Linux, Windows, and macOS.

## ADDED Requirements

### Requirement: CI Builds Tested Bundles on All Platforms
`.github/workflows/ci.yml` SHALL, on push and pull request, run on Linux, Windows and macOS: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo xtask bundle notefy-plugin --release`, and upload `target/bundled` as an artifact per OS; the Linux job SHALL also run `scripts/check-isolation.sh`.

#### Scenario: Artifact for the FL Studio machine
- **WHEN** CI succeeds on the Windows job
- **THEN** an artifact named `Notefy-Windows` containing `Notefy.vst3` (and `Notefy.clap`) is downloadable for manual FL Studio testing

#### Scenario: Workflow is syntactically valid
- **WHEN** the workflow file is parsed locally
- **THEN** it is valid YAML, every `run:` command exists in the repo, and Linux system packages come from `scripts/linux-deps.sh`
