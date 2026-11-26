# Proposal: P3B — Documentation, CI & Cross-Platform Packaging

- **Read first:** `openspec/PLAN.md`, `openspec/CONTRACTS.md` (§1 toolchain/system packages/bundler)
- **Depends on:** `p2-plugin-integration` (start from tag `checkpoint-2`)
- **Parallelizable with:** `p3a-host-parameters`
- **Owned Crates / Files:** `README.md`, `.github/workflows/ci.yml`, (optionally `docs/*.md`). **No Rust source or `Cargo.toml` changes** (zero overlap with p3a).

## Why
Developers, future agents (including Iteration 2 guitar-tab work), and the user need accurate docs for building, testing, bundling `Notefy.vst3` and installing it in FL Studio and other DAWs. The dev box is now Windows, so FL Studio can run locally; **CI that builds and publishes bundles for all supported OSes remains part of the delivery** (user decision D4), with Linux kept for CI/other hosts rather than primary dev.

## What Changes
- Root `README.md`: overview, Iteration 1 vs. 2 scope, supported range/limitations (monophonic, A0–C7), crate architecture, commands (tests, `gen_test_wav`/`analyze_wav`, preview, standalone with the verified platform backend flags, bundling), FL Studio install + scan steps, other DAWs (Reaper/Ableton/CLAP), license (GPL-3.0-or-later), troubleshooting.
- `.github/workflows/ci.yml`: matrix `ubuntu-latest`, `windows-latest`, `macos-latest`: install Linux system packages on the Linux job (from `scripts/linux-deps.sh`), `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `scripts/check-isolation.sh` (Linux only), `cargo xtask bundle notefy-plugin --release`, upload `target/bundled/*` as artifacts `Notefy-<os>`.

**Out of Scope:**
- Plugin Rust source changes (`p3a`), code signing / notarization / installers (macOS Gatekeeper warning is documented, not solved).
- Cross-compiling binaries for another OS (not a supported workflow; use CI or build natively).
- Release publishing automation (tags/GitHub Releases) — later.

## Capabilities

### New Capabilities
- `build-and-install-docs`: Verified cross-platform build, bundling, standalone-testing and FL Studio installation documentation.
- `ci-bundles`: GitHub Actions workflow producing tested VST3/CLAP bundles per OS.

## Impact
- Adds `README.md` and `.github/workflows/ci.yml`.
