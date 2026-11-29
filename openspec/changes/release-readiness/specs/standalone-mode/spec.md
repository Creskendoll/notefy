# Spec Delta

## Purpose

Provides a DAW-free standalone desktop mode across Windows, macOS (Apple Silicon), and Linux that hides DAW-specific controls and disables live audio input recording while preserving file import, visualization, Guitar Tab, MIDI export, and note auditioning.

## ADDED Requirements

### Requirement: Hide DAW-specific UI controls in standalone mode
The system MUST hide the top-bar `Follow Host` toggle (and its separator) and the Settings drawer `Silence Auto-Stop` row whenever running in standalone mode, while keeping both controls visible in DAW plugin mode (VST3 and CLAP).

#### Scenario: Standalone mode hides Follow Host and Silence Auto-Stop
- **WHEN** the UI renders in standalone mode at 900×520 px with the Settings drawer expanded
- **THEN** neither the `Follow Host` button nor the `Silence Auto-Stop` label/slider is rendered (bounding rect width == 0.0) and `toggle_follow_host` is never emitted

#### Scenario: DAW plugin mode keeps Follow Host and Silence Auto-Stop visible
- **WHEN** the UI renders in DAW plugin mode (VST3 or CLAP) at 900×520 px with the Settings drawer expanded
- **THEN** the `Follow Host` button is rendered in the top bar (width > 0.0) and `Silence Auto-Stop` is rendered in Settings (enabled when `Follow Host` is off, disabled when on)

#### Scenario: Standalone keeps file-analysis settings available
- **WHEN** the Settings drawer is expanded in standalone mode
- **THEN** `Max Voices`, `Noise Gate`, `Min Confidence`, `Min Note Duration`, `Accidentals`, `Show Confidence Meter`, and `A4 Reference` remain visible and interactive

### Requirement: Disable live audio input capture in standalone mode
The system MUST skip live audio input pitch detection on the audio thread in standalone mode (processing 0 input samples into the pitch detector) while continuing to mix queued click-to-audition samples into output channels with zero heap allocations.

#### Scenario: Live input audio produces zero captured notes in standalone mode
- **WHEN** the plugin is initialized with the standalone API at 48,000 Hz and receives 10 consecutive 512-sample blocks of a 440 Hz sine wave with the editor open
- **THEN** the pitch detector processes 0 samples, pushes 0 frames to the UI ring buffer, and performs 0 heap allocations on the audio thread

#### Scenario: Click-to-audition still plays output audio in standalone mode
- **WHEN** a user clicks a note from an opened audio or MIDI file in standalone mode at 48,000 Hz
- **THEN** the audition mixer sums non-zero audio samples (peak > 0.01) into all output channels during `process()` with zero heap allocations

#### Scenario: Empty audio buffer in standalone mode is a no-op
- **WHEN** `process()` receives a 0-sample buffer (`&[]`) in standalone mode
- **THEN** it returns `ProcessStatus::Normal` without panicking, allocating, or emitting `NaN`/`inf`

### Requirement: File menu exposes audio and MIDI open actions
The system MUST expose both `Open Audio...` (`.wav`, `.mp3`, `.flac`, `.ogg`) and `Open MIDI...` (`.mid`, `.midi`) in the `File` submenu in both standalone and DAW plugin modes.

#### Scenario: Open MIDI menu item triggers MIDI file dialog action
- **WHEN** a user opens the `File` menu and clicks `Open MIDI...`
- **THEN** the UI emits `open_midi = true` on that frame and closes the submenu
