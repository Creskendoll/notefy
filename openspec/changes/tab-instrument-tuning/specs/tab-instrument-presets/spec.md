# Tab Instrument Presets Specification

## Purpose

Defines the built-in fretted instrument presets, open-string tuning definitions, string label rules, and multi-instrument tablature solver constraints.

## ADDED Requirements

### Requirement: Built-in default instrument presets
The system SHALL provide 7 built-in fretted instrument presets with exact standard open-string MIDI pitches (ordered top-to-bottom in tablature staff display order, index `0` = top staff line), string labels, and fret counts:

| Stable ID | Display Name | Open MIDI (top-to-bottom) | Standard Labels | `max_fret` | Playable MIDI Range |
|---|---|---|---|---|---|
| `builtin:guitar-6` | `Guitar (6-String Standard)` | `[64, 59, 55, 50, 45, 40]` | `["e", "B", "G", "D", "A", "E"]` | `24` | `40..=88` (E2..E6) |
| `builtin:guitar-7` | `Guitar (7-String Standard)` | `[64, 59, 55, 50, 45, 40, 35]` | `["e", "B", "G", "D", "A", "E", "B"]` | `24` | `35..=88` (B1..E6) |
| `builtin:guitar-8` | `Guitar (8-String Standard)` | `[64, 59, 55, 50, 45, 40, 35, 30]` | `["e", "B", "G", "D", "A", "E", "B", "F#"]` | `24` | `30..=88` (F#1..E6) |
| `builtin:bass-4` | `Bass (4-String Standard)` | `[43, 38, 33, 28]` | `["G", "D", "A", "E"]` | `24` | `28..=67` (E1..G4) |
| `builtin:bass-5` | `Bass (5-String Standard)` | `[43, 38, 33, 28, 23]` | `["G", "D", "A", "E", "B"]` | `24` | `23..=67` (B0..G4) |
| `builtin:ukulele-4` | `Ukulele (4-String Standard)` | `[69, 64, 60, 67]` | `["A", "E", "C", "G"]` | `18` | `60..=87` (C4..D#6) |
| `builtin:mandolin-4` | `Mandolin (4-Course Standard)` | `[76, 69, 62, 55]` | `["E", "A", "D", "G"]` | `20` | `55..=96` (G3..C7) |

#### Scenario: Built-in presets expose exact standard tunings and bounds
- **WHEN** the application requests the built-in instrument catalog
- **THEN** it SHALL return all 7 instruments in the exact order listed above, with `Guitar (6-String Standard)` at index `0`, matching every open MIDI value, string label, `max_fret`, and `playable_midi_range()`

#### Scenario: Unknown built-in ID lookup fails cleanly
- **WHEN** a caller looks up a built-in instrument by an unknown ID (e.g., `"builtin:banjo-5"` or `""`)
- **THEN** the lookup SHALL return `None` without panicking

### Requirement: Automatic string labels for custom or edited strings
When a string is added or its open MIDI pitch is changed from a built-in preset, the system SHALL derive its display label from its MIDI note (`0..=127`) using pitch class plus octave (e.g., MIDI `40` -> `"E2"`, MIDI `30` -> `"F#1"`, MIDI `67` -> `"G4"`) so edited tunings always display unambiguous pitch labels in the gutter and tooltips.

#### Scenario: Custom tuning generates octave-qualified labels
- **WHEN** a custom profile is constructed from MIDI pitches `[64, 59, 55, 50, 45, 38]` (Drop D)
- **THEN** its generated labels SHALL be `["E4", "B3", "G3", "D3", "A2", "D2"]` (using sharp spelling by default) and `string_labels.len()` SHALL equal `strings.len()`

#### Scenario: Out-of-range MIDI values are clamped when generating labels
- **WHEN** a caller passes a MIDI pitch outside the editable range (`< 21` or `> 108`) to the string label helper
- **THEN** label generation SHALL still return a valid non-empty note label for any `u8` in `0..=127` and `"?"` for `> 127` without panicking

### Requirement: Multi-instrument and re-entrant tab solver correctness
The tablature solver SHALL adapt to any valid `InstrumentProfile` with `1..=12` strings and `1..=36` frets, including re-entrant tunings where a lower-positioned staff line has a higher open pitch than an adjacent string (such as Ukulele G4=67 below C4=60).
- Every placed `TabNote` SHALL satisfy `note.string_idx < profile.strings.len()`, `note.fret <= profile.max_fret`, and `profile.strings[note.string_idx] + note.fret == note.midi`.
- Simultaneous chord size per group SHALL be capped at `profile.strings.len()`, counting dropped notes in `omitted_count`.
- Voicing enumeration per chord group SHALL be bounded by `MAX_ENUMERATED_VOICINGS = 2048` so solving 8-note chords on 8- to 12-string instruments completes deterministically in under `50 ms` on a single CPU thread.

#### Scenario: Re-entrant Ukulele tuning places G4 on open 4th string and omits bass notes
- **WHEN** `generate_tab_variants` is called with `Ukulele (4-String Standard)` (`[69, 64, 60, 67]`, `max_fret = 18`) on notes `[C4 (60), E4 (64), G4 (67), A4 (69), E2 (40)]`
- **THEN** `E2 (40)` SHALL be omitted (`omitted_count == 1`), the four in-range notes SHALL be placed with `fret <= 18` and `strings[string_idx] + fret == midi`, and the lowest-position variant SHALL place `G4` on string index `3` fret `0` (or another valid open/low position with `mean_fret <= 3.0`)

#### Scenario: 4-string bass omits simultaneous 5th note and places low E1
- **WHEN** `generate_tab_variants` is called with `Bass (4-String Standard)` on a 5-note simultaneous chord `[E1 (28), A1 (33), D2 (38), G2 (43), B2 (47)]`
- **THEN** at most `4` notes SHALL be placed in that chord group, `omitted_count` SHALL be at least `1`, and `E1 (28)` SHALL be placed at `(string_idx = 3, fret = 0)`

#### Scenario: 8-string guitar places low F#1 and stays bounded on dense 8-note chords
- **WHEN** `generate_tab_variants` is called with `Guitar (8-String Standard)` on an 8-note simultaneous chord spanning `F#1 (30)` to `E4 (64)`
- **THEN** `F#1 (30)` SHALL be placed at `(string_idx = 7, fret = 0)`, all placed notes SHALL use distinct `string_idx` values in `0..8`, and the solver SHALL complete without exceeding `MAX_ENUMERATED_VOICINGS = 2048` voicings per group

#### Scenario: Empty or zero-string profile returns empty arrangement
- **WHEN** `generate_tab_variants` is called with an `InstrumentProfile` whose `strings` vector is empty
- **THEN** it SHALL return `TabArrangement { variants: vec![], omitted_count: 0 }` without panicking
