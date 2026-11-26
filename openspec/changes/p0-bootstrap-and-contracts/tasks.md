# Tasks: p0-bootstrap-and-contracts

> Read `openspec/PLAN.md` and `openspec/CONTRACTS.md` first. Implement the contracts **literally**.

## 0. Prerequisites & Repository

- [x] 0.1 Install a modern toolchain (`rustup toolchain install stable`; the machine has rustc 1.74 which is too old). Create `rust-toolchain.toml` pinning the exact stable version used (≥ 1.85) with `components = ["rustfmt", "clippy"]`.
- [x] 0.2 Windows bootstrap (toolchain + VS Build Tools) is the primary path; the Linux system packages listed in `CONTRACTS.md §1` are documented in `scripts/linux-deps.sh` for the optional Linux CI job (p3b).
- [x] 0.3 Create `.gitignore` (`/target`, `*.wav` except `assets/**`, editor files; **do not ignore `Cargo.lock`**) and add `LICENSE` (GPL-3.0-or-later full text).

## 1. Workspace & Shared Contracts

- [x] 1.1 Create root `Cargo.toml` (members, `[workspace.package]`, `[workspace.dependencies]` with pinned git revs, `[profile.release]`), `.cargo/config.toml` (`xtask` alias), `bundler.toml` (`[notefy-plugin] name = "Notefy"`).
- [x] 1.2 `crates/notefy-dsp`: `Cargo.toml` (dep `realfft`; dev-deps `hound`, `assert_no_alloc`), `src/lib.rs` (all `pub mod` + `pub use types::*;`), `src/types.rs` per `CONTRACTS.md §4` **with unit tests** (all 128 MIDI numbers for both styles; MIDI 60 → `C4`, 21 → `A0`, 0 → octave −1; `midi_to_hz(69.0, 440.0) == 440.0`, `midi_to_hz(57.0, 440.0) ≈ 220.0`), inert stubs `pitch.rs`, `note.rs`, `tracker.rs`, `history.rs` with the exact signatures of `CONTRACTS.md §5.1–5.4` (`// OWNER: p1x` comments), and stub `examples/analyze_wav.rs` + `examples/gen_test_wav.rs` (`fn main() {}`).
- [x] 1.3 `crates/notefy-ui`: `Cargo.toml` (deps `notefy-dsp`, `egui`; dev-dep `eframe` 0.31), `src/lib.rs` with `VisualizerSnapshot`, `UiActions`, `NotefyUi::{new, show, is_frozen}`, `apply_theme` per `CONTRACTS.md §5.5` (placeholder drawing: centered label "Notefy v0.1 — Ready"), empty `theme.rs`/`hud.rs`/`timeline.rs` modules, and `examples/preview.rs` (minimal `eframe` app that calls `apply_theme` and `NotefyUi::show` with an empty snapshot).
- [x] 1.4 `xtask/Cargo.toml` (dep `nih_plug_xtask`) and `xtask/src/main.rs` (`fn main() -> nih_plug_xtask::Result<()> { nih_plug_xtask::main() }`).
- [x] 1.5 `scripts/check-isolation.sh` implementing the three assertions in `design.md`; make it executable and run it.

## 2. Passthrough Plugin & Standalone

- [x] 2.1 `crates/notefy-plugin/Cargo.toml` (`[lib] crate-type = ["cdylib","lib"]`; deps `notefy-dsp`, `notefy-ui`, `nih_plug`, `nih_plug_egui`, `rtrb`, `parking_lot`).
- [x] 2.2 `src/params.rs`: `NotefyParams` with `#[persist = "editor-state"] editor_state: Arc<EguiState>` (900×520) and `Default`.
- [x] 2.3 `src/lib.rs`: `NotefyPlugin` (`Plugin`, `Vst3Plugin`, `ClapPlugin` with the constants in `CONTRACTS.md §5.6`; `process()` = no-op returning `Normal`), `create_egui_editor` rendering `NotefyUi::show` inside a `ResizableWindow` (min 480×300), `nih_export_vst3!` + `nih_export_clap!`.
- [x] 2.4 `src/main.rs` calling `nih_plug::nih_export_standalone::<NotefyPlugin>()`; document working standalone backend flags in a header comment (Windows primary; Linux flags retained for CI).
- [x] 2.5 Add plugin unit tests: `NotefyPlugin::default()` constructs; `params()` returns; `AUDIO_IO_LAYOUTS` contains exactly stereo 2→2 and mono 1→1; `VST3_CLASS_ID.len() == 16`.

## 3. Checkpoint 0 — Automated Validation

- [x] 3.1 `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `scripts/check-isolation.sh` all pass.
- [x] 3.2 `cargo xtask bundle notefy-plugin --release` succeeds and produces `target/bundled/Notefy.vst3` and `target/bundled/Notefy.clap` (verify the **names**, not `notefy-plugin.*`).
- [x] 3.3 Verify the bundle exports the expected VST3 entry points (platform bundle binary under `target/bundled/Notefy.vst3/Contents/...`) — automated stand-in for "FL Studio can load it".
- [x] 3.4 Run `cargo build -p notefy-plugin --features nih_plug/assert_process_allocs` in debug is the default (assert is enabled in debug builds); confirm no feature errors.

## 4. Checkpoint 0 — Manual Validation

- [x] 4.1 **[AGENT, needs a display]** `cargo run -p notefy-plugin -- --help` then run with a working backend; verify the "Notefy v0.1 — Ready" window opens, resizes (min 480×300), and closes cleanly. If no display is available, report that and leave to the user.
- [x] 4.2 **[AGENT, needs a display]** `cargo run -p notefy-ui --example preview` opens the placeholder window.
- [ ] 4.3 **[USER, Windows/macOS machine with FL Studio]** Build natively (`cargo xtask bundle notefy-plugin --release`) or take the CI artifact; copy `Notefy.vst3` into the VST3 folder, rescan in *Plugin Manager*, add to a **mixer insert** slot, play audio: output unchanged (null-test against bypass if desired), window opens, resizes, closes and reopens without crash.

## 5. Definition of Done

- [x] 5.1 Review every type/signature in code against `CONTRACTS.md` (diff by eye). Record the final nih-plug `rev`, toolchain version and the platform toolchain/package list (Windows primary; Linux CI deps) in `CONTRACTS.md §1`.
- [x] 5.2 Commit, tag `checkpoint-0`, and report per `PLAN.md` (Parallel Execution Protocol item 5).
