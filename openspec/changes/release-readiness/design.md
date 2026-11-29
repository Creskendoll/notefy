# Design

## Context

See `proposal.md` for motivation and scope. Current codebase state:

- `crates/notefy-dsp/src/midi.rs` on `main` exports SMF Format 0 (`events_to_midi_bytes`) using pure `std`. SMF Format 0/1 parsing (`midi_bytes_to_events`), `Open MIDI...` UI, isolated synth auditioning, and plugin MIDI loading were previously implemented on `origin/Creskendoll/ux-midi-fix` (PRs #69, #70, #71, #72) but never merged into `main`.
- `crates/notefy-ui/src/lib.rs` on `main` renders the top menu bar with `File` (`Open Audio...`, `Export MIDI...`, `Copy MIDI`) and `Follow Host` unconditionally.
- `crates/notefy-plugin/src/main.rs` invokes `nih_plug::nih_export_standalone::<notefy_plugin::NotefyPlugin>()`. `nih_plug` exposes `PluginApi::Standalone` on `InitContext::plugin_api()`, `ProcessContext::plugin_api()`, and `GuiContext::plugin_api()`.
- `.github/workflows/ci.yml` runs Linux checks and Windows DAW bundling on all pushes; no macOS, standalone, release, or version-bump workflows exist.

## Goals / Non-Goals

**Goals:**
- Pin exact cross-crate interfaces so Wave 1 packages (P1–P5) execute in parallel with zero merge conflicts and Wave 2 (P6) integrates cleanly.
- Preserve all hard invariants: zero allocations/locks/I/O on the audio thread, strict crate isolation (`notefy-dsp` = `std` + `realfft` only; `notefy-ui` = no `nih_plug`), and parameter ID stability (`sync_transport` and `silence_auto_stop` remain in `NotefyParams` for DAW preset compatibility).

**Non-Goals:**
- Live audio input capture or device selection UI in standalone mode.
- macOS Intel/Universal builds, code signing, notarization, or Audio Unit (AU) bundling.
- OS installers (`.msi`, `.dmg`, `.deb`, `.AppImage`) or SMPTE MIDI timecode parsing.

## Decisions

### 1. Restore Pure-`std` SMF Format 0/1 Parser in `notefy-dsp` (P1)

Reuse the already-reviewed implementation from `origin/Creskendoll/ux-midi-fix` (PR #70, commit `6326d17` — commits `4c5a197`, `a16efb3`, `fcb58b4`, `74a1d61`).

**Pinned public API** in `crates/notefy-dsp/src/midi.rs`:

```rust
pub const DEFAULT_TEMPO_BPM: f64 = 120.0;
pub const PPQN: u16 = 480;
pub fn events_to_midi_bytes(events: &[NoteEvent], tempo_bpm: f64) -> Vec<u8>
pub fn midi_bytes_to_events(bytes: &[u8]) -> Result<Vec<NoteEvent>, String>
```

**Behavior (from PR #70):**
- Parses SMF Format 0 and Format 1 (PPQN division, rejects SMPTE / Format >= 2 / corrupt headers with `Err`).
- Merges events across tracks onto an absolute-tick timeline while preserving same-track event order at equal ticks, handles running status, Note-On velocity 0, cross-track pairing, same-pitch overlaps, mid-song `0xFF 0x51` tempo changes (default 120 BPM), and closes unclosed notes at track end.
- Emits completed `NoteEvent`s sorted chronologically with `avg_cents = 0.0`, `confidence = 1.0`, `is_active = false`, and sequential IDs starting at `1`.

*Alternative considered*: Re-implementing from scratch or adding `midly`. Rejected: PR #70 is already implemented, reviewed, and pure `std`, keeping `notefy-dsp` strictly `std` + `realfft` only.

### 2. Restore `Open MIDI...` Menu + Add Standalone UI Mode in `notefy-ui` (P2)

Port the `Open MIDI...` menu item (`UiActions::open_midi`, `MenuRects::open_midi`, `COPY_MIDI_TOOLTIP`) from `origin/Creskendoll/ux-midi-fix` (PR #69, commit `c4110ef`) and add standalone mode on `NotefyUi`.

**Pinned public API** in `crates/notefy-ui/src/lib.rs`:

```rust
pub struct UiActions {
    // ... existing fields ...
    pub open_audio: bool,
    pub open_midi: bool,
    // ...
}

impl NotefyUi {
    /// Hide DAW-specific controls (e.g. `Follow Host`) when running standalone.
    pub fn set_standalone(&mut self, standalone: bool);
    pub fn is_standalone(&self) -> bool;
}
```

- Stored as `standalone: bool` (default `false`) in `NotefyViewState`.
- In `draw_menu_bar`:
  - `File` submenu exposes both `"Open Audio..."` (`actions.open_audio = true`) and `"Open MIDI..."` (`actions.open_midi = true`) in both DAW and standalone modes.
  - When `!state.standalone`, render the separator and `Follow Host` `selectable_label` as before.
  - When `state.standalone`, omit both the separator and the `Follow Host` button (`rects.follow_host` remains `egui::Rect::NOTHING`, `actions.toggle_follow_host` stays `false`).
- In `crates/notefy-ui/examples/preview.rs`:
  - Add `--standalone` CLI flag (combinable with `--tab`, `--poly`, `--screenshot <path>`) that calls `ui.set_standalone(true)` so standalone screenshots can be captured deterministically.

*Alternative considered*: Adding `standalone: bool` field to `VisualizerSnapshot`. Rejected because `VisualizerSnapshot` is constructed in 20+ test sites across `notefy-ui` and `notefy-plugin`, whereas `NotefyUi::set_standalone` matches the existing `set_show_confidence_meter` / `set_show_tab` setter pattern.

### 3. Plugin Standalone Detection, Capture Gate, Settings & Restored MIDI Import (P6)

**Standalone detection & audio-thread gating:**
- Add `is_standalone: AtomicBool` (default `false`) to `AudioShared` in `crates/notefy-plugin/src/pipeline.rs` with:
  ```rust
  pub fn is_standalone(&self) -> bool
  pub fn set_standalone(&self, standalone: bool)
  ```
- In `NotefyPlugin::initialize()` (`crates/notefy-plugin/src/lib.rs`):
  ```rust
  self.shared.set_standalone(context.plugin_api() == PluginApi::Standalone);
  ```
- In `NotefyPlugin::capture()` (`crates/notefy-plugin/src/lib.rs`):
  - Before any editor-open/detector work, check `if self.shared.is_standalone() { return; }`.
  - `mix_audition(channels)` still runs unconditionally in `process_channels()`, so click-to-audition works in standalone mode with zero allocations.
- In `crates/notefy-plugin/src/editor.rs`:
  - Propagate `context.plugin_api() == PluginApi::Standalone` into `AudioShared` in `Editor::spawn()` (covers dummy backend before `initialize()`).
  - Call `state.ui.set_standalone(standalone)`.
  - Pass `standalone` to `settings::show(ui, &state.params, setter, standalone)` and ignore `actions.toggle_follow_host` when `standalone == true`.
- In `crates/notefy-plugin/src/settings.rs`:
  - Update signature to `pub fn show(ui: &mut egui::Ui, params: &NotefyParams, setter: &ParamSetter, standalone: bool)`.
  - When `standalone == true`, skip rendering the `Silence Auto-Stop` label and slider row (leave `SettingsProbe::silence_rect` as `Rect::NOTHING`). Keep all 7 other settings (`Max Voices`, `Noise Gate`, `Min Confidence`, `Min Note Duration`, `Accidentals`, `Show Confidence Meter`, `A4 Reference`) visible because they apply to audio-file analysis and display.
  - Keep `sync_transport` and `silence_auto_stop` in `NotefyParams` so DAW parameter count (11) and IDs remain 100% stable.

**MIDI file import & synth audition — restore from `origin/Creskendoll/ux-midi-fix` (PRs #71 & #72):**
- Port PR #71 (`6ceb8ae`) to `crates/notefy-plugin/src/audition.rs` so clicked notes synthesize isolated reference tones (works seamlessly for imported MIDI notes with no audio clip buffer).
- Port PR #72 (`aebac21`) to `crates/notefy-plugin/src/editor.rs` and `crates/notefy-plugin/src/pipeline.rs`:
  - `DialogKind::OpenMidi` with `rfd::FileDialog::new().add_filter("MIDI", &["mid", "midi"]).pick_file()`.
  - `is_midi_path(&Path)`, `load_midi_bytes(...)`, `load_midi_path(...)`, and `UiPipeline::load_midi_events(events: Vec<NoteEvent>)`.
  - Wire `actions.open_midi` to `start_dialog(&state.dialogs, DialogKind::OpenMidi, ctx)` and route dropped `.mid`/`.midi` files (both Win32 `WM_DROPFILES` and egui `dropped_audio`) to `load_midi_path` / `load_midi_bytes`, cancelling any in-flight audio clip job.

### 4. CI & Release GitHub Workflows (P3, P4, P5)

**P3 — `.github/workflows/ci.yml`:**
- Keep existing `check` (`ubuntu-latest`) and `bundle-windows` (`windows-latest`) jobs running on all pushes.
- Add `bundle-macos`:
  - `if: github.ref == 'refs/heads/main'`
  - `runs-on: macos-14`, `timeout-minutes: 15`
  - Runs `cargo xtask bundle notefy-plugin --release`
  - Uploads artifact `Notefy-macOS` from `target/bundled/**`.
- Add `standalone`:
  - `if: github.ref == 'refs/heads/main'`
  - Matrix:
    - `{ os: windows-latest, name: Windows, bin: target/release/notefy.exe }`
    - `{ os: macos-14, name: macOS, bin: target/release/notefy }`
    - `{ os: ubuntu-latest, name: Linux, bin: target/release/notefy }`
  - Installs `scripts/linux-deps.sh` on `ubuntu-latest`.
  - Runs `cargo build --release -p notefy-plugin --bin notefy`.
  - Uploads artifact `Notefy-Standalone-${{ matrix.name }}` from `${{ matrix.bin }}`.

**P4 — `.github/workflows/release.yml`:**
- Trigger: `workflow_dispatch`:
  - `commit_sha`: `type: string`, `required: true`, description: `"Commit SHA to build and release"`
  - `draft`: `type: boolean`, `required: false`, `default: false`, description: `"Create as draft release"`
- Job `prepare` (`ubuntu-latest`):
  - `actions/checkout@v4` with `ref: ${{ inputs.commit_sha }}`, `fetch-depth: 0`.
  - Resolve full SHA (`git rev-parse --verify "${{ inputs.commit_sha }}^{commit}"`).
  - Extract `[workspace.package]` `version` from `Cargo.toml` (Python 3 `tomllib`), validate `^\d+\.\d+\.\d+$`.
  - Verify tag `v${version}` does not exist (`git rev-parse -q --verify "refs/tags/v${version}"` must fail).
  - Outputs: `version`, `tag` (`v${version}`), `sha`.
- Job `build` (`needs: prepare`, matrix over 3 OSes):
  - `windows-latest` (`target_id: windows-x64`, `ext: zip`):
    - `cargo xtask bundle notefy-plugin --release` → zip `target/bundled/Notefy.vst3` and `target/bundled/Notefy.clap` into `dist/Notefy-${tag}-windows-x64-plugins.zip`.
    - `cargo build --release -p notefy-plugin --bin notefy` → zip `target/release/notefy.exe` into `dist/Notefy-${tag}-windows-x64-standalone.zip`.
  - `macos-14` (`target_id: macos-arm64`, `ext: zip`):
    - `cargo xtask bundle notefy-plugin --release` → `(cd target/bundled && zip -r "../../dist/Notefy-${tag}-macos-arm64-plugins.zip" Notefy.vst3 Notefy.clap)`.
    - `cargo build --release -p notefy-plugin --bin notefy` → `zip -j "dist/Notefy-${tag}-macos-arm64-standalone.zip" target/release/notefy`.
  - `ubuntu-latest` (`target_id: linux-x64`, `ext: tar.gz`):
    - `bash scripts/linux-deps.sh`.
    - `cargo xtask bundle notefy-plugin --release` → `tar -czf "dist/Notefy-${tag}-linux-x64-plugins.tar.gz" -C target/bundled Notefy.vst3 Notefy.clap`.
    - `cargo build --release -p notefy-plugin --bin notefy` → `tar -czf "dist/Notefy-${tag}-linux-x64-standalone.tar.gz" -C target/release notefy`.
  - Upload `dist/*` as artifact `release-${{ matrix.target_id }}`.
- Job `release` (`needs: [prepare, build]`, `runs-on: ubuntu-latest`, `permissions: { contents: write }`):
  - Download all `release-*` artifacts into `dist/` (with `merge-multiple: true`).
  - Verify exactly 6 files exist in `dist/`.
  - Run `gh release create "$TAG" dist/* --target "$SHA" --title "Notefy $TAG" --generate-notes` (append `--draft` when `inputs.draft == true`), using `GH_TOKEN: ${{ secrets.GITHUB_TOKEN }}`.

**P5 — `.github/workflows/version-bump.yml`:**
- Trigger: `workflow_dispatch`:
  - `bump`: `type: choice`, `required: true`, `options: [patch, minor, major]`.
- `permissions: { contents: write, pull-requests: write }`.
- Single job `bump` (`ubuntu-latest`):
  - Checkout `main` (`fetch-depth: 0`).
  - Python 3 script parses `[workspace.package]` `version` from `Cargo.toml`, computes next semver `(major, minor, patch)`, rewrites only the `[workspace.package]` `version = "..."` line in `Cargo.toml`.
  - Check `git ls-remote --heads origin "chore/bump-version-v${NEW_VERSION}"` is empty; fail with clear error if branch exists.
  - Install Rust toolchain (`rustup show`) and run `cargo update --workspace` to sync `Cargo.lock` without touching external dependencies.
  - Configure git user `github-actions[bot]`, checkout `-b "chore/bump-version-v${NEW_VERSION}"`, commit `Cargo.toml` and `Cargo.lock` with message `chore(release): bump version to ${NEW_VERSION}`, push origin, and run `gh pr create --base main --head "chore/bump-version-v${NEW_VERSION}" --title "chore(release): bump version to ${NEW_VERSION}" --body "Automated ${BUMP} version bump from ${OLD_VERSION} to ${NEW_VERSION}."`.

### 5. Documentation & Screenshots (P7)

- Regenerate screenshots on Windows using `notefy-ui` preview:
  - `cargo run -p notefy-ui --example preview -- --tab --screenshot docs/preview.png`
  - `cargo run -p notefy-ui --example preview -- --tab --poly --screenshot docs/preview-poly.png`
  - `cargo run -p notefy-ui --example preview -- --tab --standalone --screenshot docs/preview-standalone.png`
- Update `README.md`, `AGENTS.md`, and `openspec/config.yaml` to remove stale macOS-unsupported and Iteration 1 notes and document all new release capabilities.

## Risks / Trade-offs

- **[macOS unsigned binaries trigger Gatekeeper]** → Document `xattr -cr` / right-click Open workaround in `README.md` until Apple Developer signing is added in a future release.
- **[`nih_plug` standalone `initialize()` timing with dummy backend]** → Set `shared.set_standalone(...)` in both `Plugin::initialize()` and `Editor::spawn()` via `GuiContext::plugin_api() == PluginApi::Standalone` so UI always reflects standalone mode even before audio starts.
- **[GitHub Actions PR creation permission]** → `version-bump.yml` requires the repository setting *Settings → Actions → General → Workflow permissions → Allow GitHub Actions to create and approve pull requests*; document this prerequisite in `README.md`.
- **[Large MIDI files blocking UI thread]** → Parsing runs on the existing background `ClipAnalysisJob` worker thread, keeping the GUI thread non-blocking and cancellable.
