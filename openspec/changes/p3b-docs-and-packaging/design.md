# Design: P3B — Documentation, CI & Packaging

## Context
Runs in parallel with `p3a-host-parameters` after `p2-plugin-integration`. Touches only documentation/CI files so there is zero merge conflict with `p3a`.

## Goals / Non-Goals

**Goals:**
- Accurate, copy-pasteable commands **verified by actually running them** (Windows, primary dev machine), and by CI (all OSes).
- Clear FL Studio VST3 scan/install instructions and DAW-agnostic portability notes.
- CI artifacts so the user can test on a Windows/macOS FL Studio machine without a local Rust toolchain.

**Non-Goals:** modifying Rust code, signing/notarizing, release automation.

## Decisions

### README structure
Quickstart → Test material & CLI (`gen_test_wav`, `analyze_wav`, `--notes`) → UI preview → Standalone (verified platform backend flags from `main.rs` header) → Building bundles (Windows primary; Linux/macOS native; output `target/bundled/Notefy.vst3`, `Notefy.clap`) → Installing in FL Studio → Other DAWs → Architecture (crate diagram, threading model summary pointing to `openspec/CONTRACTS.md`) → Limitations (monophonic, A0–C7, latency, audio-time scrolling) → Iteration 2 roadmap (guitar tabs) → License.

### FL Studio install instructions (document exactly)
- Windows: copy `Notefy.vst3` (a folder) into `C:\Program Files\Common Files\VST3\`. macOS: `/Library/Audio/Plug-Ins/VST3/` (or `~/Library/Audio/Plug-Ins/VST3/`). Linux (other hosts, e.g. Reaper): `~/.vst3/`.
- FL Studio: *Options → Manage plugins* (Plugin Manager) → add the VST3 folder if needed → **Find installed plugins** / *Start scan*. Add Notefy as an **effect in a Mixer insert slot** (it is an `Fx|Analyzer`, it will not appear as a generator in the Channel rack). Verify the plugin is listed as VST3.
- macOS: unsigned bundles may be quarantined — document `xattr -dr com.apple.quarantine Notefy.vst3`.
- State clearly what was verified (Windows commands) vs. what the author could not verify (FL Studio specifics) — do not invent menu names; mark uncertain steps with "(menu names vary by FL Studio version)".

### CI workflow
- Triggers: `push`, `pull_request`. Cache: `Swatinem/rust-cache`. Toolchain from `rust-toolchain.toml` (`dtolnay/rust-toolchain` or `rustup show`).
- Linux job installs packages from `scripts/linux-deps.sh`; Windows/macOS need nothing extra for nih-plug.
- Steps in order: fmt → clippy → test → (Linux) isolation script → bundle → `actions/upload-artifact` of `target/bundled/**` named `Notefy-${{ runner.os }}`.
- The workflow cannot be run locally; validate YAML syntax (`python3 -c "import yaml…"` or `actionlint` if available) and mirror the exact commands locally on Windows.

## Risks / Trade-offs
- **README drift:** the verification task re-runs every documented command.
- **CI cost/time:** first build on 3 OSes is slow; caching mitigates.
- **GitHub Actions verification:** CI runs on GitHub once pushed to `origin` (`Creskendoll/notefy`), so the workflow's green run across all three OSes is verified after pushing.
