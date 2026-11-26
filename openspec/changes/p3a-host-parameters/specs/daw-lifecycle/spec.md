# Spec Delta

## Purpose
Defines VST3 host lifecycle compliance (`initialize`, `reset`, window resize persistence, variable buffer sizes) for FL Studio and other DAWs.

## ADDED Requirements

### Requirement: DAW Lifecycle and Reset Handling
Notefy SHALL handle host `initialize()` (including sample-rate changes), `reset()`, buffer-size changes (1 … 4096 samples, including 0-length blocks), and editor close/reopen cycles without stale state, crashes, or audio dropouts, re-applying the `Noise Gate` parameter after every detector `prepare()`.

#### Scenario: Window closed and reopened during playback
- **WHEN** the user closes the Notefy plugin window in FL Studio and reopens it while audio is playing
- **THEN** the window restores its previous size, discards stale data, and resumes live note visualization within 100 ms

#### Scenario: Window size persistence across project reload
- **WHEN** the user resizes the window to 1200×700, saves the `.flp`, closes FL Studio, and reopens the project and the plugin window
- **THEN** the window opens at 1200×700

#### Scenario: Gate survives re-initialization
- **WHEN** the host changes the sample rate (re-`initialize()`) with `Noise Gate = −35 dB`
- **THEN** the detector uses −35 dB, not the default −50 dB, immediately after re-initialization

#### Scenario: Buffer-size sweep
- **WHEN** the host cycles buffer sizes 64, 256, 1024, 4096 during playback
- **THEN** detection continues without gaps in the timeline and without audio glitches
