# Spec Delta

## Purpose

Enables importing Standard MIDI Files (SMF Format 0 and Format 1) as timeline note events in both DAW plugin and standalone modes, with click-to-audition synth playback.

## ADDED Requirements

### Requirement: SMF Format 0 and Format 1 parsing
The system MUST parse valid Standard MIDI Files (Format 0 and Format 1, PPQN ticks-per-quarter-note division) into chronological, completed note events with timing accuracy within 0.001 s of the file's tick-and-tempo map, `avg_cents = 0.0`, `confidence = 1.0`, and `is_active = false`.

#### Scenario: Round-trip exported SMF Format 0 file
- **WHEN** a Standard MIDI File exported by Notefy at 120.0 BPM (480 PPQN) containing 3 notes (including overlapping polyphonic notes) is parsed
- **THEN** the parser returns 3 completed note events with matching MIDI note numbers (0..=127), `start_sec` and `end_sec` within ±0.005 s of the original timestamps, `avg_cents == 0.0`, `confidence == 1.0`, and strictly increasing event IDs starting at 1

#### Scenario: Multi-track SMF Format 1 with mid-song tempo change
- **WHEN** a Format 1 SMF with 2 tracks (a tempo track switching from 120 BPM at tick 0 to 60 BPM at tick 480, and a note track with notes before and after tick 480 at 480 PPQN) is parsed
- **THEN** notes before tick 480 map at 0.500 s per 480 ticks (±0.001 s) and notes after tick 480 map at 1.000 s per 480 ticks (±0.001 s), merged and sorted by `(start_sec, midi, id)`

#### Scenario: Running status and Note-On velocity zero
- **WHEN** a track encodes consecutive Note-On messages using MIDI running status and terminates notes using Note-On with velocity 0
- **THEN** every note is paired with its corresponding velocity-0 Note-On end time with zero dropped or infinite-duration events

#### Scenario: Reject unsupported SMPTE division or corrupt header
- **WHEN** input bytes do not start with `MThd`, are truncated before a chunk length, use SMF Format 2, or specify an SMPTE negative division (bit 15 set)
- **THEN** the parser returns an explicit error without panicking and produces no `NaN` or `inf` values

#### Scenario: Unclosed note at end of track
- **WHEN** a valid SMF contains a Note-On without a matching Note-Off before `EndOfTrack`
- **THEN** the note is closed at the track's final tick timestamp (minimum duration 0.010 s if zero-length) rather than left open or dropped

### Requirement: Open and drag-and-drop MIDI files in the editor
The system MUST accept `.mid` and `.midi` files alongside `.wav`, `.mp3`, `.flac`, and `.ogg` audio files via both the File menu open dialog and window drag-and-drop, loading parsed notes onto the piano roll and Guitar Tab within 1.0 s for files up to 10,000 notes.

#### Scenario: Open MIDI file via File menu or drag-and-drop
- **WHEN** a user opens or drops a valid `.mid` or `.midi` file containing 4 notes
- **THEN** the existing board history is replaced with the 4 parsed note events, the playhead resets to 0.0 s, and loading state clears

#### Scenario: Corrupt MIDI file fails cleanly
- **WHEN** a user opens or drops a corrupt `.mid` file (invalid header or truncated track)
- **THEN** the loading indicator clears without crashing or panicking and the UI remains responsive

### Requirement: Synth auditioning for imported MIDI notes
The system MUST audition clicked notes from an imported MIDI file using the built-in reference-tone synthesizer at the active host sample rate (e.g., 44,100 Hz or 48,000 Hz) with non-zero output amplitude (> 0.01 peak) and zero audio-thread heap allocations.

#### Scenario: Clicking an imported MIDI note produces synth audio
- **WHEN** a `.mid` file is loaded and the user left-clicks a note block (e.g., A4 / MIDI 69)
- **THEN** the audition mixer outputs a non-silent synthesized reference tone (peak amplitude > 0.01) across all output channels with zero heap allocations on the audio thread

#### Scenario: Clicking a note in a loaded audio clip also produces audition audio
- **WHEN** a `.wav` audio clip is loaded and the user left-clicks a note block
- **THEN** the audition mixer outputs non-silent audition audio (peak amplitude > 0.01) across all output channels with zero heap allocations on the audio thread
