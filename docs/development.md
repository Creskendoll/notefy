# Development & Architecture

Internal architecture, developer tools, platform build notes, and release workflows for Notefy.

## Architecture

```
crates/
├── notefy-dsp     # Pure Rust (std + realfft only) — MPM + multi-F0 pitch detectors, note tracker (1–8 voices), permanent history, MIDI export, WAV CLIs
├── notefy-ui      # egui 0.31 + notefy-dsp (no nih_plug) — dark theme, shortcuts, playback toolbar, editable piano roll and guitar tab
└── notefy-plugin  # nih_plug + nih_plug_egui (pinned git rev) — VST3/CLAP/standalone wrapper, clip import/re-analysis, audition synth, params & transport sync
xtask/             # nih_plug_xtask bundler
```

### Threading Model

The real-time audio thread runs `PitchDetector`, live-audio capture, and the audition mixer with zero heap allocations, locks, or I/O. Pitch detection is skipped while the editor is closed and sends `PitchFrame` frames (up to 8 voices) over a lock-free `rtrb` ring buffer (capacity 256); captured mono samples use a second bounded ring. The UI thread owns `NoteTracker`, `NoteHistory`, playback, and debounced clip re-analysis.

### Crate Isolation

Check crate boundaries before submitting changes:

```powershell
# Windows (PowerShell)
powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1
```

```sh
# Linux
bash scripts/check-isolation.sh
```

- `notefy-dsp`: pure Rust (`std` + `realfft`); no UI or plugin dependencies.
- `notefy-ui`: `egui` + `notefy-dsp`; no `nih_plug`.
- `notefy-plugin`: `nih_plug`, `nih_plug_egui` (pinned git revision), `notefy-dsp`, and `notefy-ui`.

## Test Material & CLI

No audio recordings are committed to the repository. Generate deterministic synthetic test WAVs with `gen_test_wav` (`--kind sine|saw|pluck|piano|melody`) and analyze them with `analyze_wav`:

```sh
# Generate a synthetic melody WAV
cargo run -p notefy-dsp --example gen_test_wav -- --kind melody --melody "E2:0.5,G2:0.5,A2:0.5,A4:0.5" --rate 48000 --out target/test_melody.wav

# Generate a sustained chord WAV (piano timbre by default)
cargo run -p notefy-dsp --example gen_test_wav -- --chord "C4,E4,G4" --dur 2 --out target/test_chord.wav

# Frame-by-frame pitch CSV (default --gate-db -50)
cargo run -p notefy-dsp --example analyze_wav -- target/test_melody.wav

# Polyphonic frame CSV (up to 3 voices: time_sec,voice_count,freqs_hz,...)
cargo run -p notefy-dsp --example analyze_wav -- target/test_chord.wav --max-voices 3

# Stabilized note events (monophonic MPM)
cargo run -p notefy-dsp --example analyze_wav -- target/test_melody.wav --notes
```

## UI Preview

Run the standalone `eframe 0.31` UI preview with a scripted 16-second looping melody (no DAW or audio device needed). Add `--poly` for a chord demo, `--tab` to show Guitar Tab, or both:

```sh
cargo run -p notefy-ui --example preview

# Show standalone controls and Guitar Tab, then save a screenshot
cargo run -p notefy-ui --example preview -- --tab --standalone --screenshot docs/preview.png

# Save the polyphonic Guitar Tab demo used in README
cargo run -p notefy-ui --example preview -- --tab --poly --standalone --screenshot docs/preview-poly.png

# Show Guitar Tab in standalone mode (hides DAW-specific controls such as Follow Host)
cargo run -p notefy-ui --example preview -- --tab --standalone --screenshot docs/preview-standalone.png

# Start in the polyphonic chord demo (C4–E4–G4 triad over a C3 bass)
cargo run -p notefy-ui --example preview -- --poly
```

