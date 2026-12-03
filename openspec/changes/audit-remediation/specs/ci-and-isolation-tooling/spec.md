# Spec Delta

## Purpose

Defines PR-gated CI checks, Windows workspace test and crate-isolation coverage, workflow timeouts, and fail-closed isolation verification in `.github/workflows/` and `scripts/`.

## ADDED Requirements

### Requirement: CI runs on pull_request events and executes full Windows workspace tests
`.github/workflows/ci.yml` SHALL trigger on both `push` and `pull_request` events (with the same `paths-ignore` filter for `docs/**`, `openspec/**`, `**/*.md`). The Windows CI job (`bundle-windows`) SHALL run `cargo test --workspace` (not only `-p notefy-plugin`) and `powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1`.

#### Scenario: Pull request triggers Linux check and Windows test/bundle jobs
- **WHEN** a pull request modifies any `.rs` or `Cargo.toml` file
- **THEN** both `check` (Linux) and `bundle-windows` (Windows) jobs run and execute full workspace tests and crate isolation checks

#### Scenario: Docs-only PR skips heavy CI jobs
- **WHEN** a pull request modifies only files under `openspec/**`, `docs/**`, or `**/*.md`
- **THEN** `ci.yml` skips execution via `paths-ignore`

### Requirement: Manual version-bump workflow enforces an explicit timeout
`.github/workflows/version-bump.yml` SHALL set `timeout-minutes: 10` on its `bump` job so hung `cargo update` or network operations cannot run for the 6-hour GitHub Actions default.

#### Scenario: Version-bump job declares bounded timeout
- **WHEN** `.github/workflows/version-bump.yml` is inspected
- **THEN** `jobs.bump.timeout-minutes` is set to `10`

### Requirement: Crate isolation script fails closed when cargo tree fails
`scripts/check-isolation.sh` SHALL capture `cargo tree -p notefy-dsp`, `cargo tree -p notefy-ui`, and `cargo tree` output into shell variables before piping to `grep`, so any `cargo tree` failure terminates the script with a non-zero exit code under `set -euo pipefail` instead of silently passing forbidden-dependency checks.

#### Scenario: Broken Cargo metadata causes check-isolation.sh to fail non-zero
- **WHEN** `cargo tree -p notefy-dsp` exits non-zero
- **THEN** `scripts/check-isolation.sh` exits non-zero immediately and does not print `crate isolation OK`
