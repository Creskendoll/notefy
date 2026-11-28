# Tasks: Guitar Tab Visualization

## Parallelization & Blocker Map

Multiple coding agents can implement this change concurrently by following the waves below. Within each parallel wave, tracks own **strictly disjoint files** so they can run on separate branches/worktrees without merge conflicts.

| Wave | Track / Section | Blocked By | Can Run In Parallel With | Owned Files |
|------|-----------------|------------|--------------------------|-------------|
| Wave 1 | **1. Tab Data Contract (`notefy-dsp`)** | None | None (foundation) | `crates/notefy-dsp/src/tab.rs`, `crates/notefy-dsp/src/lib.rs` |
| Wave 2 | **2. Multi-Variant Solver (`notefy-dsp`)** | Section 1 | Sections 3, 4 | `crates/notefy-dsp/src/tab/solver.rs`, `crates/notefy-dsp/tests/tab_solver.rs`, `crates/notefy-dsp/src/tab.rs` (1-line dispatch) |
| Wave 2 | **3. Tab Visualizer UI (`notefy-ui`)** | Section 1 | Sections 2, 4 | `crates/notefy-ui/src/tab.rs`, `crates/notefy-ui/src/theme.rs`, `crates/notefy-ui/src/lib.rs`, `crates/notefy-ui/src/tests.rs` |
| Wave 2 | **4. Host Params & Settings (`notefy-plugin`)** | Section 1 | Sections 2, 3 | `crates/notefy-plugin/src/params.rs`, `crates/notefy-plugin/src/settings.rs` |
| Wave 3 | **5. Plugin Editor Wiring (`notefy-plugin`)** | Sections 3, 4 | Section 6 | `crates/notefy-plugin/src/editor.rs` |
| Wave 3 | **6. Standalone Preview (`notefy-ui`)** | Sections 2, 3 | Section 5 | `crates/notefy-ui/examples/preview.rs` |
| Wave 4 | **7. Verification & Manual Validation** | Sections 5, 6 | None | Workspace-wide read-only verification |

---

## 1. Wave 1 — Tab Data Contract (`notefy-dsp`)

> **Blocker for:** Sections 2, 3, and 4. Merge this section first so Wave 2 agents share identical types.

- [ ] 1.1 Create `crates/notefy-dsp/src/tab.rs` defining `MAX_TAB_VARIANTS` (`3`), `MAX_CLUSTER_FRETS` (`5`), `CHORD_WINDOW_SEC` (`0.030`), `OVERLAP_TOLERANCE_SEC` (`0.015`), `InstrumentProfile` (with `guitar_6_standard()`, `playable_midi_range()`, `positions_for_midi(midi)`), `TabNote`, `TabVariant`, `TabArrangement`, and `pub fn generate_tab_variants(events: &[crate::NoteEvent], profile: &InstrumentProfile) -> TabArrangement` (stubbed to return `TabArrangement::default()` until Section 2 lands). Re-export `pub mod tab;` in `crates/notefy-dsp/src/lib.rs`. Verify with unit tests in `crates/notefy-dsp/src/tab.rs`: `guitar_6_standard_bounds` and `positions_for_midi_all_strings` passing via `cargo test -p notefy-dsp tab::tests`.

---

## 2. Wave 2 — Multi-Variant Clustering Solver (`notefy-dsp`)

> **Blocked by:** Section 1. **Parallel with:** Sections 3 and 4.

