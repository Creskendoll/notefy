# Proposal

## Why

Notefy is functionally complete for its first public release, but lacks a dedicated DAW-free standalone experience (currently exposing DAW transport controls and live capture), macOS DAW builds, automated release/versioning workflows, and up-to-date documentation with current screenshots. Preparing these release capabilities now enables distributing cross-platform VST3/CLAP plugins and standalone binaries from any verified commit with minimal manual effort.

## What Changes

- **MIDI file import (`.mid` / `.midi`) — restore from `origin/Creskendoll/ux-midi-fix` (PRs #69–#72)**: Bring back the previously implemented SMF Format 0/1 parser in `notefy-dsp` (PR #70), `Open MIDI...` menu item in `notefy-ui` (PR #69), isolated synth auditioning (PR #71), and MIDI dialog/drag-and-drop loading in `notefy-plugin` (PR #72) onto `main` so both DAW plugin and standalone modes can open and drop `.mid`/`.midi` files.
- **Standalone mode**: Detect `PluginApi::Standalone` at runtime, disable live audio input capture (file open/drag-drop and note auditioning only), and hide DAW/recording-specific UI controls (`Follow Host` in the top bar and `Silence Auto-Stop` in Settings).
- **CI updates (main-branch gated)**: Extend `.github/workflows/ci.yml` so pushes to `main` additionally build the macOS Apple Silicon (`aarch64-apple-darwin`) DAW plugins (VST3 + CLAP) and standalone binaries for Windows, macOS, and Linux. Feature branches keep the fast Linux check + Windows bundle CI.
- **Manual GitHub Release workflow**: Add `.github/workflows/release.yml` (`workflow_dispatch`) taking a `commit_sha` and optional `draft` flag, reading the workspace version from `Cargo.toml` at that commit, building 6 separate archives (Windows/macOS/Linux × Plugins/Standalone), and creating a GitHub Release tagged `vX.Y.Z` with GitHub's native `--generate-notes` changelog.
- **Manual version-bump PR workflow**: Add `.github/workflows/version-bump.yml` (`workflow_dispatch`) taking `patch` | `minor` | `major`, bumping `[workspace.package].version` in `Cargo.toml` (and syncing `Cargo.lock`), and opening a pull request against `main`.
- **Documentation & screenshots**: Update `README.md`, `AGENTS.md`, and `openspec/config.yaml` to reflect macOS support, standalone mode, MIDI import, custom tab instruments, and release workflows, and regenerate screenshots in `docs/` showcasing current capabilities.

## Capabilities

### New Capabilities
- `midi-file-import`: Parse SMF Format 0/1 `.mid`/`.midi` files into `NoteEvent`s and load them via File menu or drag-and-drop with synth auditioning.
- `standalone-mode`: Run Notefy without a DAW with live capture disabled and DAW/recording-specific controls (`Follow Host`, `Silence Auto-Stop`) hidden.
- `release-automation`: Main-branch-only macOS DAW and cross-platform standalone CI builds, manual commit-based GitHub Release packaging with native changelog generation, and manual semver bump PR creation.
- `release-documentation`: Up-to-date user/maintainer documentation and regenerated screenshots showcasing monophonic, polyphonic, Guitar Tab, and standalone workflows.

### Modified Capabilities
<!-- No existing specs under openspec/specs/ -->

## Impact

### Parallel Work Packages & File Ownership

| Package | Wave | Depends On | Owned Crates / Files |
| :--- | :--- | :--- | :--- |
| **P1: MIDI Parser** | Wave 1 | None | `crates/notefy-dsp/src/midi.rs`, `crates/notefy-dsp/tests/midi.rs` |
| **P2: UI Standalone Mode** | Wave 1 | None | `crates/notefy-ui/src/lib.rs`, `crates/notefy-ui/src/tests.rs`, `crates/notefy-ui/examples/preview.rs` |
| **P3: CI Main-Branch Builds** | Wave 1 | None | `.github/workflows/ci.yml` |
| **P4: Manual Release Workflow** | Wave 1 | None | `.github/workflows/release.yml` |
| **P5: Version Bump PR Workflow** | Wave 1 | None | `.github/workflows/version-bump.yml` |
| **P6: Plugin Standalone & MIDI Import** | Wave 2 | P1, P2 | `crates/notefy-plugin/src/lib.rs`, `crates/notefy-plugin/src/pipeline.rs`, `crates/notefy-plugin/src/editor.rs`, `crates/notefy-plugin/src/settings.rs`, `crates/notefy-plugin/src/clip.rs`, `crates/notefy-plugin/src/audition.rs`, `crates/notefy-plugin/src/main.rs` |
| **P7: Docs & Screenshots** | Wave 3 | P2, P6 | `README.md`, `docs/*.png`, `AGENTS.md`, `openspec/config.yaml` |

### Dependencies

- **No new external crates** are added to any `Cargo.toml` (`notefy-dsp` remains `std` + `realfft` only; SMF parsing uses pure `std`).
- **GitHub Actions**: Uses standard GitHub-hosted runners (`ubuntu-latest`, `windows-latest`, `macos-14`) and built-in `gh` CLI + `GITHUB_TOKEN`. Repository setting *Allow GitHub Actions to create and approve pull requests* must be enabled for P5.
- **Crate isolation & RT-safety invariants** remain unchanged: `notefy-plugin`'s `process()` performs only an atomic load (`is_standalone()`) with zero allocations or locks.

### Out of Scope

- Live audio recording / microphone input in standalone mode (explicitly deferred; standalone is file open/drag-drop + audition only).
- In-app audio device picker UI for standalone.
- macOS Intel (`x86_64-apple-darwin`) or Universal (`lipo`) builds, Apple Developer code signing, and notarization (Apple Silicon `aarch64-apple-darwin` unsigned/ad-hoc only).
- Audio Unit (AU) plugin format (not supported by `nih-plug`; VST3 and CLAP only).
- OS installers (`.msi`, `.dmg`, `.deb`, `.AppImage`) — release artifacts are `.zip` / `.tar.gz` archives.
- SMPTE timecode-based MIDI files (only ticks-per-quarter-note PPQN division is supported).
