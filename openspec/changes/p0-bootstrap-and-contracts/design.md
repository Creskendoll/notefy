# Design: P0 — Bootstrap and Shared Contracts

## Context
Sequential root node of the Notefy DAG. Must lock down crate boundaries, dependencies and shared interfaces before parallel agents start `p1a`, `p1b`, and `p1c`. The authoritative interface definitions are in `openspec/CONTRACTS.md`; this document explains *how to build the scaffolding* and the pitfalls.

## Goals / Non-Goals

**Goals:**
- Clean crate isolation (`notefy-dsp` has no GUI/plugin deps; `notefy-ui` has no `nih_plug`).
- Zero shared-file edits needed by Phase 1 (deps pre-declared, modules pre-declared, stubs present, `Cargo.lock` committed).
- Working VST3 + CLAP + standalone passthrough.

**Non-Goals:** real pitch detection, note tracking, full UI rendering, real parameters.

## Decisions

### Dependency declaration (root `Cargo.toml`)
```toml
[workspace]
resolver = "2"
members = ["crates/notefy-dsp", "crates/notefy-ui", "crates/notefy-plugin", "xtask"]

[workspace.package]
version = "0.1.0"
edition = "2021"
license = "GPL-3.0-or-later"

[workspace.dependencies]
nih_plug       = { git = "https://github.com/robbert-vdh/nih-plug.git", rev = "<PINNED>", default-features = false, features = ["vst3", "assert_process_allocs", "standalone"] }
nih_plug_egui  = { git = "https://github.com/robbert-vdh/nih-plug.git", rev = "<PINNED>" }
nih_plug_xtask = { git = "https://github.com/robbert-vdh/nih-plug.git", rev = "<PINNED>" }
egui           = { version = "0.31", default-features = false }
eframe         = { version = "0.31" }        # dev-dependency of notefy-ui only
realfft        = "3"
rtrb           = "0.3"
hound          = "3.5"
assert_no_alloc = "1.1"
parking_lot    = "0.12"

[profile.release]
lto = "thin"
strip = "symbols"
codegen-units = 1
```
Keep `"vst3"` explicitly enabled in `nih_plug` features whenever `default-features = false` is set, alongside `"standalone"` (required for `nih_export_standalone`) and `"assert_process_allocs"`.

### Plugin crate details (the parts that usually break)
- `crates/notefy-plugin/Cargo.toml`: `[lib] crate-type = ["cdylib", "lib"]` and a `src/main.rs` bin (`nih_export_standalone::<NotefyPlugin>()`), lib name `notefy_plugin`.
- `Plugin` constants: `NAME="Notefy"`, `VENDOR="Notefy"`, `URL`/`EMAIL` placeholders, `VERSION=env!("CARGO_PKG_VERSION")`, `AUDIO_IO_LAYOUTS` stereo 2→2 and mono 1→1 (as in nih-plug's `gain_gui_egui` example), `SAMPLE_ACCURATE_AUTOMATION = false`, `type SysExMessage = (); type BackgroundTask = ();`.
- `process()` returns `ProcessStatus::Normal` and **does not touch samples** (nih-plug hands in-place buffers, so passthrough is simply "do nothing"). Do not copy buffers.
- `nih_export_vst3!(NotefyPlugin); nih_export_clap!(NotefyPlugin);` with the constants listed in `CONTRACTS.md §5.6`.
- `params.rs` already contains `NotefyParams { #[persist = "editor-state"] pub editor_state: Arc<EguiState> }` (default size 900×520). `p3a` extends this struct; without it the window size would not persist and `p2` could not detect `is_open()`.
- Editor: `create_egui_editor(state, NotefyUi::new(), |ctx, _| notefy_ui::apply_theme(ctx), |ctx, _setter, ui_state| { ResizableWindow::new("notefy").min_size(vec2(480.0, 300.0)).show(ctx, &egui_state, |ui| { ui_state.show(ui, &snapshot) }) })`. For p0 the snapshot is `VisualizerSnapshot` with empty events and `sample_rate: 48000.0`.
- Standalone: run `cargo run -p notefy-plugin -- --help` and document the working backend flags for the host platform in a comment at the top of `main.rs` (Windows primary; Linux/ALSA/JACK/dummy retained for CI); p3b copies them to the README.

### Stubs (compile-only, no behaviour)
Stub bodies must be inert: `PitchDetector::push_*` emits nothing; `freq_to_note` returns `None`; `NoteTracker::process` is a no-op; `NoteHistory` is a real (simple) `VecDeque` wrapper only if trivial, otherwise inert. **Never `todo!()`/`unimplemented!()`** — they would panic in the plugin during `p1c` experiments. Each stub carries `// OWNER: p1x — replace the body, do not change the signature`.

### `types.rs`
Exactly `CONTRACTS.md §4`, including `#[derive]`s and the four pure helpers. These **are** implemented in p0 and unit-tested (all 128 MIDI values; `Sharps`/`Flats`; octave convention MIDI 60 → `C4`, 21 → `A0`, 0 → octave −1; `midi_to_hz(69.0, 432.0) == 432.0`).

### Git / isolation tooling
- `scripts/check-isolation.sh`: fails if `cargo tree -p notefy-dsp` lists `nih_plug|egui|baseview`, if `cargo tree -p notefy-ui` lists `nih_plug`, or if `cargo tree -d` shows more than one `egui` version. CI (`p3b`) runs it.
- Commit `Cargo.lock`. Tag `checkpoint-0`.

## Risks / Trade-offs
- **Pinned nih-plug rev may not build** on the chosen toolchain or may have changed API: p0 verifies, bumps the rev if necessary, and records the final rev in `CONTRACTS.md §1`.
- **Contract churn:** missing fields discovered later follow the *Contract Bump Protocol* (`CONTRACTS.md §8`); keeping `types.rs` comprehensive upfront minimizes this. Adding `accidental_style` and `window_sec` to `VisualizerSnapshot` already happened here for that reason.
- **First build is slow** (baseview, glow, eframe): expect 5–10 minutes; later builds are incremental.
- **Standalone audio backends** differ per platform/machine; the placeholder window must open even with a `dummy`/no-device backend.
