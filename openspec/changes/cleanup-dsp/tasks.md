# Tasks: cleanup-dsp

## 1. Real-time path

- [x] 1.1 `crates/notefy-dsp/src/multi_f0.rs`: `pub(crate) struct MultiF0Workspace`, `new(planner, win_len)` (update the call in `pitch.rs`), `harmonic_w` field built in `new()`, hoisted `bin_scale`. Add a unit test that `harmonic_w[h-1] == 1.0 / (h as f32).powf(0.75)`. Run `cargo test -p notefy-dsp --test multi_f0 --test no_alloc` and note `perf_budget` time before/after in the PR.
- [x] 1.2 `crates/notefy-dsp/src/pitch.rs`: add `ring_window` and use it in `WindowWorkspace::analyze`, `short_window_rms_db`, `MultiF0Workspace::analyze`. Run `cargo test -p notefy-dsp`.
- [x] 1.3 `crates/notefy-dsp/src/tracker.rs`: `validate_voice` per design Decision 3 + boundary test (`127.4`, `-0.4`, `128.0`, NaN).

## 2. Dead code

- [x] 2.1 Delete `NoteHistory::update_active` (+ `update_active_without_active_false` and the `update_active` call in the test near `history.rs:450`, rewritten with `update_event`); gate `active()` with `#[cfg(test)]`; delete `permanent_history_clear_and_reset`.
- [x] 2.2 Delete `note::hz_to_midi` after porting its NaN/zero/negative/infinite assertions to `hz_to_midi_f64(..).is_none()`; delete `extern crate realfft as _;` in `lib.rs`. `grep` the whole tree (examples included) before deleting.

## 3. Tests & file size

- [x] 3.1 Move tracker tests to `src/tracker/tests.rs`. Verify `cargo test -p notefy-dsp -- --list` has the same names as before.
- [x] 3.2 Create `tests/common/mod.rs`; move public-API tests from `pitch.rs` to `tests/pitch.rs`; switch `tests/multi_f0.rs`, `tests/pipeline.rs`, `tests/no_alloc.rs` to `common`. Remove `testsig` from `pitch.rs`.
- [x] 3.3 Add gap tests, only if no existing test covers them (grep first):
  - poly tracker: duplicate midi in one frame keeps the higher confidence; exceeding `max_voices` evicts the least confident active voice; NaN confidence / zero `min_note_duration_ms` don't panic (in `tests/pipeline.rs`)
  - poly audio end-to-end: C-major triad through `PitchDetector` → `NoteTracker` → `NoteHistory` yields 3 events with the right midis
  - `events_to_midi_bytes`: delta-time VLQ boundaries (127/128 and 16383/16384 ticks) and an event with `is_active = true`

## 4. Verification

- [x] 4.1 `[AGENT]` `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1`.
- [x] 4.2 `[AGENT]` `pitch.rs` and `tracker.rs` are under ~1,000 lines (soft target).
- [ ] 4.3 `[USER]` Quick live check in the standalone (`cargo run -p notefy-plugin --bin notefy`): play a chord, confirm notes still appear.

## Definition of Done

All boxes ticked, 4.1 green, final report lists files changed, the multi-F0 timing before/after, and the remaining `[USER]` test.
