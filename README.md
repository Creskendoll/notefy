# Notefy

Turn live audio into notes you can see, hear, and play. Notefy is a real-time VST3 / CLAP plugin and standalone visualizer for melodies and chords, with support for 1–8 voices and zero-latency audio passthrough.

Follow every note with a live pitch-and-cents HUD, explore timing in an interactive piano roll, or switch to the time-aligned Guitar Tab panel. Tab offers up to three ergonomic headstock-to-body fingering variations, with click-to-audition notes. Import audio clips for analysis and export performances as MIDI.

![Notefy guitar tab preview](docs/preview.png)

![Notefy polyphonic guitar tab preview](docs/preview-poly.png)

## Download

Download pre-built archives from [GitHub Releases](https://github.com/Creskendoll/notefy/releases). Each release provides 6 archives — `Notefy-v{version}-{windows-x64,macos-arm64,linux-x64}-{plugins,standalone}.{zip,tar.gz}` — VST3/CLAP plugin bundles and standalone executables per platform. Pick the archive matching your OS, unzip it, and install per the paths below. macOS builds are Apple Silicon (`aarch64-apple-darwin`) and unsigned/ad-hoc; macOS Intel and universal builds are not provided.

## Features & Controls

- **See what you hear**: live note, frequency, cents, and optional confidence HUD; monophonic detection or polyphonic multi-F0 detection with 1–8 voices.
- **Play along visually**: interactive piano roll, time-aligned Guitar Tab, and up to three ergonomic fingering variations. Guitar Tab offers builtin instruments (guitar, bass, and more) plus custom instruments/tunings you create and edit in the Tab panel (Save as New, rename, edit strings/frets, delete).
- **Hear notes instantly**: click-to-audition notes through the built-in synth (left-click a piano-roll note).
- **Work with recordings**: open or drag in audio (`.wav`, `.mp3`, `.flac`, `.ogg`) and MIDI (`.mid`, `.midi`) files via the File menu or drag-and-drop; MIDI import renders notes with synth auditioning.
- **Export & share**: export notes as SMF Format 0 MIDI to a file, or copy MIDI to the clipboard.
- **Standalone mode**: run without a DAW with no live recording — file open/drag-and-drop + note auditioning only; DAW/recording-specific controls (`Follow Host`, `Silence Auto-Stop` in Settings) hidden.
- **Zero-latency passthrough**: analyze audio without delaying it; use the seek bar to navigate and punch in from any point.
- **Piano-roll navigation & editing**:
    - **Left-click** a note block to audition it; **right-click** or **right-drag** over notes to delete them.
    - **Ctrl + Right-Click**: zoom to fit; **Double-click**: restore auto-framing.
    - **Ctrl + Wheel** / **Alt + Wheel**: horizontal / vertical zoom; **Shift + Wheel** / **Middle-drag**: pan.

## Quickstart

### Prerequisites

- **Rust**: toolchain pinned in [`rust-toolchain.toml`](rust-toolchain.toml) (`1.100.0`, installed automatically by `rustup`).
- **Windows (primary dev platform)**: Visual Studio Build Tools with the C++ workload (`cl.exe` / `link.exe`).
- **Linux (native / CI)**: install system packages once with `sudo bash scripts/linux-deps.sh`.
- **macOS (Apple Silicon)**: supported — `aarch64-apple-darwin` CI/release builds run on `main` and in the release workflow. Primary development and FL Studio testing remain on Windows.

### Build & Test

```sh
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo xtask bundle notefy-plugin --release
```

Bundles are written to `target/bundled/Notefy.vst3` and `target/bundled/Notefy.clap`.

On Windows, `scripts/build.ps1` also locates Visual Studio Build Tools and copies bundles into `builds/`:

```powershell
./scripts/build.ps1
```

Check crate boundaries with `powershell -File scripts/check-isolation.ps1` on Windows or `bash scripts/check-isolation.sh` on Linux.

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

# Show the Guitar Tab panel and save a screenshot
cargo run -p notefy-ui --example preview -- --tab --screenshot docs/preview.png

# Show Guitar Tab with the polyphonic chord demo
cargo run -p notefy-ui --example preview -- --tab --poly

# Show Guitar Tab in standalone mode (hides DAW-specific controls such as Follow Host)
cargo run -p notefy-ui --example preview -- --tab --standalone --screenshot docs/preview-standalone.png

# Start in the polyphonic chord demo (C4–E4–G4 triad over a C3 bass)
cargo run -p notefy-ui --example preview -- --poly
```

Preview shortcuts: `Space` silence, `L` sustained note, `E` edge-case snapshot, `C` confidence meter, `P` polyphonic demo, and `T` Guitar Tab. Pass `--screenshot <path>` to save a PNG and exit.

## Standalone

Run the plugin directly as a standalone desktop application. Standalone mode has no live recording: the plugin detects `PluginApi::Standalone` at startup, skips live input capture, and hides `Follow Host` and `Silence Auto-Stop`. Use file open/drag-and-drop (audio or MIDI) and click-to-audition notes instead:

```sh
cargo run -p notefy-plugin -- --help
cargo run -p notefy-plugin -- --backend auto
```

Supported `--backend` values:

- **Windows** _(verified)_: `auto` (default), `wasapi`, `jack`, `dummy` (opens the window without audio). Pass `--input-device ""` to list available input devices.
- **Linux** _(from `crates/notefy-plugin/src/main.rs`; not verified on Windows)_: `auto` (default), `alsa`, `jack`, `dummy`.

## Building Plugin Bundles

> **Cross-compilation is not supported** (OpenGL/`baseview` and OS audio libraries require native toolchains). Build natively on the target OS, use the CI artifacts (`Notefy-Windows` / `Notefy-Standalone-*` on pushes to `main`), or download the release archives from GitHub Releases.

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
# Standalone binary, if copied:
xattr -cr notefy
```

### Crate Isolation Check

```powershell
# Windows (PowerShell)
powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1
```

```sh
# Linux
bash scripts/check-isolation.sh
```

### Crate Boundaries

- `notefy-dsp`: pure Rust (`std` + `realfft`); no UI or plugin dependencies.
- `notefy-ui`: `egui` + `notefy-dsp`; no `nih_plug`.
- `notefy-plugin`: `nih_plug`, `nih_plug_egui` (pinned git revision), `notefy-dsp`, and `notefy-ui`.

## Installing in FL Studio

Copy `target/bundled/Notefy.vst3` (the entire `.vst3` folder) to your system VST3 directory:

| OS                                                      | VST3 Path                             |
| :------------------------------------------------------ | :------------------------------------ |
| **Windows**                                             | `C:\Program Files\Common Files\VST3\` |
| **macOS Apple Silicon**                                 | `~/Library/Audio/Plug-Ins/VST3/`      |
| **Linux** _(other hosts; FL Studio has no Linux build)_ | `~/.vst3/`                            |

On macOS, after copying, run `xattr -cr Notefy.vst3` (and `xattr -cr Notefy.clap` for CLAP) to remove the quarantine attribute; otherwise Gatekeeper blocks the unsigned plugin.

**Scanning and loading in FL Studio** _(menu names vary by FL Studio version; manual step)_:

1. Open _Options → Manage plugins_ (Plugin Manager).
2. Ensure your VST3 folder is in the plugin search paths, then click **Find installed plugins** / _Start scan_.
3. Confirm **Notefy** is listed as a **VST3** **Effect** (`Fx|Tools|Analyzer`).
4. Load Notefy in a **Mixer track insert slot**. Notefy is an effect/analyzer and will not appear as a generator in the Channel rack.

## Other DAWs (VST3 & CLAP)

Notefy is DAW-agnostic (standard VST3 and CLAP via `nih-plug`) and works in other hosts such as Reaper, Ableton Live (VST3), and Bitwig Studio (CLAP / VST3).

CLAP install paths (`target/bundled/Notefy.clap`):

- **Windows**: `C:\Program Files\Common Files\CLAP\`
- **macOS Apple Silicon**: `~/Library/Audio/Plug-Ins/CLAP/`
- **Linux**: `~/.clap/`

## Architecture

```
crates/
├── notefy-dsp     # Pure Rust (std + realfft only) — MPM + multi-F0 pitch detectors, note tracker (1–8 voices), permanent history, MIDI export, WAV CLIs
├── notefy-ui      # egui 0.31 + notefy-dsp (no nih_plug) — dark theme, HUD, File menu, seek bar, interactive piano roll, preview
└── notefy-plugin  # nih_plug + nih_plug_egui (pinned git rev) — VST3/CLAP/standalone wrapper, clip import, audition synth, params & transport sync
xtask/             # nih_plug_xtask bundler
```

**Threading model**: the real-time audio thread runs `PitchDetector` and the audition mixer with zero heap allocations, locks, or I/O. Pitch detection is skipped while the editor is closed and sends `PitchFrame` frames (up to 8 voices) over a lock-free `rtrb` ring buffer (capacity 256) plus atomics (`sample_rate`, `reset_epoch`) to the UI thread, which owns `NoteTracker` and `NoteHistory`.

## Scope & Limitations

- **Polyphonic accuracy**: `Max Voices` `1` uses the low-latency MPM detector (single-line piano, guitar, voice, bass); `2–8` switches to multi-F0 with harmonic subtraction. Polyphony works best on clean harmonic instruments (piano, clean guitar, synths); percussive transients or heavy distortion may produce ghost notes.
- **Pitch range**: A0 (27.5 Hz) – C7 (2093 Hz) required (±5 cents on clean tones); display supports A0–C8 (4186 Hz).
- **Latency**: 0 samples audio passthrough latency; visual detection lag up to ~85 ms for low notes (A0–C2, long window) and ~25 ms above 75 Hz (short window).
- **Repeated notes**: fast re-attacks of the same pitch without a silent gap merge into one note event.
- **Audio-time scrolling**: the timeline advances with audio samples and pauses when host transport is paused (with **Sync Transport** enabled by default) or when the host stops calling `process()`.

## Troubleshooting

- **`link.exe` not found on Windows**: run from a Visual Studio Developer Prompt, or build with `./scripts/build.ps1`.
- **Notefy missing from FL Studio Channel rack**: Notefy is an effect (`Fx|Tools|Analyzer`); add it to a **Mixer insert slot**.

## Maintainer: Releasing

Two manual GitHub Actions workflows (`.github/workflows/`) automate versioning and releases. Actions → run the workflow manually; no local publish step needed.

### Version bump (`version-bump.yml`)

1. Go to **Actions → Manual Version Bump → Run workflow**.
2. Choose bump type: `patch`, `minor`, or `major`.
3. The workflow bumps `[workspace.package].version` in `Cargo.toml` from `main`, syncs `Cargo.lock` (`cargo update --workspace`), commits `chore(release): bump version to ${NEW_VERSION}`, pushes branch `chore/bump-version-v${NEW_VERSION}`, and opens a PR against `main` via `gh pr create`.
4. Review and merge the PR. Repository setting required: _Settings → Actions → General → Workflow permissions → Allow GitHub Actions to create and approve pull requests_.

### Release (`release.yml`)

1. Pick the commit SHA to ship (normally the merged version-bump commit on `main`).
2. Go to **Actions → Release → Run workflow**, enter `commit_sha` (required), and optionally set `draft: true` to create a draft release.
3. The `prepare` job checks out that SHA, validates the commit, reads `[workspace.package].version` from `Cargo.toml`, validates `^\d+\.\d+\.\d+$`, fails if `v${version}` already exists, and outputs `version`, `tag`, `sha`.
4. The `build` matrix (`windows-latest`, `macos-latest`, `ubuntu-latest`) builds `cargo xtask bundle notefy-plugin --release` plus the standalone binary at that SHA and uploads 6 archives: `Notefy-v{version}-{windows-x64,macos-arm64,linux-x64}-{plugins,standalone}.{zip,tar.gz}`.
5. The `release` job verifies exactly 6 archives and runs `gh release create "$TAG" dist/* --target "$SHA" --title "Notefy $TAG" --generate-notes` (adding `--draft` when requested).

## License

Licensed under **GPL-3.0-or-later** — see [`LICENSE`](LICENSE) (required by the GPLv3 VST3 bindings).