Preview shortcuts: `Space` silence, `L` sustained note, `E` edge-case snapshot, `C` confidence meter, `P` polyphonic demo, and `T` Guitar Tab. The Notefy UI uses `Space` for playback in standalone mode; global shortcuts are ignored while a text field wants keyboard input. Pass `--screenshot <path>` to save a PNG and exit.

## Standalone CLI

Run the plugin directly as a standalone desktop application:

```sh
cargo run -p notefy-plugin -- --help
cargo run -p notefy-plugin -- --backend auto
```

Supported `--backend` values:

- **Windows** _(verified)_: `auto` (default), `wasapi`, `jack`, `dummy` (opens the window without audio). Pass `--input-device ""` to list available input devices.
- **Linux** _(from `crates/notefy-plugin/src/main.rs`; not verified on Windows)_: `auto` (default), `alsa`, `jack`, `dummy`.

## Building Plugin Bundles

> Cross-compilation is not supported (OpenGL/`baseview` and OS audio libraries require native toolchains). Build natively on the target OS, use CI artifacts on `main`, or download archives from GitHub Releases.

### Windows

```powershell
cargo xtask bundle notefy-plugin --release
```

Or use the helper script, which locates Visual Studio Build Tools automatically and copies bundles into `builds/`:

```powershell
./scripts/build.ps1
# Also copy Notefy.vst3 into C:\Program Files\Common Files\VST3 (run as Administrator):
./scripts/build.ps1 -Install
```

### Linux (native)

```sh
sudo bash scripts/linux-deps.sh
cargo xtask bundle notefy-plugin --release
```

### macOS Apple Silicon (native)

```sh
cargo xtask bundle notefy-plugin --release
cargo build --release -p notefy-plugin --bin notefy
```

Output: `target/bundled/Notefy.vst3`, `target/bundled/Notefy.clap`, and `target/release/notefy`. Unsigned/ad-hoc builds only; after downloading or copying, clear the quarantine attribute so Gatekeeper lets the plugin load:

```sh
xattr -cr Notefy.vst3 Notefy.clap
xattr -cr notefy
```

## Maintainer: Releasing

Two manual GitHub Actions workflows (`.github/workflows/`) automate versioning and releases.

### Version bump (`version-bump.yml`)

1. Go to **Actions → Manual Version Bump → Run workflow**.
2. Choose bump type: `patch`, `minor`, or `major`.
3. The workflow bumps `[workspace.package].version` in `Cargo.toml` from `main`, syncs `Cargo.lock` (`cargo update --workspace`), commits `chore(release): bump version to ${NEW_VERSION}`, pushes branch `chore/bump-version-v${NEW_VERSION}`, and opens a PR against `main` via `gh pr create`.
4. Review and merge the PR. Repository setting required: _Settings → Actions → General → Workflow permissions → Allow GitHub Actions to create and approve pull requests_.

### Release (`release.yml`)

1. Pick the commit SHA to ship (normally the merged version-bump commit on `main`).
2. Go to **Actions → Release → Run workflow**, enter `commit_sha` (required), and optionally set `draft: true` to create a draft release.
3. The `prepare` job checks out that SHA, validates the commit, reads `[workspace.package].version` from `Cargo.toml`, validates `^\d+\.\d+\.\d+$`, fails if `v${version}` already exists, and outputs `version`, `tag`, `sha`.
4. The `build` matrix (`windows-latest`, `macos-arm64`/`macos-latest`, `ubuntu-latest`) builds `cargo xtask bundle notefy-plugin --release` plus the standalone binary at that SHA and uploads 6 archives: `Notefy-v{version}-{windows-x64,macos-arm64,linux-x64}-{plugins,standalone}.{zip,tar.gz}`.
5. The `release` job verifies exactly 6 archives and runs `gh release create "$TAG" dist/* --target "$SHA" --title "Notefy $TAG" --generate-notes` (adding `--draft` when requested).
