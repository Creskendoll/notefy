# Spec Delta

## Purpose
Defines host-persisted `nih-plug` parameters so user tuning, gating, and display preferences save with DAW projects and presets.

## ADDED Requirements

### Requirement: Persistent Plugin Parameters
Notefy SHALL expose `Noise Gate` (−80…−20 dB, default −50), `Min Confidence` (0.30…0.95, default 0.60), `A4 Reference` (415…466 Hz, default 440.0), `Min Note Duration` (10…200 ms, default 40), `Timeline Window` (2…30 s, default 10) and `Accidentals` (Sharps/Flats, default Sharps) as `nih-plug` parameters with the stable IDs `noise_gate`, `min_confidence`, `a4_hz`, `min_note_ms`, `window_sec`, `accidental`, editable from a collapsible Settings panel and from the HUD `#`/`b` button.

#### Scenario: DAW project save and reload
- **WHEN** the user sets `A4 Reference` to `432.0 Hz` and `Accidentals` to `Flats` in FL Studio, saves the `.flp`, and reopens it
- **THEN** Notefy restores `432.0 Hz` and `Flats` automatically and the first detected `A` shows as `A4` with ≈ 0 cents on a 432 Hz tone

#### Scenario: Parameters reach their consumers
- **WHEN** `Noise Gate` is raised from −50 to −30 dB while a −40 dBFS tone plays
- **THEN** the detector reports the tone as unvoiced within one process block; likewise changing `Min Note Duration` to 100 ms makes notes shorter than 100 ms disappear from the timeline

#### Scenario: HUD toggle writes the parameter
- **WHEN** the user clicks the `#`/`b` button
- **THEN** the `Accidentals` parameter changes through `ParamSetter` (host sees the change/automation, project marked dirty) and labels switch immediately

#### Scenario: Parameter identity is stable
- **WHEN** the unit tests inspect `NotefyParams`
- **THEN** IDs, defaults and ranges equal the table above exactly

### Requirement: Real-Time-Safe Parameter Access
The audio thread SHALL read only `noise_gate` from the parameters (via the lock-free `.value()`), once per `process()`, without allocation, and SHALL NEVER call `ParamSetter`.

#### Scenario: Debug allocation guard
- **WHEN** a debug build with `assert_process_allocs` processes audio while the gate parameter is automated
- **THEN** no allocation abort occurs
