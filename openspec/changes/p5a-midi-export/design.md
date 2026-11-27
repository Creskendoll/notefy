# Design: P5A — Pure-Rust MIDI File Export

## Exact Signature (`crates/notefy-dsp/src/midi.rs`)
```rust
pub const DEFAULT_TEMPO_BPM: f64 = 120.0;
pub const PPQN: u16 = 480;

/// Encode `events` into a Standard MIDI File (SMF Format 0, 1 track, 480 PPQN).
pub fn events_to_midi_bytes(events: &[NoteEvent], tempo_bpm: f64) -> Vec<u8>;
```

## Encoding Details
1. Sanitize `tempo_bpm`: if `!tempo_bpm.is_finite()` use `120.0`; clamp to `[20.0, 300.0]`.
2. Microseconds per quarter note: `mpqn = (60_000_000.0 / bpm).round() as u32`.
3. `ticks_per_sec = (PPQN as f64) * (bpm / 60.0)`.
4. Build intermediate `MidiMsg { tick: u64, order: u8, bytes: [u8; 3] }` list:
   - Skip events where `!ev.start_sec.is_finite()` or `ev.start_sec < 0.0` (clamp `< 0.0` to `0.0`? Better: skip non-finite, clamp `< 0.0` to `0.0`).
   - `eff_end = if ev.is_active || !ev.end_sec.is_finite() { ev.start_sec + 0.25 } else { ev.end_sec.max(ev.start_sec) }`.
   - `start_tick = (start_sec * ticks_per_sec).round() as u64`.
   - `end_tick = ((eff_end * ticks_per_sec).round() as u64).max(start_tick + 1)`.
   - `midi = ev.midi.min(127)`.
   - Push `NoteOn` (`order = 1`, `[0x90, midi, 100]`) and `NoteOff` (`order = 0`, `[0x80, midi, 0]`) so `NoteOff` at the same tick precedes `NoteOn` cleanly.
5. Sort by `(tick, order)`.
6. Write `MThd` (14 bytes), then `MTrk` (`SetTempo` at delta 0, all sorted note messages with VLQ deltas, `0x00 0xFF 0x2F 0x00` EndOfTrack), backpatching the 4-byte `MTrk` length.
