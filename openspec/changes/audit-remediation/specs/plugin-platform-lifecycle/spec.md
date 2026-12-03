# Spec Delta

## Purpose

Defines cross-platform file dialog execution, safe Win32/macOS drag-and-drop lifecycles, DAW preset instrument synchronization, and multi-instance-safe instrument persistence in `notefy-plugin`.

## ADDED Requirements

### Requirement: Platform-safe file dialog threading
File open/save dialogs (`OpenAudio`, `OpenMidi`, `ExportMidi`) SHALL spawn a worker thread ONLY on Windows (`#[cfg(target_os = "windows")]`, to avoid re-entering FL Studio's Win32 message loop). On macOS and Linux (`#[cfg(not(target_os = "windows"))]`), `rfd::FileDialog` SHALL execute on the main/UI thread so AppKit's main-thread invariant is never violated.

#### Scenario: macOS dialog does not spawn off-main-thread AppKit call
- **WHEN** `OpenAudio`, `OpenMidi`, or `ExportMidi` is triggered on `target_os = "macos"`
- **THEN** `pick(kind)` runs synchronously on the calling UI thread without spawning `std::thread::spawn`, stores the chosen path in `dialogs.result`, clears `dialogs.open`, and requests a repaint

#### Scenario: Concurrent dialog triggers are debounced
- **WHEN** a dialog is already open (`dialogs.open == true`) and a second dialog action fires
- **THEN** the second request is ignored until the first dialog completes

### Requirement: DAW preset load synchronizes InstrumentStore after editor creation
On every UI update frame, the editor SHALL compare the current persisted `params.tab_instrument` JSON string against its last applied persisted string (`last_persisted_instrument`). Whenever they differ (such as after DAW `set_state` or preset switch), the editor SHALL reload `InstrumentStore` from the persisted snapshot, update `last_persisted_instrument`, and increment `InstrumentStore::revision` so the UI and tab solver reflect the loaded preset.

#### Scenario: Host preset change updates active instrument without recreating editor
- **WHEN** `params.tab_instrument` is updated to a 4-string bass snapshot after `editor::create()` has already run
- **THEN** on the next UI update, `InstrumentStore` selects the 4-string bass profile, increments its revision, and does not overwrite `params.tab_instrument` with the default 6-string guitar

### Requirement: Multi-instance-safe atomic instrument persistence
`InstrumentStore::save_to_disk()` SHALL write to `instruments.<pid>.<rev>.tmp` before atomic rename to `instruments.json`. Before writing custom mutations, `InstrumentStore` SHALL reload and merge non-conflicting custom entries from disk. `InstrumentAction::Select` SHALL NOT overwrite `instruments.json`.

#### Scenario: Two instances do not clobber each other's custom instruments
- **WHEN** Instance A and Instance B load the same `instruments.json`, Instance A saves custom instrument `"Drop D"`, and then Instance B selects a built-in preset or saves `"Open G"`
- **THEN** `instruments.json` on disk still contains `"Drop D"` (and `"Open G"` if saved), and no `.tmp` file remains

#### Scenario: EditWorking does not write to disk
- **WHEN** `InstrumentAction::EditWorking` modifies string tunings or `max_fret`
- **THEN** `working_profile` and `params.tab_instrument` update, while `instruments.json` on disk is untouched

### Requirement: Safe Win32 and macOS drag-and-drop install and teardown
On Windows, `win_drop::install` SHALL no-op on `parent.is_null()`, truncate `DragQueryFileW` buffers to the exact `written` count without over-allocating `Vec::with_capacity(count)`, and restore `old_proc` on teardown. On macOS, `mac_drop::install` SHALL return a `DropGuard` that removes `ns_view as usize` from `STATES` on drop.

#### Scenario: Null Win32 parent handle is a safe no-op
- **WHEN** `win_drop::install(std::ptr::null_mut(), drop_state, false)` is called on Windows
- **THEN** it returns immediately without invoking Win32 window APIs or panicking

#### Scenario: macOS DropGuard removes state on editor close
- **WHEN** a `mac_drop::DropGuard` created for an `ns_view` key is dropped
- **THEN** `STATES` no longer contains that `ns_view` key and `Arc::strong_count(&drop_state)` decrements by 1
