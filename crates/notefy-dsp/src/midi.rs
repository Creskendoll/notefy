//! Standard MIDI File (SMF) helpers: Format 0 export and Format 0/1 import of `NoteEvent`s.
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
    let header_end = 8 + header_len;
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
        let chunk = bytes
            .get(pos..pos + 8)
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
    let mut pending: Vec<(u8, u8, u64, usize)> = Vec::new();
    for msg in msgs {
        if msg.on {
            pending.push((msg.channel, msg.key, msg.tick, msg.track));
        } else if let Some(pos) = pending
            .iter()
            .position(|&(c, k, _, _)| c == msg.channel && k == msg.key)
        {
            // FIFO: a NoteOff closes the oldest pending same-key note.
            let (_, _, start, _) = pending.remove(pos);
            raw.push((start, msg.tick, msg.key));
        }
    }
    // Unclosed notes end at their own track's final tick.
    for (_, key, start, track) in pending {
        raw.push((start, track_ends[track], key));
    }

    tempos.sort_unstable_by_key(|t| t.0);
    let mut events: Vec<NoteEvent> = raw
        .into_iter()
        .map(|(start, end, midi)| NoteEvent {
            id: 0,
            midi,
            start_sec: tick_to_sec(start, division, &tempos),
            end_sec: tick_to_sec(end.max(start + 1), division, &tempos),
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
        tick += u64::from(read_vlq(track, &mut i)?);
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
                    tempos.push((tick, u32::from_be_bytes([0, data[0], data[1], data[2]])));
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
            _ => {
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
        }
    }
    Ok(tick)
}

