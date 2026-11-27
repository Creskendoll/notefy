# Tasks: p3a-host-parameters

> Read `openspec/PLAN.md`, `openspec/CONTRACTS.md` §7 and `p3a/design.md` first. Branch `p3a-host-parameters` from tag `checkpoint-2`. Touch only `crates/notefy-plugin/src/{params,settings,lib,editor}.rs`.

## 1. Parameters

- [x] 1.1 Extend `params.rs`: `NotefyParams` with the six parameters (IDs/ranges/defaults/units exactly as the design table), `AccidentalStyleParam` mirror enum + `From` conversions.
- [x] 1.2 Unit tests: `param_ids_defaults_ranges_are_stable`, `accidental_enum_roundtrip`, `tracker_config_from_params`, `params_state_roundtrip` (serialize/deserialize incl. `editor_state` size).

## 2. Wiring & Settings Panel

- [x] 2.1 Audio thread: `detector.set_noise_gate_db(params.noise_gate_db.value())` once per `process()`, and right after `prepare()` in `initialize()`.
- [x] 2.2 UI thread: `settings::tracker_config(&params)` → `tracker.set_config` when changed; `window_sec` into `VisualizerSnapshot`; remove p2's plugin-local style state.
- [x] 2.3 `settings.rs`: collapsible Settings panel with `ParamSlider`s; `editor.rs`: render it below `NotefyUi::show`; apply `UiActions.toggle_accidental_style` via `ParamSetter` (`begin_set_parameter` / `set_parameter` / `end_set_parameter`).
- [x] 2.4 Verify and test lifecycle: factor testable helpers; test that `initialize()` after `set_noise_gate` keeps the gate; editor close/reopen path (p2's `reset_epoch`/`just_opened` logic) still passes its unit tests.

## 3. Final Checkpoint — Automated

- [x] 3.1 `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `scripts/check-isolation.sh`, `cargo xtask bundle notefy-plugin --release`.

## 4. Final Checkpoint — Manual

- [ ] 4.1 **[AGENT, needs display, optional]** Standalone: move each slider, verify HUD/timeline reaction (e.g. a4 432 shows `A4` ≈ 0 c for a 432 Hz generated tone). *(Skipped in automated worker run; covered by unit tests.)*
- [ ] 4.2 **[USER, FL Studio on Windows/macOS]** Change `A4 Reference` to 432, `Noise Gate`, `Accidentals` to Flats (via HUD button and via panel), resize the window to something large, close/reopen the window, save the `.flp`, quit FL Studio, reopen the project: all settings and the window size persist. Verify that automation (right-click param → create automation clip) works for the six parameters and that buffer sizes 64–4096 cause no glitches.

## 5. Definition of Done

- [ ] 5.1 Final report per `PLAN.md` protocol item 5; tag `checkpoint-final` after p3b is also merged. *(Final report provided in PR & worker_done; `checkpoint-final` tag awaits p3b merge + user 4.2 sign-off.)*
