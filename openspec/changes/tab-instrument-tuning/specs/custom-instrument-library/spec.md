# Custom Instrument Library Specification

## Purpose

Defines custom instrument management (create, edit, rename, delete, built-in protection), validation constraints, zero-dependency JSON serialization, user-global file persistence, and DAW project state persistence.

## ADDED Requirements

### Requirement: Instrument library ordering and built-in immutability
The instrument library SHALL always expose all 7 built-in presets first (in canonical order, with `is_builtin = true`), followed by all user-created custom instruments (with `is_builtin = false`).
- Built-in instruments SHALL NEVER be overwritten, renamed, or deleted.
- Selecting a built-in instrument SHALL always yield its exact standard tuning.

#### Scenario: Customizing a built-in instrument saves as a separate entry
- **WHEN** the user customizes `Guitar (6-String Standard)` (e.g., lowers string 6 from `E2 (40)` to `D2 (38)`) and saves it as `"Drop D Guitar"`
- **THEN** a new custom entry (`is_builtin == false`) named `"Drop D Guitar"` SHALL be appended to the library with a unique ID (`custom:<n>`), `Guitar (6-String Standard)` SHALL remain unchanged at `[64, 59, 55, 50, 45, 40]`, and `"Drop D Guitar"` SHALL become the active instrument

#### Scenario: Attempting to mutate or delete a built-in ID is rejected
- **WHEN** a caller attempts to edit, rename, or delete a built-in ID (e.g., `"builtin:guitar-6"`)
- **THEN** the operation SHALL return an `Err` describing that built-in instruments are read-only and SHALL leave the library unchanged

### Requirement: Instrument validation constraints
Every custom instrument saved or updated in the library SHALL satisfy all of the following bounds:
- `name`: trimmed UTF-8 string with length `1..=64` characters; duplicate names (case-insensitive trimmed match against any existing built-in or other custom instrument) SHALL be rejected with an error.
- `strings`: length `1..=12` inclusive.
- Every open-string MIDI note: `21..=108` inclusive (`A0..=C8`).
- `max_fret`: `1..=36` inclusive.

#### Scenario: Valid custom instrument CRUD lifecycle
- **WHEN** a user creates `"7-String Drop A"` with `[64, 59, 55, 50, 45, 40, 33]` (`max_fret = 24`), edits its strings to `[64, 59, 55, 50, 45, 40, 31]`, renames it to `"7-String Drop G"`, and then deletes it
- **THEN** each operation SHALL succeed (`Ok`), the updated tuning and name SHALL be reflected immediately, and after deletion the entry SHALL no longer appear in the library and the active selection SHALL fall back to `"builtin:guitar-6"`

#### Scenario: Invalid names, string counts, or MIDI values are rejected
- **WHEN** a caller attempts to save or rename an instrument with an empty/whitespace-only name, a name exceeding 64 characters, a duplicate name matching `"Guitar (6-String Standard)"` (case-insensitive), `0` strings, `13` strings, or a string MIDI note of `20` or `109`
- **THEN** the operation SHALL return `Err` and leave the library unchanged

### Requirement: Zero-dependency JSON serialization and resilient loading
`InstrumentLibrary` SHALL serialize custom instruments and `active_id` to deterministic UTF-8 JSON (schema version `1`) and deserialize them back losslessly without external crate dependencies.
- Missing or unreadable config files SHALL fall back cleanly to the default library (7 built-in presets, `active_id = "builtin:guitar-6"`).
- Malformed JSON or invalid individual custom entries SHALL NOT crash the plugin: malformed JSON falls back to defaults; an invalid custom entry is skipped while valid entries are preserved.
- If the persisted `active_id` no longer exists in the loaded library, `active_id` SHALL fall back to `"builtin:guitar-6"`.

#### Scenario: Round-trip serialization preserves all custom instruments and active selection
- **WHEN** a library with 2 custom instruments (including special characters like `"Guitar \"Drop C#\" \\ Test"`) and `active_id` pointing to the second custom instrument is serialized to JSON and deserialized
- **THEN** the deserialized library SHALL contain the exact same built-in presets, custom instruments (same IDs, names, open MIDI pitches, string labels, `max_fret`), and `active_id`

#### Scenario: Corrupt JSON and missing file degrade gracefully
- **WHEN** the loader reads a missing path, empty file, truncated JSON, or a file containing an entry with `strings: []` alongside a valid custom entry
- **THEN** the loader SHALL never panic; missing/corrupt files SHALL return the default 7 built-in presets with `"builtin:guitar-6"` active, and a partially invalid file SHALL retain the valid custom entry and skip the invalid one

### Requirement: User-global disk persistence and DAW project state persistence
The plugin SHALL persist custom instruments globally per user and persist the active instrument per DAW project:
- **Global disk file**: `%APPDATA%\Notefy\instruments.json` on Windows (and `$XDG_CONFIG_HOME/notefy/instruments.json` or `$HOME/.config/notefy/instruments.json` on Linux). Writes SHALL use atomic temp-file + rename in the same directory so a crash never leaves a half-written file.
- **DAW project state**: `NotefyParams` SHALL persist the active instrument snapshot in a `#[persist = "tab-instrument"]` field so reopening a DAW project restores the exact instrument and tuning used in that project, even if the user later deleted that custom instrument from their global library or opened the project on another machine.

#### Scenario: Custom instrument persists across plugin restarts
- **WHEN** a user saves a custom instrument `"My Baritone"` in one plugin instance and opens a new plugin instance reading the same config directory
- **THEN** `"My Baritone"` SHALL appear in the instrument list with identical strings and tuning

#### Scenario: DAW project restores an instrument snapshot when the custom ID is missing locally
- **WHEN** a DAW project saved with `#[persist = "tab-instrument"]` containing a custom tuning (`"Studio Drop C"`, `[62, 57, 53, 48, 43, 36]`) is loaded on a machine where that custom ID does not exist in `instruments.json`
- **THEN** the plugin SHALL restore the tuning `[62, 57, 53, 48, 43, 36]` as the active tab profile without losing the user's global library
