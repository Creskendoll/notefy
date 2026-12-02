## ADDED Requirements

### Requirement: Lock-free live audio capture buffering

In VST3/CLAP mode, `NotefyPlugin::capture()` SHALL downmix live input to mono (`0.5 * (L + R)` for stereo, `sample` for mono) and push samples to a lock-free `rtrb::Producer<f32>` with zero allocations or locks. The UI thread SHALL drain this ring into a buffer capped at `600 s` (`28_800_000` samples at `48000 Hz`). Clearing history, loading a file, or changing sample rate MUST reset the buffer.

#### Scenario: Live recording buffers mono PCM with zero audio-thread allocations
- **WHEN** `process_channels()` runs with editor open and host playing at `48000 Hz` for `1.0 s`
- **THEN** `48000` mono `f32` samples are pushed to the capture ring with zero heap allocations and zero locks on the audio thread, and the UI pipeline accumulates them into the live audio buffer

#### Scenario: Live audio buffer respects 10-minute memory cap
- **WHEN** live recording exceeds `600 s` of audio at `48000 Hz`
- **THEN** the UI buffer stops growing beyond `28_800_000` samples (preserving the captured prefix up to the cap) without panicking or allocating unbounded memory

#### Scenario: Standalone mode and closed editor do not push live capture samples
- **WHEN** the plugin is in standalone mode or the editor is closed
- **THEN** zero samples are pushed to the live audio capture ring

### Requirement: Automatic debounced re-analysis on detection setting change

When buffered audio exists (loaded clip or live capture) and any detection parameter (`noise_gate_db`, `max_voices`, `min_confidence`, `min_note_ms`, `a4_hz`) changes, the system SHALL schedule background re-analysis after a `150 ms` debounce without re-decoding from disk. Display-only parameters MUST NOT trigger re-analysis. Starting a new job MUST cancel any in-flight job.

#### Scenario: Changing a detection setting re-analyzes a loaded audio clip
- **WHEN** an audio file is loaded and analyzed, no manual edits have been made, and the user changes `Noise Gate` from `-50 dB` to `-35 dB`
- **THEN** after `150 ms` with no further detection-setting changes, a background re-analysis job runs on the in-memory decoded PCM samples with the updated settings and replaces the timeline notes on completion

#### Scenario: Changing a detection setting re-analyzes live-recorded DAW audio
- **WHEN** live DAW audio has been recorded into the live audio buffer, recording is currently idle (not actively receiving new frames), no manual edits exist, and the user changes `Min Note Duration` from `40 ms` to `80 ms`
- **THEN** after `150 ms`, a background re-analysis job runs on the buffered live PCM samples and updates the timeline notes

#### Scenario: Rapid slider drag coalesces into a single re-analysis job
- **WHEN** the user drags `Min Confidence` continuously for `500 ms`, producing 30 intermediate parameter values
- **THEN** intermediate values reset the `150 ms` debounce timer so at most one re-analysis job runs once the drag settles

#### Scenario: Display-only setting change does not trigger re-analysis
- **WHEN** audio is loaded and the user toggles `Show Confidence Meter`, `Tab`, `Accidentals`, or `Tab Variant`
- **THEN** no re-analysis job is scheduled or started

#### Scenario: No buffered audio (empty or MIDI-only import) does not trigger re-analysis
- **WHEN** only a `.mid` file was imported (no audio PCM buffered) or the timeline is empty, and the user changes `Noise Gate`
- **THEN** no re-analysis job is scheduled and existing MIDI notes remain untouched

### Requirement: Manual edit protection before re-analysis

The system SHALL track whether the user has manually created, moved, resized, or deleted any note since the last analysis or file load (`has_manual_edits`). If `has_manual_edits` is `true` when a detection-affecting setting changes while buffered audio exists, the system MUST NOT automatically overwrite the timeline notes; instead it MUST display a non-blocking inline confirmation banner offering `Re-analyze (discard edits)` and `Keep edits` actions.

#### Scenario: Changing detection setting after manual edit shows confirmation banner
- **WHEN** an audio file is loaded, the user manually moves or deletes a note, and then changes `Max Voices` from `1` to `4`
- **THEN** the edited notes remain unchanged and an inline banner appears with `Re-analyze (discard edits)` and `Keep edits` buttons

#### Scenario: Confirming Re-analyze discards edits and runs re-analysis
- **WHEN** the manual-edit confirmation banner is visible and the user clicks `Re-analyze (discard edits)`
- **THEN** the banner dismisses, `has_manual_edits` resets to `false`, and background re-analysis runs immediately with the current detection settings

#### Scenario: Clicking Keep edits dismisses banner and preserves manual edits
- **WHEN** the manual-edit confirmation banner is visible and the user clicks `Keep edits`
- **THEN** the banner dismisses and all manually edited notes remain intact until another detection setting changes
