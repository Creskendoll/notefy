# Spec Delta

## Purpose

Keeps repository documentation and visual screenshots synchronized with Notefy's release capabilities across Windows, macOS (Apple Silicon), and Linux for both DAW plugins and standalone use.

## ADDED Requirements

### Requirement: Up-to-date README covering all release features and platforms
`README.md` MUST document all release capabilities (monophonic/polyphonic 1–8 voices, Guitar Tab with custom tunings, audio and MIDI import, MIDI export/copy, click-to-audition, standalone mode without live recording), install paths for Windows, macOS Apple Silicon, and Linux, and maintainer release/version-bump workflows, with 0 stale "Iteration 1" or "macOS: not supported yet" statements.

#### Scenario: README documents all three platforms and both distribution modes
- **WHEN** `README.md` is inspected for platform and workflow documentation
- **THEN** it lists install paths for Windows, macOS (`~/Library/Audio/Plug-Ins/VST3/` and `~/Library/Audio/Plug-Ins/CLAP/`), and Linux, explains standalone mode without live recording, and documents the manual version-bump and release GitHub Actions workflows

#### Scenario: Stale unsupported-macOS text is removed from project docs
- **WHEN** `README.md`, `AGENTS.md`, and `openspec/config.yaml` are checked
- **THEN** none state that macOS is unsupported or refer to "Iteration 1" as the current scope

### Requirement: Regenerated screenshots showcasing current UI capabilities
The repository MUST include non-empty PNG screenshots in `docs/` generated from the current `notefy-ui` preview example (`>= 10 KB` each, width `>= 800 px`, height `>= 480 px`) and referenced from `README.md` with zero broken relative image links.

#### Scenario: Showcase screenshots render current features cleanly
- **WHEN** screenshots are generated via `cargo run -p notefy-ui --example preview -- ... --screenshot <path>`
- **THEN** `docs/preview.png` (monophonic HUD + piano roll + Guitar Tab), `docs/preview-poly.png` (polyphonic chords + Guitar Tab), and `docs/preview-standalone.png` (standalone mode with `Follow Host` hidden) all exist as valid PNG files (`>= 10 KB`) and are embedded in `README.md`

#### Scenario: Broken screenshot path is caught by verification
- **WHEN** every markdown image link `![...](docs/...)` in `README.md` is checked against the filesystem
- **THEN** 100% of referenced image paths exist on disk
