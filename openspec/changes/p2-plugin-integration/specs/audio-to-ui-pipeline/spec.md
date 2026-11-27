# Spec Delta

## Purpose
Defines the end-to-end lock-free pipeline connecting `PitchDetector`, `NoteTracker`, `NoteHistory`, and `NotefyUi` inside `notefy-plugin`, including lifecycle edge cases.

## ADDED Requirements

### Requirement: Lock-Free Audio-to-UI Streaming
`NotefyPlugin` SHALL transfer `PitchEstimate` frames from `process()` to the editor thread via a bounded (256) `rtrb` ring buffer without blocking, locking, or allocating; SHALL drop frames (counting them) when the ring is full; SHALL skip pitch detection while the editor is closed; and SHALL leave audio samples bit-identical.

#### Scenario: Editor closed during audio playback
- **WHEN** audio plays in the host with the Notefy window closed, for longer than the ring could hold (> 1.4 s)
- **THEN** `process()` neither blocks nor allocates (debug `assert_process_allocs` stays silent), the output stays bit-identical to the input, and no stale 1.4 s burst is shown when the editor is reopened

#### Scenario: Ring buffer full
- **WHEN** the consumer is not drained while 2 s of audio are processed (editor open but UI throttled)
- **THEN** the oldest-enqueued 256 frames are kept, further frames are dropped and counted in `dropped_frames`, and audio is unaffected

### Requirement: End-to-End Real-Time Note Visualization
When the editor is open, it SHALL drain ring frames into `NoteTracker` and `NoteHistory` every UI frame, pass a `VisualizerSnapshot` (with `accidental_style`, `window_sec`, `sample_rate`) to `NotefyUi::show()`, and apply returned `UiActions` (`clear_history`, `toggle_accidental_style`).

#### Scenario: Live instrument track in a host
- **WHEN** a plain guitar or piano melody plays through Notefy
- **THEN** the HUD shows the stabilized note + tuning cents and the timeline scrolls matching `NoteEvent` blocks at ~60 fps with end-to-end display latency below 200 ms for notes ≥ 110 Hz

#### Scenario: Automated end-to-end melody
- **WHEN** `tests/pipeline.rs` feeds the scripted melody (E2, G2, A2, silence, A0, A4, C6) at 44.1 and 48 kHz in 64- and 512-sample blocks
- **THEN** exactly six `NoteEvent`s with MIDI 40, 43, 45, 21, 69, 84 are produced, `start_sec` within ±60 ms for short-window notes (≥ 75 Hz) and ±100 ms for long-window notes (< 75 Hz, e.g. A0), and `end_sec` within ±100 ms of the script

### Requirement: Lifecycle Handling (reset, sample rate, stall)
The plugin SHALL react to host `reset()` and `initialize()` (including sample-rate changes) by resetting the detector and signalling the UI through `reset_epoch`, so the UI discards stale frames and resets tracker and history; and SHALL close the active note when no estimates arrive for more than 250 ms of wall-clock time.

#### Scenario: Host reset mid-note
- **WHEN** the host calls `reset()` (or restarts transport with a reset) while a note is active
- **THEN** the UI resets within one frame, no note with a timestamp from the previous epoch remains, and no panic occurs even though `timestamp_samples` restarts at 0

#### Scenario: Stalled processing
- **WHEN** the host stops calling `process()` (smart-disable) while a note is active
- **THEN** after 250 ms the note is closed (`is_active == false`), the HUD shows `--`, and the timeline stops scrolling (audio time)

#### Scenario: Sample-rate change
- **WHEN** the host re-initializes at 96 kHz after running at 48 kHz
- **THEN** the detector is re-prepared (allocation allowed in `initialize`), the tracker sample rate follows `sample_rate_bits`, and detection continues correctly
