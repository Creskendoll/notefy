## ADDED Requirements

### Requirement: Extensible Fretted Instrument Profile

`notefy-dsp` SHALL define `InstrumentProfile` with open-string MIDI pitches ordered top-to-bottom in tab display order (index `0` = top staff line / highest string), per-string labels, and `max_fret >= 1`. It SHALL provide `InstrumentProfile::guitar_6_standard()` with strings `[64, 59, 55, 50, 45, 40]` (`["e", "B", "G", "D", "A", "E"]`) and `max_fret = 24` (playable MIDI `40..=88`).

#### Scenario: Standard 6-string guitar profile bounds
- **WHEN** `InstrumentProfile::guitar_6_standard()` is queried for string count, open pitches, and playable MIDI range
- **THEN** it reports `6` strings, open MIDI pitches `[64, 59, 55, 50, 45, 40]`, labels `["e", "B", "G", "D", "A", "E"]`, `max_fret == 24`, minimum playable MIDI `40`, and maximum playable MIDI `88`

#### Scenario: Non-6-string instrument profile compatibility
- **WHEN** `generate_tab_variants` is invoked with a custom 4-string bass profile (`[43, 38, 33, 28]`, `max_fret = 20`) or a 7-string guitar profile (`[64, 59, 55, 50, 45, 40, 35]`, `max_fret = 24`)
- **THEN** every emitted `TabNote` satisfies `string_idx < profile.strings.len()`, `fret <= profile.max_fret`, and `profile.strings[string_idx] + fret == midi`

---

### Requirement: Accurate MIDI-to-Fret Mapping and Unplayable Note Omission

For every placed `TabNote`, the solver SHALL guarantee `profile.strings[string_idx] + fret == midi` with `fret <= profile.max_fret`. Any input `NoteEvent` with a finite `start_sec` for which `profile.positions_for_midi(midi)` is empty SHALL be omitted from all variants and counted in `TabArrangement::omitted_count` (even on gapped custom tunings where `midi` falls inside `playable_midi_range()`).

