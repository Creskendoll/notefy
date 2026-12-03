//! Standard MIDI File (SMF) helpers: Format 0 export and Format 0/1 import of `NoteEvent`s.
//! Pure `std`; no external MIDI crates.

use std::collections::{HashMap, VecDeque};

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

        let start_tick = ((start_sec * ticks_per_sec).round() as u64).min(u64::MAX - 1);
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

/// Tempo (µs per quarter note) for 120 BPM, used when a file has no `Set Tempo` event.
const DEFAULT_MPQN: u32 = 500_000;

/// Decode a Standard MIDI File (Format 0 or 1) into `NoteEvent`s sorted by start time.
///
/// Honours PPQN division and `0xFF 0x51` tempo events (default 120 BPM), running status,
/// and pairs `NoteOn`/`NoteOff` per `(channel, pitch)` on one absolute-tick timeline merged
/// across tracks. Unclosed notes end at their own track's final tick. SMPTE-timed files and
/// malformed data return `Err`.
pub fn midi_bytes_to_events(bytes: &[u8]) -> Result<Vec<NoteEvent>, String> {
    if bytes.len() < 14 || &bytes[0..4] != b"MThd" {
        return Err("not a Standard MIDI File (missing MThd header)".into());
    }
    let header_len = u32::from_be_bytes(bytes[4..8].try_into().unwrap()) as usize;
    let header_end = 8usize
        .checked_add(header_len)
        .ok_or("truncated MIDI header")?;
    if header_len < 6 || header_end > bytes.len() {
        return Err("truncated MIDI header".into());
    }
    let format = u16::from_be_bytes([bytes[8], bytes[9]]);
    let track_count = u16::from_be_bytes([bytes[10], bytes[11]]);
    let division = u16::from_be_bytes([bytes[12], bytes[13]]);
    if format > 1 {
        return Err(format!("unsupported MIDI format {format} (only 0 and 1)"));
    }
    if division & 0x8000 != 0 {
        return Err("SMPTE timecode MIDI files are not supported".into());
    }
    if division == 0 {
        return Err("invalid MIDI division: 0 ticks per quarter note".into());
    }

    let mut tempos = vec![(0u64, DEFAULT_MPQN)];
    let mut raw: Vec<(u64, u64, u8)> = Vec::new();
    let mut msgs: Vec<NoteMsg> = Vec::new();
    let mut track_ends = Vec::with_capacity(usize::from(track_count));
    let mut pos = header_end;
    for track_idx in 0..usize::from(track_count) {
        let chunk_end = pos.checked_add(8).ok_or("truncated MIDI track")?;
        let chunk = bytes
            .get(pos..chunk_end)
            .filter(|c| &c[0..4] == b"MTrk")
            .ok_or("truncated MIDI track")?;
        let len = u32::from_be_bytes(chunk[4..8].try_into().unwrap()) as usize;
        pos += 8;
        let end = pos
            .checked_add(len)
            .filter(|e| *e <= bytes.len())
            .ok_or("truncated MIDI track data")?;
        let end_tick = parse_track(&bytes[pos..end], track_idx, &mut tempos, &mut msgs)?;
        track_ends.push(end_tick);
        pos = end;
    }

    // Format 1 tracks share one timeline: pair notes in absolute-tick order. The stable sort
    // keeps each track's own event order for equal ticks.
    msgs.sort_by_key(|m| (m.tick, m.track));
    let mut pending: HashMap<(u8, u8), VecDeque<(u64, usize)>> = HashMap::new();
    for msg in msgs {
        if msg.on {
            pending
                .entry((msg.channel, msg.key))
                .or_default()
                .push_back((msg.tick, msg.track));
        } else if let Some(queue) = pending.get_mut(&(msg.channel, msg.key)) {
            // FIFO: a NoteOff closes the oldest pending same-key note.
            if let Some((start, _)) = queue.pop_front() {
                raw.push((start, msg.tick, msg.key));
            }
        }
    }
    // Unclosed notes end at their own track's final tick.
    for ((_, key), queue) in pending {
        for (start, track) in queue {
            raw.push((start, track_ends[track], key));
        }
    }

    tempos.sort_by_key(|t| t.0);
    let map = build_tempo_map(&tempos, division);
    let mut events: Vec<NoteEvent> = raw
        .into_iter()
        .map(|(start, end, midi)| NoteEvent {
            id: 0,
            midi,
            start_sec: tick_to_sec(start, division, &map),
            end_sec: tick_to_sec(end.max(start.saturating_add(1)), division, &map),
            avg_cents: 0.0,
            confidence: 1.0,
            is_active: false,
        })
        .collect();
    events.sort_by(|a, b| {
        a.start_sec
            .total_cmp(&b.start_sec)
            .then(a.midi.cmp(&b.midi))
    });
    for (i, ev) in events.iter_mut().enumerate() {
        ev.id = i as u64 + 1;
    }
    Ok(events)
}