/// Convert an absolute tick to seconds through the sorted tempo map.
fn tick_to_sec(tick: u64, ppqn: u16, tempos: &[(u64, u32)]) -> f64 {
    let mut sec = 0.0;
    let mut prev_tick = 0u64;
    let mut mpqn = DEFAULT_MPQN;
    let per_tick = |mpqn: u32| mpqn as f64 / 1e6 / f64::from(ppqn);
    for &(at, value) in tempos {
        if at >= tick {
            break;
        }
        sec += (at - prev_tick) as f64 * per_tick(mpqn);
        prev_tick = at;
        mpqn = value;
    }
    sec + (tick - prev_tick) as f64 * per_tick(mpqn)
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

#[cfg(test)]
mod tests {
    use super::*;

    fn note(midi: u8, start_sec: f64, end_sec: f64) -> NoteEvent {
        NoteEvent {
            id: 0,
            midi,
            start_sec,
            end_sec,
            avg_cents: 0.0,
            confidence: 0.8,
            is_active: false,
        }
    }

    /// Wrap raw track bodies in an SMF header.
    fn smf(format: u16, division: u16, tracks: &[&[u8]]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"MThd");
        out.extend_from_slice(&6u32.to_be_bytes());
        out.extend_from_slice(&format.to_be_bytes());
        out.extend_from_slice(&(tracks.len() as u16).to_be_bytes());
        out.extend_from_slice(&division.to_be_bytes());
        for track in tracks {
            out.extend_from_slice(b"MTrk");
            out.extend_from_slice(&(track.len() as u32).to_be_bytes());
            out.extend_from_slice(track);
        }
        out
    }

    #[test]
    fn round_trip_smf_format0_events() {
        let wanted = [note(60, 0.0, 0.5), note(64, 0.25, 0.75), note(67, 1.0, 1.5)];
        let parsed = midi_bytes_to_events(&events_to_midi_bytes(&wanted, 120.0)).unwrap();
        assert_eq!(parsed.len(), wanted.len());
        for (want, got) in wanted.iter().zip(&parsed) {
            assert_eq!(got.midi, want.midi);
            assert!(
                (got.start_sec - want.start_sec).abs() <= 0.002,
                "start {} vs {}",
                got.start_sec,
                want.start_sec
            );
            assert!(
                (got.end_sec - want.end_sec).abs() <= 0.002,
                "end {} vs {}",
                got.end_sec,
                want.end_sec
            );
            assert_eq!(got.avg_cents, 0.0);
            assert_eq!(got.confidence, 1.0);
            assert!(!got.is_active);
        }
        assert_eq!(parsed.iter().map(|e| e.id).collect::<Vec<_>>(), [1, 2, 3]);
    }

    #[test]
    fn parses_format1_with_tempo_change() {
        // Track 0: 120 BPM at tick 0, 240 BPM at tick 480.
        let conductor = [
            0x00, 0xFF, 0x51, 0x03, 0x07, 0xA1, 0x20, // 500_000 µs
            0x83, 0x60, 0xFF, 0x51, 0x03, 0x03, 0xD0, 0x90, // 250_000 µs
            0x00, 0xFF, 0x2F, 0x00,
        ];
        // Track 1: running-status NoteOn/NoteOff pairs, 60 then 62.
        let notes = [
            0x00, 0x90, 60, 100, // tick 0: on
            0x83, 0x60, 60, 0, // tick 480: running status, vel 0 = off
            0x00, 62, 100, // tick 480: on
            0x83, 0x60, 62, 0, // tick 960: off
            0x00, 0xFF, 0x2F, 0x00,
        ];
        let parsed = midi_bytes_to_events(&smf(1, 480, &[&conductor, &notes])).unwrap();
        assert_eq!(parsed.len(), 2);
        let times = [
            (parsed[0].midi, parsed[0].start_sec, parsed[0].end_sec),
            (parsed[1].midi, parsed[1].start_sec, parsed[1].end_sec),
        ];
        for (got, (midi, start, end)) in times.iter().zip([(60, 0.0, 0.5), (62, 0.5, 0.75)]) {
            assert_eq!(got.0, midi);
            assert!((got.1 - start).abs() < 1e-9, "start {} vs {start}", got.1);
            assert!((got.2 - end).abs() < 1e-9, "end {} vs {end}", got.2);
        }
        assert_eq!(parsed[0].id, 1);
        assert_eq!(parsed[1].id, 2);
    }

    #[test]
    fn pairs_note_off_from_another_format1_track() {
        // Track 0 holds the NoteOn and ends at tick 0; track 1 holds the matching NoteOff.
        let on = [0x00, 0x90, 60, 100, 0x00, 0xFF, 0x2F, 0x00];
        let off = [0x83, 0x60, 0x80, 60, 0, 0x00, 0xFF, 0x2F, 0x00];
        let parsed = midi_bytes_to_events(&smf(1, 480, &[&on, &off])).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].midi, 60);
        assert_eq!(parsed[0].start_sec, 0.0);
        assert!(
            (parsed[0].end_sec - 0.5).abs() < 1e-9,
            "expected the tick-480 NoteOff, got end {}",
            parsed[0].end_sec
        );
    }

    #[test]
    fn pairs_overlapping_same_pitch_notes() {
        // Same key retriggered before its first NoteOff: 0-200 and 100-300 ticks.
        let track = [
            0x00, 0x90, 60, 100, // on @ 0
            0x64, 0x90, 60, 100, // on @ 100
            0x64, 0x80, 60, 0, // off @ 200
            0x64, 0x80, 60, 0, // off @ 300
            0x00, 0xFF, 0x2F, 0x00,
        ];
        let parsed = midi_bytes_to_events(&smf(0, 480, &[&track])).unwrap();
        assert_eq!(parsed.len(), 2, "both NoteOns must survive");
        // 120 BPM, 480 PPQN => 960 ticks per second.
        let ticks = |sec: f64| sec * 960.0;
        let got: Vec<(f64, f64)> = parsed
            .iter()
            .map(|e| (ticks(e.start_sec), ticks(e.end_sec)))
            .collect();
        assert!((got[0].0 - 0.0).abs() < 1e-6, "first start {}", got[0].0);
        assert!((got[0].1 - 200.0).abs() < 1e-6, "first end {}", got[0].1);
        assert!((got[1].0 - 100.0).abs() < 1e-6, "second start {}", got[1].0);
        assert!((got[1].1 - 300.0).abs() < 1e-6, "second end {}", got[1].1);
    }

    #[test]
    fn merges_format1_tracks_by_absolute_tick_before_pairing() {
        // Track 0: NoteOn 60 at tick 100. Track 1: 62 on 0, off 50, then off 60 at 150.
        // Track-order pairing would close the tick-100 note at 50; absolute order gives
        // 62: 0-50 and 60: 100-150.
        let late_on = [0x64, 0x90, 60, 100, 0x00, 0xFF, 0x2F, 0x00];
        let early = [
            0x00, 0x90, 62, 100, // on @ 0
            0x32, 0x80, 62, 0, // off @ 50
            0x64, 0x80, 60, 0, // off @ 150
            0x00, 0xFF, 0x2F, 0x00,
        ];
        let parsed = midi_bytes_to_events(&smf(1, 480, &[&late_on, &early])).unwrap();
        assert_eq!(parsed.len(), 2);
        // 120 BPM, 480 PPQN => 960 ticks per second.
        let ticks = |sec: f64| sec * 960.0;
        assert_eq!(parsed[0].midi, 62);
        assert!((ticks(parsed[0].start_sec) - 0.0).abs() < 1e-6);
        assert!((ticks(parsed[0].end_sec) - 50.0).abs() < 1e-6);
        assert_eq!(parsed[1].midi, 60);
        assert!((ticks(parsed[1].start_sec) - 100.0).abs() < 1e-6);
        assert!((ticks(parsed[1].end_sec) - 150.0).abs() < 1e-6);
    }

    #[test]
    fn keeps_same_track_order_for_equal_tick_note_on_off() {
        // One track: NoteOn then NoteOff on the same key at tick 480, EndOfTrack at 960.
        // Off-first sorting would ignore the NoteOff and stretch the note to tick 960.
        let track = [
            0x83, 0x60, 0x90, 60, 100, // on @ 480
            0x00, 0x80, 60, 0, // off @ 480
            0x83, 0x60, 0xFF, 0x2F, 0x00, // EndOfTrack @ 960
        ];
        let parsed = midi_bytes_to_events(&smf(0, 480, &[&track])).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].midi, 60);
        // 120 BPM, 480 PPQN => 960 ticks per second; a zero-length note lasts one tick.
        assert!((parsed[0].start_sec * 960.0 - 480.0).abs() < 1e-6);
        assert!(
            (parsed[0].end_sec * 960.0 - 481.0).abs() < 1e-6,
            "expected one-tick note, got end tick {}",
            parsed[0].end_sec * 960.0
        );
    }

    #[test]
    fn closes_unclosed_note_at_its_own_track_end() {
        // Conductor track runs to tick 960; the open note's track ends at tick 100.
        let conductor = [
            0x00, 0xFF, 0x51, 0x03, 0x07, 0xA1, 0x20, // 120 BPM
            0x87, 0x40, 0xFF, 0x2F, 0x00, // EndOfTrack @ 960
        ];
        let open = [0x00, 0x90, 60, 100, 0x64, 0xFF, 0x2F, 0x00]; // EndOfTrack @ 100
        let parsed = midi_bytes_to_events(&smf(1, 480, &[&conductor, &open])).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].midi, 60);
        assert_eq!(parsed[0].start_sec, 0.0);
        assert!(
            (parsed[0].end_sec * 960.0 - 100.0).abs() < 1e-6,
            "unclosed note should end at its track's tick 100, got {}",
            parsed[0].end_sec
        );
    }

    #[test]
    fn rejects_invalid_and_smpte_midi() {
        assert!(midi_bytes_to_events(&[]).is_err());
        assert!(midi_bytes_to_events(b"not a midi file").is_err());

        let smpte = smf(0, 0xE250, &[]); // high bit set = SMPTE
        let err = midi_bytes_to_events(&smpte).unwrap_err();
        assert!(err.contains("SMPTE"), "unexpected error: {err}");

        assert!(midi_bytes_to_events(&smf(2, 480, &[])).is_err(), "format 2");
        assert!(midi_bytes_to_events(&smf(0, 0, &[])).is_err(), "zero PPQN");

        let mut truncated = smf(0, 480, &[&[0x00, 0x90, 60, 100]]);
        truncated.truncate(truncated.len() - 2);
        assert!(midi_bytes_to_events(&truncated).is_err(), "short track");
    }
}