#### Scenario: Standard guitar out-of-range notes omitted and counted
- **WHEN** `generate_tab_variants` receives 3 notes: MIDI `36` (C2, below E2), MIDI `64` (E4, playable), and MIDI `90` (F#6, above E6) on the standard 6-string guitar profile
- **THEN** `omitted_count` equals `2`, at least 1 variant is returned, and every variant contains only the MIDI `64` note with `open_midi + fret == 64`

#### Scenario: Empty or hostile input never panics or emits non-finite values
- **WHEN** `generate_tab_variants` receives `&[]`, or notes with `NaN`/`inf` `start_sec`/`end_sec`, or `end_sec < start_sec`, or exclusively out-of-range MIDI notes (`21` and `108`)
- **THEN** it completes without panicking, emits zero `NaN`/`inf` timestamps, and returns `variants.is_empty()` when no playable notes exist

---

### Requirement: Polyphonic Chord Voicing and String Conflict Resolution

Playable notes starting within `30 ms` (`0.030 s`) of a chord group's earliest onset SHALL be assigned to distinct strings. Groups exceeding `profile.strings.len()` notes SHALL keep at most `profile.strings.len()` notes (prioritized by `confidence` desc, `midi` asc, `id` asc) and add dropped notes to `omitted_count`. Unresolvable same-string collisions SHALL omit the lower-priority note and increment `omitted_count`.

#### Scenario: Playable triad assigned to distinct strings
- **WHEN** `generate_tab_variants` receives a simultaneous C major triad (MIDI `48`, `52`, `55`, `60`, `64` all at `start_sec = 1.0`)
- **THEN** in every returned variant all 5 notes are placed on 5 distinct strings (`string_idx` values are pairwise unequal)

#### Scenario: More than 6 simultaneous notes overflow cleanly
- **WHEN** `generate_tab_variants` receives 8 simultaneous playable notes at `start_sec = 0.5` on the 6-string guitar profile
- **THEN** every returned variant places at most 6 notes on 6 distinct strings and `omitted_count >= 2`

#### Scenario: Same-string conflict omits lower-priority note
- **WHEN** `generate_tab_variants` receives simultaneous MIDI `40` (confidence `0.9`) and MIDI `41` (confidence `0.5`) at `start_sec = 0.0` (both only playable on string 6)
- **THEN** every returned variant places MIDI `40` on string index `5` fret `0`, omits MIDI `41`, and reports `omitted_count == 1`

---

### Requirement: Position-Clustered Ergonomic Optimization and Live-Note Invariance

The solver SHALL cluster sequential notes within `<= 5` frets (`MAX_CLUSTER_FRETS = 5`) while permitting jumps `> 5` frets when needed, pruning voicings per zone (`MAX_ZONE_CANDIDATES = 12`). Fast transitions (`< 0.25 s` at `2.0x`, `< 0.50 s` at `1.5x`) SHALL penalize jumps more than slow ones (`>= 0.50 s` at `1.0x`), and previous-group overlaps (`> 0.015 s`) SHALL penalize same-string reuse. Active notes (`is_active == true`) SHALL be normalised (`end_sec = +inf`, `confidence = 1.0`).

#### Scenario: Scalar passage stays clustered within 5 frets
- **WHEN** `generate_tab_variants` receives an ascending A minor pentatonic run (MIDI `57, 60, 62, 64, 67, 69` spaced `0.15 s` apart)
- **THEN** Variant 1 has a total fretted span `(max_fretted - min_fretted) <= 5` (excluding open strings)

#### Scenario: Unavoidable wide range jump succeeds without dropping notes
- **WHEN** `generate_tab_variants` receives MIDI `40` (E2, fret 0 only) followed `0.5 s` later by MIDI `88` (E6, fret 24 only)
- **THEN** both notes are placed (`omitted_count == 0`) on string index `5` fret `0` and string index `0` fret `24` respectively

#### Scenario: Sustaining active note produces invariant output
- **WHEN** `generate_tab_variants` is called twice on the same events where the active note's `end_sec` and `confidence` change while `is_active == true`
- **THEN** both calls return equal `TabArrangement` values

#### Scenario: Golden riff ergonomic fingering and 10k-note performance
- **WHEN** `generate_tab_variants` is called on a golden open-position C major / G major riff, or on `10,000` polyphonic `NoteEvent`s
- **THEN** the golden riff's Variant 1 matches the expected open-position fret assignments, and the `10,000`-note run completes without panicking within `50 ms` (in release mode)

---

### Requirement: Up to 3 Distinct Deduplicated Variations Ordered Headstock-to-Body

When at least 1 playable note exists, `generate_tab_variants` SHALL return `1..=3` (`MAX_TAB_VARIANTS = 3`) deduplicated variations deterministically ordered ascending by `mean_fret` (tie-break: `median_fret` asc, then first-note fret asc), progressing from headstock (top of neck) to guitar body, dropping any subsequent variant whose `mean_fret` is within `< 2.0` (`MIN_VARIANT_MEAN_GAP = 2.0`) of the last kept variant.

#### Scenario: Mid-range melody produces multiple distinct headstock-to-body variations
- **WHEN** `generate_tab_variants` receives a mid-register melody playable across open, mid, and upper neck positions (MIDI `64, 67, 69, 71, 72` spaced `0.25 s` apart)
- **THEN** it returns `2` or `3` distinct variants, and for every `i < j`, `variants[j].mean_fret - variants[i].mean_fret >= 2.0` with no two variants having identical `(event_id, string_idx, fret)` sequences

#### Scenario: Single-position note deduplicates to 1 variant
- **WHEN** `generate_tab_variants` receives only MIDI `40` (E2, playable only at string index `5` fret `0`)
- **THEN** it returns exactly `1` variant (`variants.len() == 1`)

#### Scenario: Determinism across repeated invocations
- **WHEN** `generate_tab_variants` is called twice with the same `&[NoteEvent]` and `InstrumentProfile`
- **THEN** both calls return equal `TabArrangement` values (`a == b`)
