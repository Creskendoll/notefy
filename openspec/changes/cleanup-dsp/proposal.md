# Proposal: cleanup-dsp — notefy-dsp perf, dead code & test hygiene

## Dependencies & Scope

- **Depends on:** nothing. First of three sequential cleanup changes: `cleanup-dsp` → `cleanup-ui` → `cleanup-plugin` (replaces the single `codebase-cleanup-sweep` plan).
- **Owned files:** `crates/notefy-dsp/src/{lib.rs, pitch.rs, multi_f0.rs, tracker.rs, history.rs, note.rs}`, `crates/notefy-dsp/tests/`.
- **Out of scope:** DSP algorithm/threshold changes, `examples/*` (they keep their own `Xorshift64`; examples cannot share `tests/common`), other crates.

## Why

- `pitch.rs` (1,101 L) and `tracker.rs` (1,110 L) are over the ~1,000-line target, 50–60 % of it inline tests. Soft target, not a gate.
- `multi_f0::analyze` runs on the real-time thread. Per hop it evaluates `1/powf(h, 0.75)` for every (candidate × harmonic) pair: 751 candidates × 8 harmonics ≈ 6k `powf` calls per iteration, up to 8 iterations (≤ ~48k/hop, not the 96k claimed in the first draft).
- Verified dead code: `NoteHistory::update_active` (no caller outside its own tests), `note::hz_to_midi` (only its own tests), `extern crate realfft as _` (realfft is already used by `pitch.rs`/`multi_f0.rs`).
- Test helpers (`cents_error`, sine/saw/harmonic generators) are copied across `pitch.rs`, `tests/multi_f0.rs`, `tests/pipeline.rs`, `tests/no_alloc.rs`.

## What Changes

1. **`multi_f0.rs`:** `pub struct` → `pub(crate)` (only `pitch.rs` uses it); drop unused `_sample_rate` arg; compute the harmonic weights once in `new()` into a `[f32; NUM_HARMONICS]` field (no hand-typed constants); hoist `win_len_f / sr` out of the loops. Results stay within 1 ulp of today's; existing accuracy tests are the guard.
2. **`pitch.rs`:** one shared `ring_window(ring, write_pos, len) -> (&[f32], &[f32])` (the two contiguous halves of the circular window) replaces the three hand-rolled `start/first` index blocks in `WindowWorkspace::analyze`, `short_window_rms_db` and `MultiF0Workspace::analyze`. No `sum_sq`-returning copy helper: each site does something different per sample (copy+square, square only, Hann-multiply).
3. **`tracker.rs`:** `validate_voice` calls `hz_to_midi_f64` once instead of `freq_to_note(..)?` then `hz_to_midi_f64`. The range check must use `midi_f.round()` in `0.0..=127.0` to stay identical to `freq_to_note`.
4. **Dead code:** `NoteHistory::update_active` + its 2 tests; `NoteHistory::active()` → `#[cfg(test)]` (only tests use it); `note::hz_to_midi` (port its NaN/≤0 assertions to `hz_to_midi_f64(..).is_none()` before deleting); `extern crate realfft as _`.
5. **Tests:** move `tracker.rs` tests to `src/tracker/tests.rs` and `pitch.rs` tests to `tests/pitch.rs` (anything touching private items goes to `src/pitch/tests.rs`); shared generators in `tests/common/mod.rs`. Delete `history::permanent_history_clear_and_reset` (covered by `clear_keeps_active` + `reset_drops_all`). Add the small gaps below.

## Dropped from the first draft (and why)

- `sort_by` → `sort_unstable_by`: slices are ≤ 8 / ≤ 5 elements; std insertion-sorts those without allocating and `no_alloc` already passes.
- `copy_ring_window` returning sum-of-squares and `parabolic_peak_offset` helper: the call sites differ (see 2). Parabolic helper dropped as a 2-site, different-context dedupe.
- `apply_event_update` / `close_event_inner` helpers: moot once `update_active` is deleted.
- `note.rs` re-export cleanup: churn with no benefit.

## Impact

- No behavior change besides ≤ 1 ulp float differences in multi-F0 salience.
- Expect `pitch.rs` ≈ 550 L, `tracker.rs` ≈ 650 L.
- Report before/after timing using the existing `perf_budget` test (no new bench).
