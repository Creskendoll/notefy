# Proposal: P6B — Lock-Free Note Audition Ring & Audio-Thread Mixer

- **Read first:** `openspec/PLAN.md`, `openspec/CONTRACTS.md` (§2, §6)
- **Depends on:** `p5c-clip-import-and-midi-io` (Phase 5 checkpoint)
- **Parallelizable with:** `p6a-note-click-ui`
- **Owned Crates / Files:** `crates/notefy-plugin/src/audition.rs` (new), `crates/notefy-plugin/src/lib.rs`

## Why
When a user clicks a note on the timeline (`p6a`), Notefy needs to play back the audio (either the corresponding slice of a dropped audio clip, or a synthesized reference tone for live-captured notes) through the plugin's audio output without violating real-time audio-thread safety.

## What Changes
- **Lock-free audition ring buffer (`crates/notefy-plugin/src/lib.rs`):**
  - Add `AUDITION_RING_CAPACITY: usize = 65_536` `rtrb::RingBuffer<f32>` (UI thread `Producer<f32>` -> audio thread `Consumer<f32>`).
  - In `NotefyPlugin::process_channels()`, drain up to `buffer.samples()` from `audition_rx` and sum into all output channels (even when `sync_transport` paused pitch detection, so clicking notes while paused/frozen still plays!).
  - Zero allocations, zero locks, verified by `assert_no_alloc`.
- **UI-thread `AuditionPlayer` (`crates/notefy-plugin/src/audition.rs`):**
  - `trigger(&mut self, event: NoteEvent, clip: Option<&LoadedClip>, host_sample_rate: f32, a4_hz: f32)`:
    - If `clip` is `Some`, extracts `[event.start_sec, event.end_sec]` (linearly resampled to `host_sample_rate` if rates differ) with a `5 ms` cosine fade-in/out.
    - If `clip` is `None`, synthesizes a warm soft-enveloped tone at `midi_to_hz(event.midi, a4_hz) * 2^(event.avg_cents / 1200.0)` for `clamp(duration, 0.15, 2.0)` seconds.
  - `pump(&mut self, tx: &mut rtrb::Producer<f32>)`: streams pending samples into the ring buffer up to `tx.slots()` each UI frame.

**Out of Scope:**
- Guitar tab / fretboard mapping (Iteration 2).
- Wiring `UiActions::audition_note` in `editor.rs` / `pipeline.rs` (`p6c-audition-wiring`).

## Capabilities

### New Capabilities
- `note-audio-playback`: Real-time-safe lock-free UI-to-audio-thread note audition streaming supporting both imported clip slicing and synthesized tone playback.

### Modified Capabilities
<!-- None -->

## Impact
- Adds `crates/notefy-plugin/src/audition.rs` and updates `crates/notefy-plugin/src/lib.rs`.
- Uses existing `rtrb` dependency; zero new crates added.