- [ ] 2.1 Create `crates/notefy-dsp/src/tab/solver.rs` implementing input sanitization (skip non-finite `start_sec`, clamp `end_sec >= start_sec`, filter to `playable_midi_range()`, track `omitted_count`), chronological sorting by `(start_sec, id)`, and `CHORD_WINDOW_SEC` (`0.030 s`) chord grouping with priority sorting (`confidence` desc, `midi` asc, `id` asc) and `> strings.len()` truncation. Wire `generate_tab_variants` in `crates/notefy-dsp/src/tab.rs` to call `solver::solve`. Verify with `cargo test -p notefy-dsp`.
- [ ] 2.2 Implement injective chord voicing enumeration (preferring `fretted_span <= 5`, capped at `MAX_CHORD_CANDIDATES = 64`, dropping lowest-priority note on unresolvable same-string collisions and incrementing `omitted_count`) and the 3-zone (`Head`, `Mid`, `Body`) Viterbi DP solver with exact cost weights (`W_ZONE = 4.0`, `W_SPAN = 1.5`, `W_STRETCH = 8.0`, `W_OPEN_HIGH = 2.0`, `W_JUMP = 1.0`, `W_CLUSTER_BREAK = 3.0`, `W_STRING_JUMP = 0.25`, `W_STRING_CLASH = 12.0`, speed factors `2.0x / 1.5x / 1.0x`), deduplication, and ascending `(mean_fret, median_fret, first_fret)` sorting in `crates/notefy-dsp/src/tab/solver.rs`. Verify with `cargo test -p notefy-dsp`.
- [ ] 2.3 Add integration test suite `crates/notefy-dsp/tests/tab_solver.rs` covering every requirement in `specs/tab-generation/spec.md`:
  - `empty_and_hostile_inputs_never_panic`
  - `out_of_range_notes_omitted_and_counted`
  - `every_placed_note_matches_open_plus_fret`
  - `simultaneous_chord_uses_distinct_strings`
  - `more_than_six_simultaneous_notes_truncates_and_counts_omitted`
  - `same_string_conflict_omits_lower_confidence_note`
  - `pentatonic_run_clusters_within_five_frets`
  - `wide_range_jump_e2_to_e6_places_both_notes`
  - `mid_register_melody_produces_ordered_deduped_variants_head_to_body`
  - `single_position_low_e2_deduplicates_to_one_variant`
  - `deterministic_output_across_calls`
  - `custom_four_string_bass_and_seven_string_guitar_profiles`
  Verify all pass with `cargo test -p notefy-dsp --test tab_solver`.

---

## 3. Wave 2 — Tab Visualizer UI (`notefy-ui`)

> **Blocked by:** Section 1. **Parallel with:** Sections 2 and 4. (Unit tests in this section construct synthetic `TabArrangement` fixtures where needed so they do not depend on Section 2.)

- [ ] 3.1 Add layout constants (`TAB_PANEL_HEIGHT = 148.0`, `TAB_HEADER_HEIGHT = 24.0`, `TAB_MAX_HEIGHT_FRAC = 0.45`, `TAB_BADGE_MIN_WIDTH = 18.0`, `TAB_BADGE_HEIGHT = 15.0`) to `crates/notefy-ui/src/theme.rs`. Add `toggle_tab: bool` and `select_tab_variant: Option<usize>` to `UiActions`, and add `set_show_tab`, `show_tab`, `set_tab_variant`, `tab_variant` methods + `Tab` top-bar `selectable_label` button in `crates/notefy-ui/src/lib.rs`. Verify existing UI tests still pass via `cargo test -p notefy-ui`.
- [ ] 3.2 Create `crates/notefy-ui/src/tab.rs` implementing:
  - `TabCache` (64-bit FNV-1a fingerprint over `events.len()`, `(id, midi, start_sec.to_bits())`, and `profile`, with `#[cfg(test)] pub(crate) fn recompute_count(&self) -> usize`).
  - Pure geometry helpers (`panel_height(avail_h)`, `string_y(string_idx, string_count, staff_rect)`).
  - `show(ui, snapshot, state, render_now, actions)` rendering: 1 px top divider, `24 px` header (`"Guitar Tab"`, variant buttons `"1"`..`"3"` for `0..variants.len()` with out-of-bounds fallback to `0`, and `"{n} out of range"` amber badge when `omitted_count > 0`), `48 px` left gutter with string labels (`e`, `B`, `G`, `D`, `A`, `E`), 6 horizontal string lines (`theme::GRID`), playhead line (`theme::ACCENT`), and fret-number badges aligned via `timeline::time_to_x` with active/inactive/clicked styling, hover tooltip (`"{label} · String {n} ({str_label}) · Fret {f} · {t:.2}s"`), and left-click `actions.audition_note`.
  Wire vertical split in `NotefyUi::show` (`crates/notefy-ui/src/lib.rs`) so `timeline::show` runs first (updating `view_start_sec`/`view_span_sec`) and `tab::show` renders immediately beneath it in the same frame. Verify with `cargo test -p notefy-ui`.
- [ ] 3.3 Add unit & headless egui tests in `crates/notefy-ui/src/tests.rs` (or `crates/notefy-ui/src/tab.rs` `#[cfg(test)]` module) covering every requirement in `specs/tab-visualizer/spec.md`:
  - `tab_panel_hidden_by_default_and_top_bar_button_emits_toggle`
  - `tab_panel_clamps_height_at_minimum_window_size_480x300`
  - `tab_panel_aligns_horizontally_with_timeline_canvas_and_note_x`
  - `tab_variant_selector_emits_select_action_and_clamps_out_of_bounds`
  - `tab_out_of_range_badge_shown_only_when_omitted_nonzero`
  - `tab_empty_and_hostile_10k_events_render_without_panic`
  - `tab_fret_badge_click_emits_audition_note`
  - `tab_cache_reuses_arrangement_when_events_unchanged`
  Verify all pass with `cargo test -p notefy-ui`.

