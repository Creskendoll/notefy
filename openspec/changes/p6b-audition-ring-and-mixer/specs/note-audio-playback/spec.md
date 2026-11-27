# Spec Delta: note-audio-playback

## Purpose

Plays back audio for any clicked note through the plugin output using a lock-free SPSC ring buffer, slicing imported audio clips when present or synthesizing a pitch-accurate tone otherwise.

## ADDED Requirements

### Requirement: Real-time-safe audio-thread audition mixing
`NotefyPlugin` SHALL mix samples from the UI-to-audio audition ring buffer into all output channels inside `process()` without heap allocations, locks, or blocking, even when capture is paused.

#### Scenario: Audition samples mix cleanly into output with zero allocations
- **WHEN** `1024` samples are pushed to `audition_tx` and `process_channels()` runs inside `assert_no_alloc`
- **THEN** the output channels SHALL equal input + audition samples and zero allocations SHALL occur

### Requirement: Clip slicing and fallback tone synthesis
`AuditionPlayer` SHALL slice `[start_sec, end_sec]` from `LoadedClip` when available (resampling if needed) and SHALL synthesize a finite, click-free tone at the note's frequency when no clip is loaded.

#### Scenario: Clip slice extracts expected sample count with fade envelope
- **WHEN** `AuditionPlayer::trigger()` is called with a `0.5 s` `NoteEvent` and a `48_000 Hz` `LoadedClip`
- **THEN** `AuditionPlayer` SHALL queue `~24_000` finite samples with first and last samples tapered near `0.0`

#### Scenario: Fallback synthesis produces pitch-accurate finite tone
- **WHEN** `AuditionPlayer::trigger()` is called with `clip = None` and `midi = 69, avg_cents = 0.0, a4_hz = 440.0`
- **THEN** `AuditionPlayer` SHALL queue finite samples within `[-1.0, 1.0]` at `440.0 Hz`
