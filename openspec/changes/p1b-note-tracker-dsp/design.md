# Design: P1B — Note Tracker & History DSP

## Context
Runs in parallel with `p1a` and `p1c` after p0 froze `PitchEstimate`, `NoteInfo`, `NoteEvent`, `AccidentalStyle`, `TrackerConfig`, and the `NoteTracker`/`NoteHistory` signatures. The API is **not open**: `NoteTracker::process(&mut self, est, history: &mut NoteHistory)` mutates the history in place (see `CONTRACTS.md §5.3/5.4`).

## Goals / Non-Goals

**Goals:**
- Deterministic pure-Rust state machine, fully testable with synthetic `PitchEstimate` sequences (no audio needed).
- Sample-rate independent (time derives from `timestamp_samples / sample_rate`).
- No panics on any input (NaN, negative, non-monotonic timestamps, huge values).

**Non-Goals:** FFT/MPM math, BPM quantization, guitar tabs.

## Decisions

### Quantization (`note.rs`)
`midi_f = 69 + 12·log2(f / a4_hz)`; `midi = round(midi_f)` (ties away from zero); `cents = (midi_f − midi)·100` ∈ [−50, 50]; `None` if the input is invalid or `midi ∉ 0..=127`. Cents must be computed in `f64` internally to keep ±0.01 cent precision.

### Tracker state machine (`tracker.rs`)
States: `Idle → Candidate → Active → Releasing`. Per frame (`est`), define `t = timestamp_samples / sample_rate`:

1. **Frame validity:** `valid = est.is_voiced && est.confidence ≥ cfg.min_confidence && freq_to_note(...)` is `Some`. Compute `midi_f` for valid frames.
2. **Median-of-5 filter** over the `midi_f` of the last 5 *valid* frames (cleared when going Idle). The filtered value `m` drives decisions; raw `midi_f` feeds cents.
3. **Hysteresis rule:** while `Active(n)`, the note stays `n` as long as `|m − n| < 0.5 + cfg.hysteresis_cents/100` (= 0.65 by default). A different note must exceed that bound.
4. **Candidate (onset / change) confirmation:** a candidate note `c ≠ current` (or any note from `Idle`) becomes real after it has been consistently the rounded filtered note for `cfg.min_note_duration_ms` of audio time (measured via timestamps, not frame count). Candidates that die earlier produce **no event at all** (transient rejection).
5. **Backdated start:** on confirmation the new event's `start_sec` is the timestamp of the **first** frame of the candidate run (not the confirmation time).
6. **Legato:** when `Active(n)` is replaced by confirmed `c`, close `n` with `end_sec` = timestamp of its **last frame before the candidate run began**, and begin `c` at the candidate start. No gap, no overlap.
7. **Release:** if frames are invalid for `cfg.release_hang_ms` consecutively, close the active event with `end_sec` = timestamp of its **last valid frame** (the hang time is not included). Invalid gaps shorter than `release_hang_ms` are bridged (the note continues, `end_sec` keeps pointing at the last valid frame until the next valid frame).
8. **Running stats:** `avg_cents` = mean of `(midi_f − n)·100` over valid frames of the note; `confidence` = mean `est.confidence`. Each valid frame while Active calls `history.update_active(t, avg_cents, confidence)`.
9. **`active_note()`:** `Some(NoteInfo{ midi: n, name, octave, cents: latest raw cents })` while Active or Releasing (until closed), `None` otherwise. Name uses `cfg.accidental_style`; changing style via `set_config` changes names immediately without splitting the note.
10. **`set_config`:** takes effect on the next frame. Changing `a4_hz` re-quantizes subsequent frames (the active note may legitimately switch via normal rules). `min_note_duration_ms` and `release_hang_ms` are clamped to ≥ 0 and cap at 2000.
11. **`finish`:** closes the active event at the last valid frame time; resets to Idle; idempotent.
12. **`reset`:** drops all state, keeps the `next_id` counter. **`set_sample_rate`** = set rate + reset.
13. **Non-monotonic timestamps** (`ts < last_ts`, e.g. after a host reset the UI forgot to signal): treat as a reset of the tracker state (call `finish`-like close at last time, then continue); never panic.

### History (`history.rs`)
`VecDeque<NoteEvent>`. Invariants: chronological order; at most one active event and it is last; `prune` removes completed events with `end_sec < now_sec − max_age_sec`; FIFO cap `max_events` evicts the oldest *completed* events; `clear()` drops completed events only; `reset()` drops everything; `events()` returns `make_contiguous()`.

### Stat/threshold constants for the tests
Frame period in tests: 256 samples @ 48 kHz = 5.333 ms. Helper `fn frames(ms, hz, conf, start_ts) -> Vec<PitchEstimate>` in the tests module generates sequences; vibrato = `hz·2^(25·sin(2π·5.5·t)/1200)`.

## Risks / Trade-offs
- **Fast passages:** 40 ms confirmation suits typical melodies; `min_note_duration_ms` is a setter (and a p3a parameter).
- **Detector latency interplay:** p1a's windows smear note boundaries by up to ~85 ms for low notes; the tracker does not compensate (backdating is only relative to frame timestamps).
- **Re-pluck of the same note without a silent gap** is merged into one event — known limitation.
