# Spec Delta

## Purpose

Automates main-branch cross-platform CI builds (including macOS DAW plugins and standalone binaries for all platforms), manual commit-based GitHub Release packaging with native release notes, and manual semver version-bump pull requests.

## ADDED Requirements

### Requirement: Main-branch-only CI builds for macOS DAW and cross-platform standalone
The CI workflow MUST run Linux checks and Windows DAW plugin bundling on every push (ignoring doc-only paths), and MUST run macOS Apple Silicon (`macos-14`) DAW plugin bundling (VST3 + CLAP) and standalone binary builds for Windows, macOS (`macos-14`), and Linux ONLY when `github.ref == 'refs/heads/main'`.

#### Scenario: Push to a feature branch skips macOS DAW and standalone jobs
- **WHEN** a commit is pushed to a non-`main` branch touching Rust source files
- **THEN** the `check` (Linux) and `bundle-windows` jobs run, while `bundle-macos` and `standalone` jobs are skipped

#### Scenario: Push to main runs all platform builds and uploads artifacts
- **WHEN** a commit is pushed to `refs/heads/main` touching Rust source files
- **THEN** `bundle-macos` uploads `Notefy-macOS` containing `Notefy.vst3` and `Notefy.clap`, and `standalone` uploads `Notefy-Standalone-Windows` (`notefy.exe`), `Notefy-Standalone-macOS` (`notefy`), and `Notefy-Standalone-Linux` (`notefy`)

### Requirement: Manual commit-based GitHub Release workflow
The release workflow MUST accept `commit_sha` (required string) and `draft` (optional boolean, default `false`) via `workflow_dispatch`, read `[workspace.package].version` from `Cargo.toml` at `commit_sha`, build 6 platform archives (Windows/macOS-arm64/Linux × Plugins/Standalone), and publish a GitHub Release tagged `vX.Y.Z` with GitHub's native `--generate-notes` changelog.

#### Scenario: Valid commit hash produces 6 release archives and auto-generated changelog
- **WHEN** the release workflow is manually dispatched with a valid `commit_sha` whose `Cargo.toml` version is `0.2.0` and `draft = false`
- **THEN** the workflow creates tag `v0.2.0` targeting `commit_sha`, attaches all 6 archives (`Notefy-v0.2.0-{windows-x64,macos-arm64,linux-x64}-{plugins,standalone}.{zip,tar.gz}`), and generates release notes via `gh release create --generate-notes`

#### Scenario: Draft mode creates a draft GitHub Release
- **WHEN** the release workflow is manually dispatched with `draft = true`
- **THEN** `gh release create` passes `--draft` so the release and its 6 archives are created as an unpublished draft

#### Scenario: Existing tag or invalid commit fails before building
- **WHEN** the release workflow is dispatched with a `commit_sha` that does not exist or whose `vX.Y.Z` tag already exists on the repository
- **THEN** the `prepare` job fails with a non-zero exit code before starting any platform build jobs

### Requirement: Manual semver version-bump PR workflow
The version-bump workflow MUST accept a required `bump` choice (`patch`, `minor`, or `major`) via `workflow_dispatch`, increment `[workspace.package].version` in `Cargo.toml` according to SemVer 2.0.0, sync `Cargo.lock`, push branch `chore/bump-version-vX.Y.Z`, and open a pull request targeting `main`.

#### Scenario: Patch, minor, and major bumps compute exact next SemVer
- **WHEN** `Cargo.toml` has version `0.1.2` and the workflow is dispatched with `bump = patch`, `minor`, or `major`
- **THEN** the new version written to `Cargo.toml` and synced to `Cargo.lock` is `0.1.3`, `0.2.0`, or `1.0.0` respectively, and a PR titled `chore(release): bump version to X.Y.Z` is opened against `main`

#### Scenario: Duplicate version-bump branch fails cleanly
- **WHEN** a branch `chore/bump-version-vX.Y.Z` already exists on origin when the workflow runs
- **THEN** the workflow exits non-zero with a clear error message instead of force-pushing over an existing PR branch
