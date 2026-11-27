# Notefy

A real-time monophonic note detection and visualization audio plugin (VST3 / CLAP + standalone) built in Rust. Audio passes through untouched with zero latency.

![Notefy UI preview](docs/preview.png)

## Features & Controls

- **Live pitch & tuning HUD**: displays the active note, frequency, cents meter, and an opt-in confidence meter (**Show Confidence Meter** in Settings).
- **File menu & drag-and-drop**: `File → Open Audio...` (or drag-and-drop `.wav`, `.mp3`, `.flac`, `.ogg`) to analyze clips offline; `File → Export MIDI...` to export SMF Format 0.
- **Seek bar & punch-in recording**: left-anchored timeline from `0:00`, interactive top seek bar to punch-in re-record from any timestamp, mute/bypass-safe note persistence, and **Sync Transport** enabled by default in Settings.
- **Piano-roll navigation & editing**:
  - **Left-click** a note block to audition it; **right-click** or **right-drag** over notes to delete them.
  - **Ctrl + Right-Click**: zoom to fit; **Double-click**: restore auto-framing.
  - **Ctrl + Wheel** / **Alt + Wheel**: horizontal / vertical zoom; **Shift + Wheel** / **Middle-drag**: pan.

## Quickstart

### Prerequisites

- **Rust**: toolchain pinned in [`rust-toolchain.toml`](rust-toolchain.toml) (`1.100.0`, installed automatically by `rustup`).
- **Windows (primary dev platform)**: Visual Studio Build Tools with the C++ workload (`cl.exe` / `link.exe`).
- **Linux (native / CI)**: install system packages once with `sudo bash scripts/linux-deps.sh`.
- **macOS**: not supported yet (planned for later).

### Test & Build

```sh
cargo test --workspace
cargo xtask bundle notefy-plugin --release
```

Bundles are written to `target/bundled/Notefy.vst3` and `target/bundled/Notefy.clap`.

## Test Material & CLI

No audio recordings are committed to the repository. Generate deterministic synthetic test WAVs with `gen_test_wav` (`--kind sine|saw|pluck|piano|melody`) and analyze them with `analyze_wav`:

```sh
# Generate a synthetic melody WAV
cargo run -p notefy-dsp --example gen_test_wav -- --kind melody --melody "E2:0.5,G2:0.5,A2:0.5,A4:0.5" --rate 48000 --out target/test_melody.wav

# Frame-by-frame pitch CSV (default --gate-db -50)
cargo run -p notefy-dsp --example analyze_wav -- target/test_melody.wav

# Stabilized note events
cargo run -p notefy-dsp --example analyze_wav -- target/test_melody.wav --notes
```

## UI Preview

Run the standalone `eframe 0.31` UI preview with a scripted 16-second looping melody (no DAW or audio device needed):

```sh
cargo run -p notefy-ui --example preview
```

Preview keyboard shortcuts: `Space` toggles silence, `L` toggles a sustained long note, `E` toggles a hostile edge-case snapshot, `C` toggles the confidence meter. Pass `--screenshot <path>` to render a PNG of the preview window and exit.

## Standalone

Run the plugin directly as a standalone desktop application:

```sh
cargo run -p notefy-plugin -- --help
cargo run -p notefy-plugin -- --backend auto
```

Supported `--backend` values:

- **Windows** *(verified)*: `auto` (default), `wasapi`, `jack`, `dummy` (opens the window without audio). Pass `--input-device ""` to list available input devices.
- **Linux** *(from `crates/notefy-plugin/src/main.rs`; not verified on Windows)*: `auto` (default), `alsa`, `jack`, `dummy`.

## Building Plugin Bundles

> **Cross-compilation is not supported** (OpenGL/`baseview` and OS audio libraries require native toolchains). Build natively on the target OS, or download the pre-built `Notefy-Windows` artifact from GitHub Actions CI.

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

### Crate Isolation Check

```powershell
# Windows (PowerShell)
powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1
```

```sh
# Linux
bash scripts/check-isolation.sh
```

## Installing in FL Studio

Copy `target/bundled/Notefy.vst3` (the entire `.vst3` folder) to your system VST3 directory:

| OS | VST3 Path |
| :--- | :--- |
| **Windows** | `C:\Program Files\Common Files\VST3\` |
| **Linux** *(other hosts; FL Studio has no Linux build)* | `~/.vst3/` |

**Scanning and loading in FL Studio** *(menu names vary by FL Studio version; manual step)*:

1. Open *Options → Manage plugins* (Plugin Manager).
2. Ensure your VST3 folder is in the plugin search paths, then click **Find installed plugins** / *Start scan*.
3. Confirm **Notefy** is listed as a **VST3** **Effect** (`Fx|Analyzer`).
4. Load Notefy in a **Mixer track insert slot**. Notefy is an effect/analyzer and will not appear as a generator in the Channel rack.

## Other DAWs (VST3 & CLAP)

Notefy is DAW-agnostic (standard VST3 and CLAP via `nih-plug`) and works in other hosts such as Reaper, Ableton Live (VST3), and Bitwig Studio (CLAP / VST3).

CLAP install paths (`target/bundled/Notefy.clap`):

- **Windows**: `C:\Program Files\Common Files\CLAP\`
- **Linux**: `~/.clap/`

## Architecture

```
crates/
├── notefy-dsp     # Pure Rust (std + realfft only) — MPM pitch detector, note tracker, permanent history, MIDI export, WAV CLIs
├── notefy-ui      # egui 0.31 + notefy-dsp (no nih_plug) — dark theme, HUD, File menu, seek bar, interactive piano roll, preview
└── notefy-plugin  # nih_plug + nih_plug_egui (pinned git rev) — VST3/CLAP/standalone wrapper, clip import, audition synth, params & transport sync
xtask/             # nih_plug_xtask bundler
```

**Threading model**: the real-time audio thread runs only `PitchDetector` (zero heap allocations, locks, or I/O; skipped while the editor is closed) and sends `PitchEstimate` frames over a lock-free `rtrb` ring buffer (capacity 256) plus atomics (`sample_rate`, `reset_epoch`) to the UI thread, which owns `NoteTracker` and `NoteHistory`. See [`openspec/CONTRACTS.md`](openspec/CONTRACTS.md) for frozen types, signatures, and defaults.

## Scope & Limitations (Iteration 1)

- **Monophonic only**: designed for single-line piano, guitar, voice, and bass. Chords / polyphonic input are not supported and produce best-effort low-confidence or unvoiced output.
- **Pitch range**: A0 (27.5 Hz) – C7 (2093 Hz) required (±5 cents on clean tones); display supports A0–C8 (4186 Hz).
- **Latency**: 0 samples audio passthrough latency; visual detection lag up to ~85 ms for low notes (A0–C2, long window) and ~25 ms above 75 Hz (short window).
- **Repeated notes**: fast re-attacks of the same pitch without a silent gap merge into one note event.
- **Audio-time scrolling**: the timeline advances with audio samples and pauses when host transport is paused (with **Sync Transport** enabled by default) or when the host stops calling `process()`.

## Iteration 2 Roadmap

- Guitar tab / fretboard mapping (out of scope for Iteration 1).

## Troubleshooting

- **`link.exe` not found on Windows**: run from a Visual Studio Developer Prompt, or build with `./scripts/build.ps1`.
- **Notefy missing from FL Studio Channel rack**: Notefy is an effect (`Fx|Analyzer`); add it to a **Mixer insert slot**.

## License

Licensed under **GPL-3.0-or-later** — see [`LICENSE`](LICENSE) (required by the GPLv3 VST3 bindings).
