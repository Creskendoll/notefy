# Proposal: P3A — Host Parameters & Settings Panel

- **Read first:** `openspec/PLAN.md`, `openspec/CONTRACTS.md` (§7 defaults/ranges table), `p2-plugin-integration/design.md`
- **Depends on:** `p2-plugin-integration` (start from tag `checkpoint-2`)
- **Parallelizable with:** `p3b-docs-and-packaging`
- **Owned Crates / Files:** `crates/notefy-plugin/src/{params,settings,lib,editor}.rs`. **`notefy-ui` is not touched** (the Settings panel needs `nih_plug`'s `ParamSetter`/`ParamSlider`, which `notefy-ui` must not depend on).

## Why
Users need to tune Notefy's sensitivity (`Noise Gate`, `Min Confidence`, `A4 Reference`, `Min Note Duration`, `Timeline Window`, `Accidental Style`) and have those settings saved in host projects/presets (FL Studio `.flp`), with window-size persistence and clean lifecycle behaviour.

## What Changes
- Extend `NotefyParams` (created in p0 with `editor_state`) with six parameters (exact IDs, ranges, defaults in `design.md`).
- `settings.rs`: collapsible "Settings" panel rendered by the plugin **below/over** `NotefyUi::show` using `nih_plug_egui::widgets::ParamSlider`; mapping functions `params → TrackerConfig` and `params → window_sec`.
- Wire params: `noise_gate_db` → detector (audio thread, each block), tracker settings + `a4_hz` + style + `timeline_window_sec` → UI thread (`UiPipeline::config`, `VisualizerSnapshot.window_sec`). The HUD `#`/`b` button now changes the **parameter** through `ParamSetter`, replacing p2's plugin-local style state.
- Persistence verification: window size via `#[persist = "editor-state"]` (already present), params via host state.

**Out of Scope:**
- Guitar tab mapping (Iteration 2), README (`p3b`), parameter automation UX polish, `release_hang_ms`/`hysteresis_cents` as parameters (stay at defaults in v1).

## Capabilities

### New Capabilities
- `plugin-parameters`: Host-persisted `nih-plug` parameters for gating, tracking sensitivity, tuning reference, accidental style and timeline length, editable from a collapsible Settings panel.
- `daw-lifecycle`: Clean `initialize()`/`reset()`/block-size handling, and window-size persistence across editor close/reopen and project reload.

## Impact
- Modifies `crates/notefy-plugin/` only.
