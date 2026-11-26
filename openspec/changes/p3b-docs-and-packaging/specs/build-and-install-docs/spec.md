# Spec Delta

## Purpose
Defines cross-platform build, bundling, and FL Studio installation documentation requirements in `README.md`.

## ADDED Requirements

### Requirement: Cross-Platform Build and Install Documentation
`README.md` SHALL document every command for testing (`cargo test --workspace`), test-signal generation and WAV analysis, UI preview, standalone execution (with verified platform backend flags), `Notefy.vst3`/`Notefy.clap` bundling on Windows (primary) and Linux/macOS (native builds; cross-compiling stated as unsupported), FL Studio installation and scanning, other-DAW notes, supported range and limitations, license, and Iteration 1 vs. 2 scope.

#### Scenario: Developer builds and installs Notefy from README
- **WHEN** following the `README.md` instructions on a clean Windows machine (commands executed verbatim)
- **THEN** every documented command succeeds and every referenced crate, example name, flag and output path (`target/bundled/Notefy.vst3`) exists

#### Scenario: Unverifiable claims are marked
- **WHEN** a step cannot be verified in the Windows environment (FL Studio menus, macOS quarantine)
- **THEN** the README labels it as unverified / version-dependent instead of stating it as fact
