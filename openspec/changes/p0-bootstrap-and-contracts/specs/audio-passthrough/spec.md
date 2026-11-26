# Spec Delta

## Purpose
Defines the baseline VST3/CLAP/standalone plugin behavior: loading in a host (FL Studio first), opening a placeholder editor window, correct bundle naming, and passing audio through unmodified with zero added latency.

## ADDED Requirements

### Requirement: Transparent Audio Passthrough
Notefy SHALL pass incoming stereo (`2->2`) or mono (`1->1`) audio buffers through to the output bit-exactly (no sample modification, no gain, no latency reported) and SHALL NOT allocate, lock, or perform I/O on the audio thread. It SHALL expose no MIDI ports and no sidechain.

#### Scenario: Stereo audio passes through untouched
- **WHEN** `NotefyPlugin::process()` runs on an audio buffer
- **THEN** output samples equal input samples bit-for-bit, `ProcessStatus::Normal` is returned, and debug builds with `assert_process_allocs` do not abort

#### Scenario: Host sends unusual blocks
- **WHEN** the host calls `process()` with a 0-sample or 4096-sample block
- **THEN** the call returns normally without panic

### Requirement: Bundled VST3, CLAP and Standalone Targets
`cargo xtask bundle notefy-plugin --release` SHALL produce `target/bundled/Notefy.vst3` and `target/bundled/Notefy.clap` (names set by `bundler.toml`), the VST3 SHALL be classified as an effect with the `Analyzer` subcategory and class id `*b"NotefyNotePlugin"`, and `cargo run -p notefy-plugin` SHALL launch the standalone window.

#### Scenario: Opening plugin UI in host or standalone
- **WHEN** the user opens Notefy in FL Studio (as a mixer insert effect) or standalone mode
- **THEN** a resizable `egui` window (default 900×520, minimum 480×300) renders "Notefy v0.1 — Ready" without crashing

#### Scenario: Bundle naming
- **WHEN** the bundle command finishes
- **THEN** `target/bundled/` contains `Notefy.vst3` and `Notefy.clap` and does not contain `notefy-plugin.vst3`

#### Scenario: Editor close/reopen
- **WHEN** the editor window is closed and reopened five times in a row
- **THEN** the host does not crash and the window reopens at the last size
