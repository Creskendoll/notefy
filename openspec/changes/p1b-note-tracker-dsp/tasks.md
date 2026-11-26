# Tasks: p1b-note-tracker-dsp

> Read `openspec/PLAN.md` and `openspec/CONTRACTS.md` first. Work in worktree/branch `p1b-note-tracker-dsp` from tag `checkpoint-0`. Do **not** edit `Cargo.toml`, `Cargo.lock`, `lib.rs`, `types.rs`. Keep the exact signatures of `CONTRACTS.md §5.2–5.4`.

## 1. Note Quantization (`note.rs`)

- [ ] 1.1 Implement `hz_to_midi` and `freq_to_note` (f64 internally) and re-export the p0 helpers.
- [ ] 1.2 Unit tests: `a440`, `e2_83_5hz_plus_22_8c`, `a432_reference`, `440_with_a432_is_plus_31_8c`, `sharps_vs_flats_all_12_classes`, `cents_always_within_50` (sweep 20 Hz–5 kHz in 1-cent steps), `invalid_inputs_none` (0, negative, NaN, inf, a4 ≤ 0, 20 kHz), `range_extremes_a0_c8`.

## 2. NoteHistory (`history.rs`)

- [ ] 2.1 Implement `NoteHistory` with the invariants in `design.md` (`VecDeque`, `make_contiguous`).
- [ ] 2.2 Unit tests: `fifo_cap_keeps_active_last`, `age_prune`, `clear_keeps_active`, `reset_drops_all`, `update_active_without_active_false`, `events_contiguous_and_chronological`, `begin_event_while_active_closes_previous_or_panics_never` (decide: beginning a new event while one is active closes the old one at the new `start_sec`; test that).

## 3. NoteTracker (`tracker.rs`)

- [ ] 3.1 Implement `TrackerConfig::default` (values of `CONTRACTS.md §5.3`) and the state machine of `design.md` (median-of-5, hysteresis, confirmation by time, backdated start, legato, release hang, stats, `active_note`, `finish`, `reset`, `set_config`, `set_sample_rate`, non-monotonic timestamps).
- [ ] 3.2 Test helpers: `frames(ms, hz, confidence, start_ts)` at 256 samples / 48 kHz and `vibrato(...)` (25 cents, 5.5 Hz).
- [ ] 3.3 Unit tests (→ spec scenarios): `pluck_vibrato_legato_release`, `short_blip_rejected`, `short_gap_bridged`, `boundary_hysteresis_no_flicker`, `low_confidence_frames_ignored`, `active_note_live_cents`, `finish_idempotent`, `config_change_midnote_style_only`, `a4_432_changes_quantization`, `sample_rate_44k1_vs_48k_same_events`, `nan_negative_backwards_timestamps_no_panic`, `ids_strictly_increasing_across_reset`, `long_run_property` (random note sequence of 200 notes generated from a seeded PRNG ⇒ events ordered, non-overlapping, ids increasing, ≤ 1 active).

## 4. Checkpoint 1B — Automated Verification

- [ ] 4.1 `cargo fmt --check`, `cargo clippy -p notefy-dsp --all-targets -- -D warnings`.
- [ ] 4.2 `cargo test -p notefy-dsp --lib note` and `--lib tracker` and `--lib history` all pass (and `cargo test -p notefy-dsp` overall).
- [ ] 4.3 No manual test is required for this change (pure logic). The first audible validation happens in p2.

## 5. Definition of Done

- [ ] 5.1 Only `note.rs`, `tracker.rs`, `history.rs` changed. Final report per `PLAN.md` protocol item 5, listing any behaviour decisions not covered by the design (e.g. tie rounding rule).
