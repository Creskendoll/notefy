# Spec Delta

## Purpose
Defines cross-platform build, bundling, CI and FL Studio installation documentation requirements.

## ADDED Requirements

### Requirement: Cross-Platform Build and Install Documentation
`README.md` SHALL document every command for testing (`cargo test --workspace`), test-signal generation and WAV analysis, UI preview, standalone execution (with the verified Linux backend flags), `Notefy.vst3`/`Notefy.clap` bundling on Linux/Windows/macOS (native builds; cross-compiling is stated as unsupported), FL Studio plugin installation and scanning, other-DAW notes, supported range and limitations, license, and Iteration 1 vs. Iteration 2 scope.

#### Scenario: Developer builds and installs Notefy from README
- **WHEN** following the `README.md` instructions on a clean Linux machine (commands executed verbatim)
- **THEN** every documented command succeeds and every referenced crate, example name, flag and output path (`target/bundled/Notefy.vst3`) exists

#### Scenario: Unverifiable claims are marked
- **WHEN** a step cannot be verified in the Linux environment (FL Studio menus, macOS quarantine)
- **THEN** the README labels it as unverified / version-dependent instead of stating it as fact

### Requirement: CI Builds Tested Bundles on All Platforms
`.github/workflows/ci.yml` SHALL, on push and pull request, run on Linux, Windows and macOS: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo xtask bundle notefy-plugin --release`, and upload `target/bundled` as an artifact per OS; the Linux job SHALL also run `scripts/check-isolation.sh`.

#### Scenario: Artifact for the FL Studio machine
- **WHEN** CI succeeds on the Windows job
- **THEN** an artifact named `Notefy-Windows` containing `Notefy.vst3` (and `Notefy.clap`) is downloadable for manual FL Studio testing

#### Scenario: Workflow is syntactically valid
- **WHEN** the workflow file is parsed locally
- **THEN** it is valid YAML, every `run:` command exists in the repo, and Linux system packages come from `scripts/linux-deps.sh`
