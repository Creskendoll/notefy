# Tasks

> **Multi-Agent Parallel Execution Plan**
> - **Wave 1 (Foundation — Stream A, `notefy-dsp`)**: Sections **1** and **2**. Must merge/complete first so `notefy-dsp::tab` types and `InstrumentAction` are fixed.
> - **Wave 2 (Parallel — 2 independent agents, zero overlapping files)**:
>   - **Stream B (`notefy-ui`)**: Section **3** (`crates/notefy-ui/**` only).
>   - **Stream C (`notefy-plugin` store & params)**: Section **4** (`crates/notefy-plugin/src/{instruments.rs, params.rs, lib.rs}` only).
> - **Wave 3 (Integration & Verification — Stream D, after B & C)**: Sections **5**, **6**, and **7** (`crates/notefy-plugin/src/editor.rs` + full workspace checks).

## 1. Wave 1 / Stream A — Built-in Instrument Presets & Solver Cap (`notefy-dsp`)

- [ ] 1.1 In `crates/notefy-dsp/src/tab.rs`, add constants (`MIN_STRINGS = 1`, `MAX_STRINGS = 12`, `MIN_STRING_MIDI = 21`, `MAX_STRING_MIDI = 108`, `MIN_MAX_FRET = 1`, `MAX_MAX_FRET = 36`, `MAX_INSTRUMENT_NAME_LEN = 64`, `MAX_ENUMERATED_VOICINGS = 2048`, and `BUILTIN_*_ID` constants), add built-in constructors `guitar_7_standard()`, `guitar_8_standard()`, `bass_4_standard()`, `bass_5_standard()`, `ukulele_4_standard()`, `mandolin_4_standard()`, plus `default_string_label(midi, style)`, `from_strings(name, strings, max_fret)`, and `suggested_next_string_midi(strings)` on `InstrumentProfile`; add unit tests `all_builtin_profiles_match_standard_tunings` and `custom_string_labels_and_suggestions` in `crates/notefy-dsp/src/tab.rs` and verify with `cargo test -p notefy-dsp tab::tests`.
- [ ] 1.2 In `crates/notefy-dsp/src/tab/solver.rs`, cap `backtrack()` recursion once `out.len() >= MAX_ENUMERATED_VOICINGS` (`2048`); in `crates/notefy-dsp/tests/tab_solver.rs`, add integration tests `ukulele_reentrant_tuning_places_open_g4_and_omits_bass`, `bass_4_string_caps_chord_and_places_low_e1`, and `guitar_8_string_dense_chord_places_low_fsharp1_within_cap`, then verify with `cargo test -p notefy-dsp --test tab_solver`.

## 2. Wave 1 / Stream A — Pure-`std` Instrument Library & JSON Codec (`notefy-dsp`)

- [ ] 2.1 Create `crates/notefy-dsp/src/tab/library.rs` (exported via `pub mod library;` and re-exported from `crates/notefy-dsp/src/tab.rs`) implementing `InstrumentEntry`, `InstrumentError`, `InstrumentAction`, `InstrumentLibrary` (`builtin_entries`, `new`, `all_entries`, `custom_entries`, `active_id`, `find`, `active_entry`, `select`, `save_new`, `update_custom`, `rename_custom`, `delete_custom`), and `ActiveInstrumentSnapshot` (`from_entry`, `to_profile`); add unit tests `library_crud_and_builtin_protection` and `library_validation_rejects_bad_inputs` and verify with `cargo test -p notefy-dsp tab::library`.
- [ ] 2.2 In `crates/notefy-dsp/src/tab/library.rs`, implement the zero-dependency JSON codec (`InstrumentLibrary::to_json`, `InstrumentLibrary::from_json_lossy`, `ActiveInstrumentSnapshot::to_json`, `ActiveInstrumentSnapshot::from_json`) using schema `version: 1`; add unit tests `library_json_roundtrip_with_escapes`, `library_json_lossy_handles_corrupt_and_partial_entries`, and `active_snapshot_json_roundtrip`, then verify with `cargo test -p notefy-dsp tab::library` and `powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1`.

## 3. Wave 2 / Stream B (Parallel) — Tab Header Selector, String Editor & Preview (`notefy-ui`)

