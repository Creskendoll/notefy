# Spec Delta

## Purpose

Defines input sanitization, voice eviction priority, history ordering, precomputed multi-F0 analysis, tab solver omission counting, and linear-time instrument library loading in `notefy-dsp`.

## ADDED Requirements

### Requirement: PitchDetector rejects extreme and invalid sample rates
`PitchDetector::prepare(sample_rate)` SHALL accept finite sample rates in `1_000.0..=384_000.0` Hz. Any `sample_rate` outside this range (including `0.0`, negative values, `NaN`, `inf`, `1e9`, or `f32::MAX`) MUST leave the detector unprepared (`state = None`) without panicking or allocating large buffers, and subsequent `push_samples_poly` / `push_stereo_poly` calls MUST be zero-allocation no-ops.

#### Scenario: Extreme sample rate does not panic or OOM
- **WHEN** `PitchDetector::prepare` is called with `f32::MAX`, `1e9`, `500.0`, `0.0`, `-48_000.0`, or `f32::NAN`
- **THEN** `prepare` returns cleanly without panicking, and pushing 512 samples emits zero `PitchFrame` callbacks

#### Scenario: Standard sample rates remain accepted
- **WHEN** `PitchDetector::prepare` is called with `44_100.0`, `48_000.0`, `96_000.0`, or `192_000.0` Hz
- **THEN** detection functions normally across A0 (27.5 Hz) to C7 (2093 Hz)

### Requirement: NoteTracker config sanitization, voice eviction priority, and unique IDs
`TrackerConfig::sanitized` SHALL sanitize `a4_hz` to `440.0` when non-finite or `<= 0.0`, and clamp `hysteresis_cents` to `0.0..=100.0` (fallback `15.0`). When `max_voices` shrinks, `NoteTracker` SHALL evict `Candidate` slots before `Active` slots and close evicted actives at `act.last_valid_sec`. Confirmed note IDs SHALL be strictly greater than all existing `NoteHistory` IDs.

#### Scenario: Shrinking max_voices evicts candidates before sounding active notes
- **WHEN** 2 `Active` notes and 2 `Candidate` slots exist and `max_voices` is reduced from `4` to `2`
- **THEN** both `Candidate` slots are evicted and both `Active` notes remain active in `NoteHistory`

#### Scenario: Invalid a4_hz and extreme hysteresis_cents are sanitized
- **WHEN** `TrackerConfig` is configured with `a4_hz = f32::NAN` and `hysteresis_cents = 1e38`
- **THEN** `a4_hz` falls back to `440.0`, `hysteresis_cents` clamps to `100.0`, a 440 Hz tone detects MIDI 69 (A4), and emitted `avg_cents` is finite

#### Scenario: Tracker IDs never collide with manually inserted history notes
- **WHEN** `NoteHistory::insert_manual_note` inserts notes with IDs `1` and `2` before `NoteTracker` confirms its first note
- **THEN** the confirmed tracker note receives ID `>= 3`

### Requirement: NoteHistory maintains start_sec chronological order on begin_event
`NoteHistory::begin_event` SHALL preserve non-decreasing `start_sec` ordering across `events` even when a new live event starts earlier than an existing manual note (e.g. `start_sec < back.start_sec`), so subsequent `insert_manual_note` and `update_note` binary searches remain valid.

#### Scenario: Out-of-order begin_event preserves sorted invariant
- **WHEN** a manual note is inserted at `start_sec = 10.0` and `begin_event` is then called at `start_sec = 5.0`, followed by `insert_manual_note` at `start_sec = 7.0`
- **THEN** `history.events()` is ordered `[5.0, 7.0, 10.0]`

### Requirement: MultiF0Workspace octave-guard confidence and precomputed bin ranges
When `MultiF0Workspace::analyze` switches a candidate to its sub-octave (`sub_i`), it SHALL recompute the emitted voice `confidence` from `sub_sal` rather than reusing the upper-octave salience. Per-candidate harmonic bin ranges `(lo, hi)` SHALL be precomputed once during workspace construction (`prepare`) and reused with zero heap allocations during `analyze`.

#### Scenario: Sub-octave switch emits sub-octave confidence and zero allocations
- **WHEN** `MultiF0Workspace::analyze` runs in polyphonic mode (`max_voices = 8`) at 48,000 Hz under `assert_no_alloc`
- **THEN** zero heap allocations occur, and when the sub-octave guard fires, the voice confidence matches `(sub_sal / total_sal).clamp(0.0, 1.0)` within `±1e-6`

### Requirement: Tab solver counts omitted notes when instrument has zero strings
`generate_tab_variants(events, profile)` SHALL return `omitted_count` equal to the number of finite-onset input events when `profile.strings` is empty and `events` is non-empty.

#### Scenario: Empty instrument profile omits all finite-onset events
- **WHEN** `generate_tab_variants` is called with 3 finite-onset `NoteEvent`s and an `InstrumentProfile` with `strings: vec![]`
- **THEN** `arrangement.variants` is empty and `arrangement.omitted_count == 3`

### Requirement: Linear-time InstrumentLibrary deserialization and verified surrogate-pair decoding
`InstrumentLibrary::from_json_lossy` SHALL validate IDs and unique names against static built-in metadata and references to `self.custom` without rebuilding built-in `InstrumentEntry` vectors per item, running in `O(N)` allocations for `N` custom instruments. JSON Unicode surrogate-pair decoding SHALL be tested with actual `\uD834\uDD1E` escape sequences.

#### Scenario: Escaped Unicode surrogate pair decodes to U+1D11E
- **WHEN** `InstrumentLibrary::from_json_lossy` parses a custom instrument whose JSON name contains the literal 12-character escape sequence `\uD834\uDD1E`
- **THEN** the decoded instrument name contains `'𝄞'` (`\u{1D11E}`)

#### Scenario: Loading 200 custom instruments completes without quadratic slowdown
- **WHEN** `InstrumentLibrary::from_json_lossy` parses a JSON payload with 200 distinct custom instruments
- **THEN** all 200 custom instruments load in `< 50 ms` with unique IDs and names
