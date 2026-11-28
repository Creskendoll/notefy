# Design: cleanup-dsp

Hard invariants from `AGENTS.md` apply: `process()`-reachable code (`multi_f0`, `pitch`) stays allocation-free; `notefy-dsp` stays `std` + `realfft` only.

## Decision 1: Harmonic weights computed in `new()`

`MultiF0Workspace::new` already allocates all buffers. Add a field `harmonic_w: [f32; NUM_HARMONICS]` filled with `1.0 / (h as f32).powf(0.75)` for `h = 1..=NUM_HARMONICS`. The inner loop becomes `sal += m * self.harmonic_w[h - 1]`. Same expression as today, so no precision drift and no table that can disagree with `NUM_HARMONICS`.

`bin_scale = win_len_f / sr` is computed once at the top of `analyze()`; bins become `f0 as f64 * h as f64 * bin_scale`. Multiplication order changes, so results can differ in the last float bit. That is accepted.

## Decision 2: `ring_window` instead of a copy helper

```rust
/// The last `len` samples of circular `ring` ending at `write_pos`, as (older, newer) slices.
fn ring_window(ring: &[f32], write_pos: usize, len: usize) -> (&[f32], &[f32])
```

Callers iterate `a.iter().chain(b)` and keep their own per-sample work. Callers must keep their existing guards (`ring.len() >= len`, `len > 0`). `short_window_rms_db` and `analyze` currently rely on the caller guaranteeing this.

## Decision 3: `validate_voice`

```rust
let midi_f = hz_to_midi_f64(v.frequency_hz, self.config.a4_hz)?;
if !(0.0..=127.0).contains(&midi_f.round()) { return None; }
```

`freq_to_note` rejects on the **rounded** value (127.4 is valid, −0.4 rounds to −0 and is valid). Checking `midi_f` directly would flip both edges. Add one test with `midi_f = 127.4` and `-0.4`.

## Decision 4: Test layout

| File | Content |
|---|---|
| `src/tracker/tests.rs` (`#[cfg(test)] mod tests;` in `tracker.rs`) | existing inline tracker tests, unchanged |
| `tests/common/mod.rs` | `Xorshift64`, `sine`, `saw`, `pluck`, `white_noise`, `harmonic_note`, `chord`, `cents_error` |
| `tests/pitch.rs` | public-API tests from `pitch.rs`, incl. `wav_cli_round_trip` |
| `src/pitch/tests.rs` | only tests that need private items, if any |
| `tests/pipeline.rs` | stays; poly-tracker tests stay, new poly tracker tests are added here (public API only) |

Using `foo.rs` + `foo/tests.rs` keeps the module path unchanged, so no `#[path]` attributes.

## Risks

- **[Risk] Hand-moving tests drops one** → compare `cargo test -p notefy-dsp -- --list` before and after; the only deleted names are the ones listed in the proposal.
- **[Risk] `hz_to_midi` tests carried the NaN/≤0 edge cases** → port, don't delete, the assertions.