- [ ] 3.1 In `crates/notefy-ui/src/lib.rs`, re-export `pub use notefy_dsp::tab::InstrumentAction;`, add `pub instrument_action: Option<InstrumentAction>` to `UiActions`, add `instrument_entries`, `active_instrument_id`, `instrument_editor_open`, and `instrument_editor` fields to `NotefyViewState`, and add `NotefyUi::set_instrument_state(entries, active_id, working_profile)`; in `crates/notefy-ui/src/tab.rs`, add `TabCache::set_profile(&mut self, profile: InstrumentProfile)` and include `(profile.strings.len() as u64).to_le_bytes()` in `fingerprint()`; add unit test `tab_cache_recomputes_on_profile_change` in `crates/notefy-ui/src/tab/tests.rs` and verify with `cargo test -p notefy-ui tab_cache_recomputes_on_profile_change`.
- [ ] 3.2 In `crates/notefy-ui/src/tab.rs`, render the instrument selector `ComboBox` (7 built-in presets, separator, custom entries, `*` suffix when working profile differs from saved entry) and `Tune` toggle button in the expanded Tab header row (keeping all controls within `480 px` minimum window width); emit `InstrumentAction::Select { id }` on selection and immediately update `TabCache`; add unit test `selecting_instrument_updates_profile_and_recomputes_tabs` in `crates/notefy-ui/src/tab/tests.rs` and verify with `cargo test -p notefy-ui selecting_instrument`.
- [ ] 3.3 Create `crates/notefy-ui/src/tab/editor.rs` implementing `StringEditorState` and the `"Instrument & Strings"` `egui::Window` overlay (per-string number, accidental-aware pitch label, `-`/`+` semitone buttons clamped to `21..=108`, `×` remove button disabled at 1 string, `+ Add String` button disabled at 12 strings using `suggested_next_string_midi`, live `TabCache` update + `InstrumentAction::EditWorking`, plus `Save` / `Save As...` / `Rename` / `Delete` / `Reset` flows with inline name `TextEdit` and inline validation errors); add unit tests `string_editor_add_remove_and_pitch_bounds`, `string_editor_save_as_rename_delete_actions`, and `string_editor_rejects_empty_and_duplicate_names` in `crates/notefy-ui/src/tab/tests.rs`, then verify with `cargo test -p notefy-ui`.
- [ ] 3.4 In `crates/notefy-ui/examples/preview.rs`, wire an in-memory `InstrumentLibrary` and `working_profile` to `NotefyUi::set_instrument_state` and handle `actions.instrument_action` so standalone preview exercises all built-in presets, custom instrument CRUD, and live tab recalculation; verify compilation with `cargo check -p notefy-ui --examples`.

## 4. Wave 2 / Stream C (Parallel) — Disk Persistence & DAW Project State (`notefy-plugin`)

- [ ] 4.1 In `crates/notefy-plugin/src/params.rs`, add `#[persist = "tab-instrument"] pub tab_instrument: parking_lot::RwLock<String>` to `NotefyParams` (initialized to empty `String`, keeping `param_map().len() == 11`); update `params_state_roundtrip` in `crates/notefy-plugin/src/params.rs` to assert `tab_instrument` round-trips through `serialize_fields` / `deserialize_fields`, and verify with `cargo test -p notefy-plugin params`.
- [ ] 4.2 Create `crates/notefy-plugin/src/instruments.rs` (exported via `pub mod instruments;` in `crates/notefy-plugin/src/lib.rs`) implementing `default_config_path()` (`%APPDATA%\Notefy\instruments.json` on Windows, `$XDG_CONFIG_HOME/notefy/instruments.json` or `~/.config/notefy/instruments.json` on Linux) and `InstrumentStore` (`load`, `save_to_disk` using atomic temp-file + rename, `apply_action`, `entries`, `active_id`, `working_profile`, `active_snapshot`, `revision`); add unit tests `store_persists_custom_instruments_across_reload`, `store_restores_daw_snapshot_when_custom_id_missing`, and `store_handles_missing_and_corrupt_files` using temp directories, and verify with `cargo test -p notefy-plugin instruments`.

## 5. Wave 3 / Stream D — Plugin Editor Integration (`notefy-plugin`)

- [ ] 5.1 In `crates/notefy-plugin/src/editor.rs`, add `instruments: InstrumentStore` and `last_instrument_rev: u64` to `EditorUserState`, initialize via `InstrumentStore::load(instruments::default_config_path(), &params.tab_instrument.read())`, sync `state.ui.set_instrument_state(...)` when `revision` changes (and on initial frame), and dispatch `actions.instrument_action` through `state.instruments.apply_action(action, &state.params.tab_instrument)`; add unit test `editor_instrument_action_updates_store_and_persisted_param` in `crates/notefy-plugin/src/editor.rs` and verify with `cargo test -p notefy-plugin editor`.

## 6. Manual Validation Checkpoint

- [ ] 6.1 [AGENT] Run full workspace checks: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1`, and `cargo xtask bundle notefy-plugin --release`.
- [ ] 6.2 [AGENT] Run `cargo run -p notefy-ui --example preview -- --poly --tab` (or `--screenshot`) and verify the Tab header displays the instrument selector and `Tune` button cleanly without clipping at default (`900x520`) and minimum (`480x300`) sizes.
- [ ] 6.3 [USER] In FL Studio on Windows: (a) expand Guitar Tab and switch through all 7 built-in defaults (6/7/8-string guitar, 4/5-string bass, ukulele, mandolin) confirming string count, labels, and recalculated fret badges; (b) open `Tune`, add/remove strings and change notes, confirm live tab recalculation; (c) save as a custom instrument, rename it, close & reopen FL Studio / Notefy, and confirm it persists in the list while the built-in preset remains standard; (d) save & reload an FL Studio project with a custom tuning and confirm the project recalls that tuning; (e) delete the custom instrument and confirm it disappears and falls back to 6-string guitar.

## 7. Definition of Done

- [ ] 7.1 Every task checkbox above is ticked, all `AGENTS.md` workspace checks (`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `scripts/check-isolation.ps1`) pass with zero warnings, and `process()` remains allocation-, lock-, and I/O-free.

## Workflow follow-up

- Create a pull request with the OpenSpec planning artifacts for review.
- After implementation and review complete, archive the change with `/openspec-archive-change`.
