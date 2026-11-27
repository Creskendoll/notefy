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
- **Keep `update_active` & `close_active`:**
  - `update_active` updates the most recent active event (last active in `events.iter_mut().rev()`).
  - `close_active(&mut self, end_sec: f64)` closes **all** active events in `self.events`.
- **Update `evict_over_cap` and `prune(&mut self, now_sec: f64)`:**
  - Never evict an event with `ev.is_active == true`. Walk from the front or remove the oldest completed (`!ev.is_active`) event when `expired || over_cap`.
- **Update `truncate_from(&mut self, time_sec: f64)`:**
  - Drop all events with `start_sec >= t`, and for any remaining event with `is_active || end_sec > t`, clamp `end_sec = t.max(start_sec)` and set `is_active = false`.

## Pinned API: `TrackerConfig` & `NoteTracker` (`crates/notefy-dsp/src/tracker.rs`)

- Add `pub max_voices: u8` to `TrackerConfig` (default `1`). In `TrackerConfig::sanitized()`, clamp `self.max_voices = self.max_voices.clamp(1, MAX_VOICES as u8)`.
- Replace single `median` + `state` with `slots: [VoiceSlot; MAX_VOICES]` (array of `MAX_VOICES = 8` slots):
  - Each `VoiceSlot` holds:
    - `median: Median5`
    - `state: SlotState` (`Idle`, `Candidate { midi, start_sec, stats }`, `Active { id: u64, midi, last_valid_sec, stats, release_since: Option<f64> }`)
- **Pinned `NoteTracker` methods:**
  - `pub fn process_frame(&mut self, frame: &PitchFrame, history: &mut NoteHistory)`
  - `pub fn process(&mut self, est: &PitchEstimate, history: &mut NoteHistory)` → calls `self.process_frame(&PitchFrame::from_mono(*est), history)`.
  - `pub fn active_notes(&self) -> Vec<NoteInfo>` → collects all `SlotState::Active` slots into a `Vec<NoteInfo>` sorted by `midi` ascending.
  - `pub fn active_note(&self) -> Option<NoteInfo>` → returns the first active note (lowest `midi`, or for `max_voices == 1` the single active note).

### Frame-to-Slot Matching Algorithm (`process_frame`)

1. Handle backward timestamp jump (`est_ts < last_ts` → `self.finish(history)`).
2. Enforce `max_voices`: if more than `config.max_voices` slots are currently non-idle, close excess `Active` slots (lowest `avg_confidence`, then oldest `start_sec`) via `history.close_event(id, prev_t)` and reset excess `Candidate` slots to `Idle`.
3. Filter `frame.voices()` through `validate_voice(v)` (`v.frequency_hz` finite, in `A0..=C7` via `freq_to_note`, `v.confidence >= config.min_confidence`), producing up to `config.max_voices as usize` `(midi_f, conf)` pairs. Deduplicate pairs that quantize to the same MIDI note (keep highest `conf`).
4. **Greedy nearest-pitch matching:**
   - First pass: match each non-idle slot (`Active` first, then `Candidate`) to the closest unmatched valid voice within `hysteresis_semitones()`. Matched slots receive `handle_valid_slot(slot, t, midi_f, conf, history)`.
   - Second pass: for each remaining unmatched valid voice, find an `Idle` slot (respecting `active_plus_candidate_count < config.max_voices`) and initialize it as `Candidate` (or `Active` if `min_note_duration_ms == 0.0`).
   - Third pass: any non-idle slot that did not receive a voice in this frame runs `handle_invalid_slot(slot, prev_t, t, history)` (starts/advances `release_since` and closes via `history.close_event(id, act.last_valid_sec)` once `t - release_since >= release_hang_sec`).
5. Notice: when `max_voices == 1` and a `PitchFrame` has `<= 1` voice, slot 0 behaves identically to the original monophonic `NoteTracker` (including `pending_candidate` pitch-change transition if needed: keep `pending_candidate` inside `SlotState::Active` for slot 0 when `max_voices == 1` or allow immediate close + new candidate on slot 1 when `max_voices > 1`).

## Pinned MIDI Overlap Guard (`crates/notefy-dsp/src/midi.rs`)

In `events_to_midi_bytes`, after collecting and sorting `(tick, order, msg)` (or by tracking active count `[u16; 128]` per MIDI note):
- If `NoteOn(m)` occurs while `active_count[m] > 0`, emit `NoteOff(m)` at the same tick right before `NoteOn(m)` (or suppress intermediate `NoteOff` until `active_count[m]` drops to `0`). Pin: **suppress intermediate `NoteOff` using `active_count[m]: u16`**, so `NoteOn` increments `active_count[m]` (emitting `NoteOn` only on `0 -> 1` or retriggering cleanly) and `NoteOff` decrements `active_count[m]` (emitting `NoteOff` only on `1 -> 0`). That guarantees every `NoteOn` is matched by a `NoteOff` with zero hanging notes.
