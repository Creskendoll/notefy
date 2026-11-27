# Tasks: P6B — Lock-Free Note Audition Ring & Audio-Thread Mixer

## Implementation
- [x] **6B.1** Create `crates/notefy-plugin/src/audition.rs` with `AuditionPlayer` (clip slicing with linear resampling + 5 ms cosine fade, and fallback soft-enveloped tone synthesis at `midi_to_hz(midi, a4_hz) * 2^(cents/1200)`).
- [x] **6B.2** In `crates/notefy-plugin/src/lib.rs`, export `pub mod audition;`, add `audition_rx`/`audition_tx` (`AUDITION_RING_CAPACITY = 65_536`), and sum `audition_rx` into output channels in `process_channels()`.

## Tests
- [x] **6B.3** Add unit tests in `crates/notefy-plugin/src/audition.rs` and `lib.rs`:
  - `audition_clip_slice_matches_duration_and_fades_edges`
  - `audition_fallback_synth_produces_440hz_finite_samples`
  - `audition_audio_thread_mix_is_alloc_free` (wrapped in `assert_no_alloc`)

## Verification
- [x] **6B.4** `[AGENT]` Run `cargo fmt --check`, `cargo clippy -p notefy-plugin --all-targets -- -D warnings`, and `cargo test -p notefy-plugin`.

## Definition of Done
All checkboxes ticked, `notefy-plugin` tests/clippy/fmt pass on branch `p6b-audition-ring-and-mixer`, and `assert_no_alloc` remains green.