---

## 4. Wave 2 — Host Params & Settings (`notefy-plugin`)

> **Blocked by:** Section 1. **Parallel with:** Sections 2 and 3.

- [ ] 4.1 Add `#[id = "show_tab"] pub show_tab: BoolParam` (name `"Show Guitar Tab"`, default `false`) and `#[id = "tab_variant"] pub tab_variant: IntParam` (name `"Tab Variation"`, `IntRange::Linear { min: 1, max: 3 }`, default `1`) to `NotefyParams` in `crates/notefy-plugin/src/params.rs`. Update `param_ids_defaults_ranges_are_stable` (asserting 11 params and verifying `"show_tab"` and `"tab_variant"`) and `params_state_roundtrip` in `crates/notefy-plugin/src/params.rs`. Verify with `cargo test -p notefy-plugin params::tests`.
- [ ] 4.2 Add a `"Show Guitar Tab"` checkbox bound to `params.show_tab` via `ParamSetter` in `crates/notefy-plugin/src/settings.rs` right below `"Show Confidence Meter"`. Verify compilation and unit tests via `cargo test -p notefy-plugin settings::tests`.

---

## 5. Wave 3 — Plugin Editor Wiring (`notefy-plugin`)

> **Blocked by:** Sections 3 and 4. **Parallel with:** Section 6.

- [ ] 5.1 Wire `params.show_tab` and `params.tab_variant` into `state.ui.set_show_tab(...)` / `state.ui.set_tab_variant(...)` before `state.ui.show(...)` and handle `actions.toggle_tab` and `actions.select_tab_variant` via `ParamSetter` (with safe `clamp(1, 3)`) in `crates/notefy-plugin/src/editor.rs`. Add a unit test verifying `tab_variant` index mapping (`1..=3` <-> `0..3`) and out-of-range clamping. Verify with `cargo test -p notefy-plugin`.

---

## 6. Wave 3 — Standalone Preview (`notefy-ui`)

> **Blocked by:** Sections 2 and 3. **Parallel with:** Section 5.

- [ ] 6.1 Update `crates/notefy-ui/examples/preview.rs` to hold `show_tab: bool` and `tab_variant: usize`, handle `UiActions::toggle_tab` and `UiActions::select_tab_variant`, bind keyboard `T` to toggle the tab panel, and accept a `--tab` CLI flag (combinable with `--poly` and `--screenshot <path>`). Verify compilation and run `cargo run -p notefy-ui --example preview -- --tab --screenshot target/tab_preview.png` (`[AGENT]`).

---

## 7. Wave 4 — Verification & Manual Validation Checkpoint

> **Blocked by:** Sections 5 and 6.

- [ ] 7.1 `[AGENT]` Run full automated workspace verification suite:
  - `cargo fmt --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - `pwsh -File scripts/check-isolation.ps1`
- [ ] 7.2 `[AGENT]` Capture and visually inspect standalone preview screenshots with both monophonic and polyphonic guitar tab enabled (`cargo run -p notefy-ui --example preview -- --tab --screenshot target/tab_mono.png` and `--tab --poly --screenshot target/tab_poly.png`), confirming horizontal alignment with piano roll, 6 string labels (`e B G D A E`), readable fret badges, variant buttons, and out-of-range badge on A0/C7 script notes.
- [ ] 7.3 `[USER]` Build VST3/CLAP bundle (`cargo xtask bundle notefy-plugin --release`), load in FL Studio on Windows, toggle the `Tab` button, play/load a guitar passage, switch between variations `1` / `2` / `3`, click a fret badge to verify audition audio, save & reload the FL Studio project to confirm `show_tab` and `tab_variant` persist, and confirm zero audio glitches.

---

## 8. Definition of Done

This change is complete only when:
1. Every checkbox above (1.1 through 7.3) is ticked.
2. All root `AGENTS.md` workspace checks pass on the branch:
   - `cargo fmt --check`
   - `cargo clippy --workspace --all-targets -- -D warnings`
   - `cargo test --workspace`
   - `scripts/check-isolation.ps1`
3. Final report lists files changed, verification performed, and any remaining `[USER]` manual checks.
