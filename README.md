<p align="center">
  <img src="assets/logos/app-logo.svg" alt="Notefy logo" width="150" height="150" />
</p>

# Notefy

Free, open-source utility for musicians to convert audio samples and live audio into MIDI and guitar tabs. Runs as a VST3/CLAP plugin in your DAW or as a standalone desktop app.

<div>
  <img src="docs/preview.png" alt="Notefy guitar tab preview" width="450" height="270" />
  <img src="docs/preview-poly.png" alt="Notefy polyphonic guitar tab preview" width="450" height="270" />
</div>

## Features

- **Pitch & chord detection**: monophonic (1 voice) or polyphonic (1–8 voices) detection with a live note, frequency, cents, and optional confidence HUD.
- **Piano roll**: time-aligned note timeline with zero-latency audio passthrough and a seek bar.
- **Note editing**: add, move, resize, and delete notes in Piano Roll and Guitar Tab; adjust selected tab frets with `+` / `-`.
- **Guitar Tab**: synced tab view with up to three fingering variations, built-in instruments (guitar, bass, and more), and custom tunings you can create, rename, and edit.
- **Audio & MIDI import**: open or drag-and-drop audio (`.wav`, `.mp3`, `.flac`, `.ogg`) and MIDI (`.mid`, `.midi`) files.
- **Note playback**: play detected notes through the built-in synth with `Space` or the toolbar `Play` / `Stop` button.
- **Click-to-audition**: click any note block to hear it through the built-in synth.
- **Settings audio previews**: hear `Min Note Duration` and `Noise Gate` changes while adjusting their sliders.
- **Automatic re-analysis**: detection setting changes re-analyze loaded or recorded audio after a short debounce; manual edits require confirmation before they are discarded.
- **MIDI export**: save notes as an SMF Format 0 `.mid` file or copy MIDI directly to the clipboard.
- **Standalone mode**: run without a DAW for file import, tab/piano-roll editing, note playback, and MIDI export (live recording is disabled).
- **Standalone drag-and-drop**: drop audio and MIDI files onto the app on Windows or macOS.

### Controls

- **Space** or toolbar **Play / Stop**: play or stop detected notes (disabled while following host transport).
- **Ctrl/Cmd + O**: open audio; **Ctrl/Cmd + S**: export MIDI.
- Click note to audition; drag note body to move; drag empty piano-roll space to create.
- Right-click note to delete; drag note edges to resize. In Guitar Tab, use `+` / `-` to change selected fret.
- Detection settings re-analyze audio automatically; a confirmation banner protects manual edits.
- **Ctrl + Right-click**: zoom to fit; double-click piano-key gutter to restore auto-framing.
- **Ctrl + Wheel / Alt + Wheel**: horizontal / vertical zoom.
- **Shift + Wheel / Middle-drag**: pan.

## Download & Install

Download pre-built plugin bundles (VST3 / CLAP) and standalone executables from [GitHub Releases](https://github.com/Creskendoll/notefy/releases).

Copy `Notefy.vst3` or `Notefy.clap` to your system plugin folder:

| OS | VST3 Path | CLAP Path |
| :--- | :--- | :--- |
| **Windows** | `C:\Program Files\Common Files\VST3\` | `C:\Program Files\Common Files\CLAP\` |
| **macOS (Apple Silicon)** | `~/Library/Audio/Plug-Ins/VST3/` | `~/Library/Audio/Plug-Ins/CLAP/` |
| **Linux** | `~/.vst3/` | `~/.clap/` |

- **macOS**: builds are unsigned/ad-hoc (Apple Silicon only). Clear the quarantine flag after copying so Gatekeeper loads the plugin: `xattr -cr Notefy.vst3 Notefy.clap`.
- **FL Studio**: scan plugins in _Options → Manage plugins_, then load **Notefy** on a **Mixer track insert slot** (it is an effect/analyzer, not a Channel rack generator).
- **Other DAWs**: works in standard VST3/CLAP hosts such as Reaper, Ableton Live, and Bitwig Studio.

## Limitations

- **Polyphonic accuracy**: best on clean harmonic instruments (piano, clean guitar, synths). Heavy distortion or percussive transients can cause ghost notes.
- **Pitch range**: A0 (27.5 Hz) – C7 (2093 Hz) detection range; display supports up to C8 (4186 Hz).
- **Visual lag**: 0 samples audio passthrough latency; pitch detection lag is ~25 ms above 75 Hz and up to ~85 ms for low notes (A0–C2).
- **Repeated notes**: fast re-attacks of the same pitch without a silent gap merge into one note.

## Contributing

### Prerequisites

- **Rust**: toolchain pinned in [`rust-toolchain.toml`](rust-toolchain.toml) (`1.100.0`, installed by `rustup`).
- **Windows**: Visual Studio Build Tools with the C++ workload (`cl.exe` / `link.exe`).
- **Linux**: run `sudo bash scripts/linux-deps.sh` once.

### Commands

```sh
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo xtask bundle notefy-plugin --release
```

On Windows, `./scripts/build.ps1` locates Visual Studio Build Tools, builds the bundles, and copies them to `builds/`. Check crate boundaries with `powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1` (Windows) or `bash scripts/check-isolation.sh` (Linux).

See [`docs/development.md`](docs/development.md) for architecture, test WAV CLIs, UI preview, standalone flags, platform builds, and release workflows.

## License

Licensed under **GPL-3.0-or-later** — see [`LICENSE`](LICENSE).
