# Tasks

## Parallel Execution Plan (Swarm Waves)

- **Wave 1 (run in parallel — zero file overlap):** Sections 1 (P1), 2 (P2), 3 (P3), 4 (P4), 5 (P5)
- **Wave 2 (after P1 & P2 complete):** Section 6 (P6)
- **Wave 3 (after P2 & P6 complete):** Section 7 (P7)
- **Wave 4 (final gate):** Section 8 (Verification & Manual Validation Checkpoint)

---

## 1. Package P1 — Restore MIDI File Parser (`notefy-dsp`, from `origin/Creskendoll/ux-midi-fix` PR #70)

> **Wave 1** | **Depends on:** None | **Owned files:** `crates/notefy-dsp/src/midi.rs`, `crates/notefy-dsp/tests/midi.rs`

- [ ] 1.1 Port `crates/notefy-dsp/src/midi.rs` (SMF Format 0/1 `pub fn midi_bytes_to_events(bytes: &[u8]) -> Result<Vec<NoteEvent>, String>` and its unit tests) from `origin/Creskendoll/ux-midi-fix` (PR #70, commit `6326d17`). Verify with `cargo test -p notefy-dsp midi`.
- [ ] 1.2 Ensure integration tests in `crates/notefy-dsp/tests/midi.rs` cover Format 0 round-trip, Format 1 multi-track with mid-song tempo change, running status + vel-0 Note-Off, unclosed note at track end, and corrupt/SMPTE/Format-2 rejection. Verify all pass via `cargo test -p notefy-dsp --test midi` and `cargo clippy -p notefy-dsp --all-targets -- -D warnings`.

---

## 2. Package P2 — Restore `Open MIDI...` & Add Standalone UI Mode (`notefy-ui`, builds on PR #69)

> **Wave 1** | **Depends on:** None | **Owned files:** `crates/notefy-ui/src/lib.rs`, `crates/notefy-ui/src/tests.rs`, `crates/notefy-ui/examples/preview.rs`

- [ ] 2.1 Port `UiActions::open_midi`, `MenuRects::open_midi`, `"Open MIDI..."` menu item, and `COPY_MIDI_TOOLTIP` in `crates/notefy-ui/src/lib.rs` (and corresponding tests in `crates/notefy-ui/src/tests.rs`) from `origin/Creskendoll/ux-midi-fix` (PR #69, commit `c4110ef`). Add `standalone: bool` (default `false`) to `NotefyViewState` and `pub fn set_standalone(&mut self, standalone: bool)` / `pub fn is_standalone(&self) -> bool` on `NotefyUi`; omit the `Follow Host` button and its preceding separator in `draw_menu_bar` when `state.standalone` is `true`. Verify with `cargo test -p notefy-ui`.
- [ ] 2.2 Add `--standalone` CLI flag to `crates/notefy-ui/examples/preview.rs` (combinable with `--tab`, `--poly`, `--screenshot <path>`) that calls `ui.set_standalone(true)`. Verify compilation with `cargo check -p notefy-ui --examples`.
- [ ] 2.3 Add UI tests in `crates/notefy-ui/src/tests.rs`: `standalone_hides_follow_host_button` (assert `last_menu_rects.follow_host == egui::Rect::NOTHING` and `toggle_follow_host == false`), `daw_mode_shows_follow_host_button`, and verify `open_midi` menu click emits `UiActions::open_midi == true`. Verify with `cargo test -p notefy-ui` and `cargo clippy -p notefy-ui --all-targets -- -D warnings`.

---

## 3. Package P3 — Main-Branch CI Builds (`.github/workflows/ci.yml`)

> **Wave 1** | **Depends on:** None | **Owned files:** `.github/workflows/ci.yml`

- [ ] 3.1 Add `bundle-macos` job (`if: github.ref == 'refs/heads/main'`, `runs-on: macos-14`, `timeout-minutes: 15`) to `.github/workflows/ci.yml` running `cargo xtask bundle notefy-plugin --release` and uploading `target/bundled/**` as artifact `Notefy-macOS`. Verify YAML syntax with `python -c "import yaml; yaml.safe_load(open('.github/workflows/ci.yml'))"` (or PowerShell / `gh` validation).
- [ ] 3.2 Add `standalone` matrix job (`if: github.ref == 'refs/heads/main'`, matrix over `windows-latest`, `macos-14`, `ubuntu-latest`) to `.github/workflows/ci.yml` running `scripts/linux-deps.sh` on Ubuntu, `cargo build --release -p notefy-plugin --bin notefy`, and uploading `Notefy-Standalone-{Windows,macOS,Linux}`. Verify YAML validity and confirm `check` and `bundle-windows` remain ungated on all pushes.

---

## 4. Package P4 — Manual GitHub Release Workflow (`.github/workflows/release.yml`)

> **Wave 1** | **Depends on:** None | **Owned files:** `.github/workflows/release.yml`

- [ ] 4.1 Create `.github/workflows/release.yml` with `workflow_dispatch` inputs `commit_sha` (string, required) and `draft` (boolean, default `false`), plus `prepare` job (`ubuntu-latest`) that checks out `commit_sha`, validates commit existence, reads `[workspace.package].version` from `Cargo.toml` via Python 3 `tomllib`, validates `^\d+\.\d+\.\d+$`, fails if `refs/tags/v${version}` already exists, and outputs `version`, `tag`, `sha`. Verify YAML syntax.
- [ ] 4.2 Add `build` matrix job (`needs: prepare`, `windows-latest`, `macos-14`, `ubuntu-latest`) building `cargo xtask bundle notefy-plugin --release` and `cargo build --release -p notefy-plugin --bin notefy` at `needs.prepare.outputs.sha`, producing the 6 archives (`Notefy-v{version}-{windows-x64,macos-arm64,linux-x64}-{plugins,standalone}.{zip,tar.gz}`), and uploading them as artifacts.
- [ ] 4.3 Add `release` job (`needs: [prepare, build]`, `permissions: { contents: write }`) that downloads all 6 archives, asserts file count == 6, and runs `gh release create "$TAG" dist/* --target "$SHA" --title "Notefy $TAG" --generate-notes` (adding `--draft` when `inputs.draft == true`). Verify YAML syntax and review all expressions/quoting.

---

## 5. Package P5 — Manual Version Bump PR Workflow (`.github/workflows/version-bump.yml`)

> **Wave 1** | **Depends on:** None | **Owned files:** `.github/workflows/version-bump.yml`

- [ ] 5.1 Create `.github/workflows/version-bump.yml` with `workflow_dispatch` choice input `bump` (`patch`, `minor`, `major`), `permissions: { contents: write, pull-requests: write }`, and a `bump` job on `ubuntu-latest` that checks out `main`, computes the next SemVer from `[workspace.package].version` in `Cargo.toml`, updates `Cargo.toml`, checks that `chore/bump-version-v${NEW_VERSION}` does not already exist on origin, runs `cargo update --workspace` to sync `Cargo.lock`, commits `chore(release): bump version to ${NEW_VERSION}`, pushes the branch, and creates a PR against `main` via `gh pr create`. Verify YAML syntax and test the version-calculation snippet locally against sample versions (`0.1.0` -> `0.1.1`, `0.2.0`, `1.0.0`).

---

## 6. Package P6 — Plugin Standalone Mode & MIDI Import (`notefy-plugin`)

> **Wave 2** | **Depends on:** P1, P2 | **Owned files:** `crates/notefy-plugin/src/lib.rs`, `crates/notefy-plugin/src/pipeline.rs`, `crates/notefy-plugin/src/editor.rs`, `crates/notefy-plugin/src/settings.rs`, `crates/notefy-plugin/src/clip.rs`, `crates/notefy-plugin/src/audition.rs`, `crates/notefy-plugin/src/main.rs`

- [ ] 6.1 Add `is_standalone: AtomicBool` (`is_standalone()` / `set_standalone(bool)`) to `AudioShared` in `crates/notefy-plugin/src/pipeline.rs`. In `crates/notefy-plugin/src/lib.rs`, set it in `Plugin::initialize()` via `context.plugin_api() == PluginApi::Standalone`, and return immediately at the top of `NotefyPlugin::capture()` when `self.shared.is_standalone()` is `true` (leaving `mix_audition()` active). Add tests `standalone_skips_live_capture_and_allocates_nothing` and `standalone_still_mixes_audition_alloc_free` in `crates/notefy-plugin/src/lib.rs`. Verify with `cargo test -p notefy-plugin`.
- [ ] 6.2 Update `crates/notefy-plugin/src/settings.rs` `show(ui, params, setter, standalone)` to hide the `Silence Auto-Stop` row when `standalone == true` while keeping the other 7 settings visible. Update `crates/notefy-plugin/src/editor.rs` to also propagate `context.plugin_api() == PluginApi::Standalone` into `AudioShared` in `Editor::spawn`, call `state.ui.set_standalone(standalone)`, pass `standalone` to `settings::show`, and ignore `actions.toggle_follow_host` in standalone mode. Add tests `standalone_hides_silence_auto_stop_in_settings` and `daw_mode_keeps_silence_auto_stop_in_settings` in `crates/notefy-plugin/src/settings.rs`. Verify with `cargo test -p notefy-plugin settings`.
- [ ] 6.3 Port MIDI import and synth audition from `origin/Creskendoll/ux-midi-fix` (PR #71 `6ceb8ae` and PR #72 `aebac21`) into `crates/notefy-plugin/src/audition.rs`, `crates/notefy-plugin/src/editor.rs`, `crates/notefy-plugin/src/pipeline.rs`, and `crates/notefy-plugin/src/pipeline/tests.rs` (`DialogKind::OpenMidi`, `is_midi_path`, `load_midi_bytes`, `load_midi_path`, `UiPipeline::load_midi_events`, drag-and-drop `.mid`/`.midi` routing, and isolated synth auditioning). Verify all existing and ported tests pass with `cargo test -p notefy-plugin` and `cargo clippy -p notefy-plugin --all-targets -- -D warnings`.

---

## 7. Package P7 — Documentation & Screenshots

> **Wave 3** | **Depends on:** P2, P6 | **Owned files:** `README.md`, `docs/*.png`, `AGENTS.md`, `openspec/config.yaml`

- [ ] 7.1 Regenerate screenshots in `docs/`:
  - `cargo run -p notefy-ui --example preview -- --tab --screenshot docs/preview.png`
  - `cargo run -p notefy-ui --example preview -- --tab --poly --screenshot docs/preview-poly.png`
  - `cargo run -p notefy-ui --example preview -- --tab --standalone --screenshot docs/preview-standalone.png`
  Verify all 3 PNG files exist and are `>= 10 KB`.
- [ ] 7.2 Update `README.md` with up-to-date features (monophonic/polyphonic 1–8 voices, Guitar Tab + custom instruments/tunings, audio & MIDI file import, MIDI export/copy, click-to-audition, standalone mode with no live recording), GitHub Releases download section, macOS Apple Silicon VST3/CLAP install paths + Gatekeeper `xattr -cr` note, embedded `docs/preview.png`, `docs/preview-poly.png`, and `docs/preview-standalone.png`, and maintainer release/version-bump workflow instructions. Remove stale "Iteration 1" and "macOS: not supported yet" statements. Verify all `docs/*.png` links in `README.md` resolve on disk.
- [ ] 7.3 Update platform notes in `AGENTS.md` and `openspec/config.yaml` to reflect that macOS Apple Silicon (`aarch64-apple-darwin`) CI/release builds are now supported (built on `main` and release workflows; primary dev/FL Studio testing remains Windows). Verify no stale "macOS is not currently supported" lines remain.

---

## 8. Verification & Manual Validation Checkpoint

- [ ] 8.1 `[AGENT]` Run full workspace checks on Windows:
  - `cargo fmt --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - `powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1`
  - `cargo build --release -p notefy-plugin --bin notefy`
  - `cargo xtask bundle notefy-plugin --release`
- [ ] 8.2 `[USER]` Launch standalone `target/release/notefy.exe` on Windows: confirm `Follow Host` and `Silence Auto-Stop` are hidden, no live mic recording occurs, dragging/opening a `.wav` and a `.mid` file renders notes on piano roll + Guitar Tab, and clicking a note plays audition audio.
- [ ] 8.3 `[USER]` Load `target/bundled/Notefy.vst3` in FL Studio: confirm `Follow Host` and `Silence Auto-Stop` are visible and functional, live recording works, and opening/dropping a `.mid` file renders notes with synth auditioning.
- [ ] 8.4 `[USER]` On GitHub, enable *Settings → Actions → General → Workflow permissions → Allow GitHub Actions to create and approve pull requests*, then test-run `version-bump.yml` (`patch`) and `release.yml` (`draft: true`) on a commit SHA to verify PR creation, 6 release archives, and auto-generated release notes.

---

## Definition of Done

Per root `AGENTS.md`:
1. Every `[AGENT]` task checkbox above is ticked (and remaining `[USER]` manual tests are listed in the final report).
2. All workspace checks pass cleanly on the branch:
   - `cargo fmt --check`
   - `cargo clippy --workspace --all-targets -- -D warnings`
   - `cargo test --workspace`
   - `scripts/check-isolation.ps1` (Windows) / `scripts/check-isolation.sh` (Linux)
3. Final report lists: files changed, verification performed, and remaining `[USER]` manual tests.
