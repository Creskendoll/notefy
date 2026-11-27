# Design: p2-b — Polyphonic Note Tracker, History & MIDI Export

## Pinned API: `NoteHistory` (`crates/notefy-dsp/src/history.rs`)

- **Change `begin_event(&mut self, mut ev: NoteEvent)`:**
  - Sanitizes fields and sets `ev.is_active = true`.
  - Does **NOT** close `self.events.back_mut()` if it has a different `id`. (If an event with the *same* `ev.id` is already active, close it first.)
  - Pushes `ev` to back and calls `evict_over_cap()`.
- **Add `pub fn update_event(&mut self, id: u64, end_sec: f64, avg_cents: f32, confidence: f32) -> bool`:**
  - Scans `self.events.iter_mut().rev()` for `ev.id == id && ev.is_active` and updates `end_sec`, `avg_cents`, `confidence`.
- **Add `pub fn close_event(&mut self, id: u64, end_sec: f64) -> bool`:**
  - Scans `self.events.iter_mut().rev()` for `ev.id == id && ev.is_active`, sets `end_sec = end_sec.max(ev.start_sec)` and `is_active = false`.
- **Keep `update_active`, `close_active`, and `active`:**
  - `update_active` updates the most recent active event (`self.events.iter_mut().rev().find(|ev| ev.is_active)`).
  - `close_active(&mut self, end_sec: f64)` closes **all** active events in `self.events`.
  - `active(&self) -> Option<&NoteEvent>` scans `self.events.iter().rev().find(|ev| ev.is_active)` (do NOT only check `self.events.back()`, because an earlier voice may remain active after a newer voice closes).
- **Update `evict_over_cap` and `prune(&mut self, now_sec: f64)`:**
  - Never evict an event with `ev.is_active == true`.
  - In `prune(now_sec)`: compute `cutoff`, run `self.events.retain(|ev| ev.is_active || !cutoff.is_some_and(|c| ev.end_sec < c))`, then call `self.evict_over_cap()`.
  - In `evict_over_cap()`: `while self.events.len() > self.max_events { if let Some(idx) = self.events.iter().position(|ev| !ev.is_active) { self.events.remove(idx); } else { break; } }`.
- **Update `truncate_from(&mut self, time_sec: f64)`:**
  - `self.events.retain(|ev| ev.start_sec < t);` then for every remaining `ev` in `&mut self.events` with `ev.is_active || ev.end_sec > t`, clamp `ev.end_sec = t.max(ev.start_sec)` and set `ev.is_active = false`.

## Pinned API: `TrackerConfig` & `NoteTracker` (`crates/notefy-dsp/src/tracker.rs`)

- Add `pub max_voices: u8` to `TrackerConfig` (default `1`). In `TrackerConfig::sanitized()`, clamp `self.max_voices = self.max_voices.clamp(1, MAX_VOICES as u8)`.
- Replace single `median` + `state` with `slots: [VoiceSlot; MAX_VOICES]` (array of `MAX_VOICES = 8` slots):
  - Each `VoiceSlot` holds:
    - `median: Median5`
    - `state: SlotState` (`Idle`, `Candidate { midi, start_sec, stats }`, `Active { id: u64, midi, start_sec: f64, last_valid_sec: f64, stats: NoteStats, pending_candidate: Option<Candidate>, release_since: Option<f64> }`)
- **Pinned `NoteTracker` methods:**
  - `pub fn process_frame(&mut self, frame: &PitchFrame, history: &mut NoteHistory)`
  - `pub fn process(&mut self, est: &PitchEstimate, history: &mut NoteHistory)` → calls `self.process_frame(&PitchFrame::from_mono(*est), history)`.
  - `pub fn finish(&mut self, history: &mut NoteHistory)` → for each slot in `&mut self.slots`, if `SlotState::Active(act)`, call `history.close_event(act.id, act.last_valid_sec)`, set slot to `SlotState::Idle`, and `slot.median.clear()`.
  - `pub fn active_notes(&self) -> Vec<NoteInfo>` → collects all `SlotState::Active` slots into a `Vec<NoteInfo>` sorted by `midi` ascending.
  - `pub fn active_note(&self) -> Option<NoteInfo>` → returns the first active note (lowest `midi`, or for `max_voices == 1` the single active note).

### Frame-to-Slot Matching Algorithm (`process_frame`)

1. Handle backward timestamp jump (`frame.timestamp_samples < last_ts` → `self.finish(history)`).
2. Enforce `max_voices`: if more than `config.max_voices` slots are currently non-idle, close excess `Active` slots (sorted by lowest `stats.avg_confidence()`, then oldest `start_sec`) via `history.close_event(act.id, prev_t)` and reset excess `Candidate` slots to `Idle` (clearing their `median`).
3. Filter `frame.voices()` through `validate_voice(v)` (`v.frequency_hz` finite, in `A0..=C7` via `freq_to_note`, `v.confidence >= config.min_confidence`), producing up to `config.max_voices as usize` `(midi_f, conf)` pairs. Deduplicate pairs that quantize to the same MIDI note (keep highest `conf`).
4. **Monophonic fast path (`config.max_voices == 1`):**
   - Route `valid_voices.first().copied()` directly into `slots[0]` using the exact existing monophonic `handle_valid` / `handle_invalid` state machine (including `pending_candidate` for seamless legato transitions, using `history.update_event(act.id, ...)` and `history.close_event(act.id, ...)`). This guarantees zero regression on all existing monophonic tests (`pluck_vibrato_legato_release`, `boundary_hysteresis_no_flicker`, etc.).
5. **Polyphonic greedy nearest-pitch matching (`config.max_voices > 1`):**
   - First pass: match each non-idle slot (`Active` first, then `Candidate`) to the closest unmatched valid voice within `hysteresis_semitones()`. Matched slots receive `handle_valid_slot(slot, t, midi_f, conf, history)` (using `history.update_event(act.id, ...)`).
   - Second pass: for each remaining unmatched valid voice, find an `Idle` slot (respecting `active_plus_candidate_count < config.max_voices`) and initialize it as `Candidate` (or `Active` if `min_note_duration_ms == 0.0`).
   - Third pass: any non-idle slot that did not receive a voice in this frame runs `handle_invalid_slot(slot, prev_t, t, history)` (starts/advances `release_since` and closes via `history.close_event(act.id, act.last_valid_sec)` once `t - release_since >= release_hang_sec`).

## Pinned MIDI Overlap Guard (`crates/notefy-dsp/src/midi.rs`)

In `events_to_midi_bytes`, after sorting `msgs` by `(tick, order)` (`NoteOff = 0`, `NoteOn = 1`), filter messages with `let mut active_count = [0u16; 128];`:
- On `NoteOn` (`msg[0] == 0x90`, `m = msg[1] as usize`): emit the message **only if `active_count[m] == 0`**, then `active_count[m] = active_count[m].saturating_add(1)`.
- On `NoteOff` (`msg[0] == 0x80`, `m = msg[1] as usize`): if `active_count[m] > 0`, `active_count[m] -= 1`; emit the message **only if `active_count[m] == 0`**.
- Result: overlapping events on the same MIDI pitch merge cleanly into one `NoteOn` at the earliest start tick and one `NoteOff` at the latest end tick, with zero hanging notes.
