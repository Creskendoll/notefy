//! Standard MIDI File (SMF Format 0, one track, 480 PPQN) export from `NoteEvent`s.
//! Pure `std`; no external MIDI crates.

use crate::types::NoteEvent;

/// Tempo used when the caller's tempo is not finite.
pub const DEFAULT_TEMPO_BPM: f64 = 120.0;
/// Ticks per quarter note written into the SMF header.
pub const PPQN: u16 = 480;

const MIN_TEMPO_BPM: f64 = 20.0;
const MAX_TEMPO_BPM: f64 = 300.0;
/// Length given to notes that are still sounding (or have no finite end).
const ACTIVE_NOTE_SEC: f64 = 0.25;
/// Largest value a 4-byte SMF variable-length quantity can hold.
const MAX_VLQ: u64 = 0x0FFF_FFFF;

/// Encode `events` into a Standard MIDI File (SMF Format 0, 1 track, 480 PPQN).
///
/// Non-finite `start_sec` events are skipped, `midi` is clamped to `0..=127` and
/// `tempo_bpm` to `[20, 300]` (non-finite ⇒ [`DEFAULT_TEMPO_BPM`]).
pub fn events_to_midi_bytes(events: &[NoteEvent], tempo_bpm: f64) -> Vec<u8> {
    let bpm = if tempo_bpm.is_finite() {
        tempo_bpm.clamp(MIN_TEMPO_BPM, MAX_TEMPO_BPM)
    } else {
        DEFAULT_TEMPO_BPM
    };
    let ticks_per_sec = f64::from(PPQN) * bpm / 60.0;

    // (tick, order, message); NoteOff (0) sorts before NoteOn (1) on the same tick.
    let mut msgs: Vec<(u64, u8, [u8; 3])> = Vec::with_capacity(events.len() * 2);
    for ev in events {
        if !ev.start_sec.is_finite() {
            continue;
        }
        let start_sec = ev.start_sec.max(0.0);
        let end_sec = if ev.is_active || !ev.end_sec.is_finite() {
            start_sec + ACTIVE_NOTE_SEC
        } else {
            ev.end_sec.max(start_sec)
        };

        let start_tick = (start_sec * ticks_per_sec).round() as u64;
        let end_tick = ((end_sec * ticks_per_sec).round() as u64).max(start_tick.saturating_add(1));
        let midi = ev.midi.min(127);

        msgs.push((start_tick, 1, [0x90, midi, 100]));
        msgs.push((end_tick, 0, [0x80, midi, 0]));
    }
    msgs.sort_unstable_by_key(|m| (m.0, m.1));

    // Overlapping events on the same pitch merge into one NoteOn/NoteOff pair.
    let mut active_count = [0u16; 128];
    msgs.retain(|(_, _, msg)| {
        let m = msg[1] as usize;
        match msg[0] {
            0x90 => {
                let first = active_count[m] == 0;
                active_count[m] = active_count[m].saturating_add(1);
                first
            }
            0x80 => {
                active_count[m] = active_count[m].saturating_sub(1);
                active_count[m] == 0
            }
            _ => true,
        }
    });

    let mut track = Vec::with_capacity(16 + msgs.len() * 4);
    track.extend_from_slice(&[0x00, 0xFF, 0x51, 0x03]);
    let mpqn = (60_000_000.0 / bpm).round() as u32;
    track.extend_from_slice(&mpqn.to_be_bytes()[1..]);
    let mut last_tick = 0u64;
    for (tick, _, msg) in msgs {
        write_vlq(&mut track, (tick - last_tick).min(MAX_VLQ) as u32);
        track.extend_from_slice(&msg);
        last_tick = tick;
    }
    track.extend_from_slice(&[0x00, 0xFF, 0x2F, 0x00]); // EndOfTrack

    let mut out = Vec::with_capacity(22 + track.len());
    out.extend_from_slice(b"MThd");
    out.extend_from_slice(&6u32.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes()); // format 0
    out.extend_from_slice(&1u16.to_be_bytes()); // one track
    out.extend_from_slice(&PPQN.to_be_bytes());
    out.extend_from_slice(b"MTrk");
    out.extend_from_slice(&(track.len() as u32).to_be_bytes());
    out.extend_from_slice(&track);
    out
}

/// Append `value` as an SMF variable-length quantity (1–4 bytes, ≤ 28 bits).
fn write_vlq(out: &mut Vec<u8>, mut value: u32) {
    let mut buf = [0u8; 4];
    let mut i = buf.len() - 1;
    buf[i] = (value & 0x7F) as u8;
    value >>= 7;
    while value > 0 {
        i -= 1;
        buf[i] = (value & 0x7F) as u8 | 0x80;
        value >>= 7;
    }
    out.extend_from_slice(&buf[i..]);
}