/// A channel note message from one track, merged by absolute tick before pairing.
struct NoteMsg {
    tick: u64,
    on: bool,
    track: usize,
    channel: u8,
    key: u8,
}

/// Read one track's events, pushing tempo changes and note messages. Returns the final tick.
fn parse_track(
    track: &[u8],
    track_idx: usize,
    tempos: &mut Vec<(u64, u32)>,
    msgs: &mut Vec<NoteMsg>,
) -> Result<u64, String> {
    let mut i = 0;
    let mut tick = 0u64;
    let mut running: Option<u8> = None;
    while i < track.len() {
        tick = tick.saturating_add(u64::from(read_vlq(track, &mut i)?));
        let first = *track.get(i).ok_or("truncated MIDI event")?;
        let status = if first & 0x80 == 0 {
            running.ok_or("MIDI running status without a status byte")?
        } else {
            i += 1;
            first
        };
        match status {
            0xFF => {
                running = None; // SMF: sysex and meta events cancel running status
                let kind = read_byte(track, &mut i)?;
                let len = read_vlq(track, &mut i)? as usize;
                let end = i.checked_add(len).ok_or("truncated MIDI meta event")?;
                let data = track.get(i..end).ok_or("truncated MIDI meta event")?;
                if kind == 0x51 && data.len() >= 3 {
                    let mpqn = u32::from_be_bytes([0, data[0], data[1], data[2]]);
                    if mpqn != 0 {
                        tempos.push((tick, mpqn));
                    }
                }
                i = end;
                if kind == 0x2F {
                    break;
                }
            }
            0xF0 | 0xF7 => {
                running = None;
                let len = read_vlq(track, &mut i)? as usize;
                i = i.checked_add(len).ok_or("truncated MIDI sysex event")?;
                if i > track.len() {
                    return Err("truncated MIDI sysex event".into());
                }
            }
            0x80..=0xEF => {
                running = Some(status);
                let channel = status & 0x0F;
                let key = read_byte(track, &mut i)? & 0x7F;
                let velocity = match status & 0xF0 {
                    0xC0 | 0xD0 => None,
                    _ => Some(read_byte(track, &mut i)?),
                };
                let on = status & 0xF0 == 0x90 && velocity.unwrap_or(0) > 0;
                if status & 0xF0 == 0x80 || status & 0xF0 == 0x90 {
                    msgs.push(NoteMsg {
                        tick,
                        on,
                        track: track_idx,
                        channel,
                        key,
                    });
                }
            }
            // 0xF1..=0xF6 and 0xF8..=0xFE: unsupported System Common / Real-Time bytes.
            _ => return Err("unsupported MIDI status byte".into()),
        }
    }
    Ok(tick)
}

/// A cumulative tempo segment: seconds elapsed when `tick` is reached, plus its tempo.
struct TempoSeg {
    tick: u64,
    start_sec: f64,
    mpqn: u32,
}

/// Build cumulative tempo segments so tick lookups are `O(log M)`.
fn build_tempo_map(tempos: &[(u64, u32)], ppqn: u16) -> Vec<TempoSeg> {
    let per_tick = |mpqn: u32| f64::from(mpqn) / 1e6 / f64::from(ppqn);
    let mut map = Vec::with_capacity(tempos.len());
    let mut sec = 0.0;
    let mut prev_tick = 0u64;
    let mut mpqn = DEFAULT_MPQN;
    for &(at, value) in tempos {
        sec += (at - prev_tick) as f64 * per_tick(mpqn);
        map.push(TempoSeg {
            tick: at,
            start_sec: sec,
            mpqn: value,
        });
        prev_tick = at;
        mpqn = value;
    }
    map
}

/// Convert an absolute tick to seconds through the cumulative tempo map.
fn tick_to_sec(tick: u64, ppqn: u16, map: &[TempoSeg]) -> f64 {
    let idx = map.partition_point(|s| s.tick <= tick).saturating_sub(1);
    match map.get(idx) {
        Some(seg) => {
            seg.start_sec + (tick - seg.tick) as f64 * f64::from(seg.mpqn) / 1e6 / f64::from(ppqn)
        }
        None => tick as f64 * f64::from(DEFAULT_MPQN) / 1e6 / f64::from(ppqn),
    }
}

fn read_byte(track: &[u8], i: &mut usize) -> Result<u8, String> {
    let b = *track.get(*i).ok_or("truncated MIDI event")?;
    *i += 1;
    Ok(b)
}

/// Read an SMF variable-length quantity (1–4 bytes).
fn read_vlq(track: &[u8], i: &mut usize) -> Result<u32, String> {
    let mut value = 0u32;
    for _ in 0..4 {
        let b = read_byte(track, i)?;
        value = (value << 7) | u32::from(b & 0x7F);
        if b & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err("MIDI variable-length quantity longer than 4 bytes".into())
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
