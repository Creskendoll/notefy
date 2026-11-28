# Design

## Context

See `proposal.md` for motivation and scope.

Current codebase state:
- `crates/notefy-dsp/src/tab.rs` defines `InstrumentProfile { name, strings, string_labels, max_fret }` with only `InstrumentProfile::guitar_6_standard()`.
- `crates/notefy-dsp/src/tab/solver.rs` already operates on arbitrary `profile.strings.len()` and `profile.max_fret`, but `backtrack()` in `enumerate_voicings()` has no upper bound on generated voicings per chord group.
- `crates/notefy-ui/src/tab.rs` holds `TabCache { profile, solver, fingerprint, arrangement, recomputes }`, where `profile` is hardcoded to `guitar_6_standard()` and `fingerprint()` hashes `events.len()`, `profile.strings` bytes, `profile.max_fret`, and `events`.
- `crates/notefy-plugin/src/params.rs` uses `nih_plug`'s `#[derive(Params)]` with `#[persist = "editor-state"]` for non-automatable persisted state (`nih_plug::params::persist::PersistentField` is implemented for `parking_lot::RwLock<T>` where `T: Serialize + DeserializeOwned`, including `String`).
- Hard invariants from `AGENTS.md`:
  - `notefy-dsp` MUST depend only on `std` + `realfft` (NO `serde`, `nih_plug`, `egui`, `baseview`).
  - `notefy-ui` MUST NOT depend on `nih_plug`.
  - `process()` MUST NEVER allocate, lock, log, or do I/O. All tab/instrument logic runs on the UI thread.

## Goals / Non-Goals

**Goals:**
- Pin exact Rust types, method signatures, constants, JSON schema, UI actions, and file ownership so multiple less-intelligent agents can implement the feature in parallel with zero interface ambiguity.
- Support all 7 built-in instruments (6/7/8-string guitar, 4/5-string bass, ukulele, mandolin) plus full CRUD (save as new, edit, rename, delete) for custom instruments.
- Persist custom instruments globally on disk (`instruments.json`) and persist the active instrument snapshot per DAW project (`#[persist = "tab-instrument"]`).
- Recalculate tablature immediately on every instrument selection or string edit without audio-thread impact.

**Non-Goals:**
- Adding `serde` / `serde_json` / `directories` crates to the workspace.
- Editing `max_fret` from the UI (carried over from the base preset; preserved in JSON).
- Exposing instrument selection as an automatable DAW parameter (dynamic user-created lists cannot map to fixed `EnumParam` variants; `#[persist = "tab-instrument"]` handles DAW session recall cleanly).

## Decisions

### 1. Built-in Presets & Constants (`crates/notefy-dsp/src/tab.rs`)

Pin constants and constructors directly on `InstrumentProfile`:

```rust
pub const MIN_STRINGS: usize = 1;
pub const MAX_STRINGS: usize = 12;
pub const MIN_STRING_MIDI: u8 = 21; // A0
pub const MAX_STRING_MIDI: u8 = 108; // C8
pub const MIN_MAX_FRET: u8 = 1;
pub const MAX_MAX_FRET: u8 = 36;
pub const MAX_INSTRUMENT_NAME_LEN: usize = 64;
pub const MAX_ENUMERATED_VOICINGS: usize = 2048;

pub const BUILTIN_GUITAR_6_ID: &str = "builtin:guitar-6";
pub const BUILTIN_GUITAR_7_ID: &str = "builtin:guitar-7";
pub const BUILTIN_GUITAR_8_ID: &str = "builtin:guitar-8";
pub const BUILTIN_BASS_4_ID: &str = "builtin:bass-4";
pub const BUILTIN_BASS_5_ID: &str = "builtin:bass-5";
pub const BUILTIN_UKULELE_4_ID: &str = "builtin:ukulele-4";
pub const BUILTIN_MANDOLIN_4_ID: &str = "builtin:mandolin-4";
```

Constructors on `InstrumentProfile`:
- `pub fn guitar_6_standard() -> Self` — unchanged (`[64, 59, 55, 50, 45, 40]`, `["e","B","G","D","A","E"]`, `max_fret: 24`)
- `pub fn guitar_7_standard() -> Self` — `"Guitar (7-String Standard)"`, `[64, 59, 55, 50, 45, 40, 35]`, `["e","B","G","D","A","E","B"]`, `max_fret: 24`
- `pub fn guitar_8_standard() -> Self` — `"Guitar (8-String Standard)"`, `[64, 59, 55, 50, 45, 40, 35, 30]`, `["e","B","G","D","A","E","B","F#"]`, `max_fret: 24`
- `pub fn bass_4_standard() -> Self` — `"Bass (4-String Standard)"`, `[43, 38, 33, 28]`, `["G","D","A","E"]`, `max_fret: 24`
- `pub fn bass_5_standard() -> Self` — `"Bass (5-String Standard)"`, `[43, 38, 33, 28, 23]`, `["G","D","A","E","B"]`, `max_fret: 24`
- `pub fn ukulele_4_standard() -> Self` — `"Ukulele (4-String Standard)"`, `[69, 64, 60, 67]`, `["A","E","C","G"]`, `max_fret: 18`
- `pub fn mandolin_4_standard() -> Self` — `"Mandolin (4-Course Standard)"`, `[76, 69, 62, 55]`, `["E","A","D","G"]`, `max_fret: 20`
- `pub fn default_string_label(midi: u8, style: crate::AccidentalStyle) -> String` — returns `crate::midi_to_label(midi, style)` when `midi <= 127`, else `"?"`.
- `pub fn from_strings(name: String, strings: Vec<u8>, max_fret: u8) -> Self` — sets `string_labels` using `strings.iter().map(|&m| Self::default_string_label(m, crate::AccidentalStyle::Sharps)).collect()`.
- `pub fn suggested_next_string_midi(strings: &[u8]) -> u8` — returns `strings.last().map_or(40, |&last| last.saturating_sub(5).clamp(MIN_STRING_MIDI, MAX_STRING_MIDI))`.

*Rationale*: Keeps `guitar_6_standard()` identical for backward compatibility with all existing tests while giving every built-in preset a stable ID and exact tuning.

### 2. Bounded Solver Enumeration (`crates/notefy-dsp/src/tab/solver.rs`)

In `backtrack()` inside `crates/notefy-dsp/src/tab/solver.rs`:
- Stop recursing as soon as `out.len() >= MAX_ENUMERATED_VOICINGS` (`2048`).
- Because `positions_for_midi` returns positions sorted ascending by `string_idx` and `group_notes` is deterministically sorted, capping at `2048` remains 100% deterministic.
- Alternative considered: pruning by `fretted_span` inside `backtrack`. Rejected as primary mechanism because chords that legitimately require a >5-fret stretch still need to be found when no <=5-fret voicing exists (lines 193–198 of `solver.rs` handle soft retention); a hard `2048` cap preserves existing fallback semantics while bounding worst-case latency on 8- to 12-string instruments.

### 3. Pure-`std` Instrument Library & JSON Codec (`crates/notefy-dsp/src/tab/library.rs`)

Expose `pub mod library;` from `crates/notefy-dsp/src/tab.rs` and re-export the primary types (`InstrumentEntry`, `InstrumentError`, `InstrumentLibrary`, `ActiveInstrumentSnapshot`).

Exact data structures:

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstrumentEntry {
    pub id: String,
    pub profile: InstrumentProfile,
    pub is_builtin: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstrumentError {
    EmptyName,
    NameTooLong { max: usize },
    DuplicateName(String),
    InvalidStringCount { count: usize, min: usize, max: usize },
    InvalidMidiNote { string_idx: usize, midi: u8 },
    InvalidMaxFret { max_fret: u8, min: u8, max: u8 },
    BuiltinReadOnly(String),
    NotFound(String),
    InvalidFormat(String),
}
impl std::fmt::Display for InstrumentError { /* human-readable message */ }
impl std::error::Error for InstrumentError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstrumentLibrary {
    custom: Vec<InstrumentEntry>,
    active_id: String,
    next_custom_seq: u64,
}
```

Exact methods on `InstrumentLibrary`:
- `pub fn builtin_entries() -> Vec<InstrumentEntry>` — returns the 7 built-in entries in canonical order.
- `pub fn new() -> Self` (and `Default`) — empty `custom`, `active_id = BUILTIN_GUITAR_6_ID.to_owned()`, `next_custom_seq = 1`.
- `pub fn all_entries(&self) -> Vec<InstrumentEntry>` — 7 built-ins followed by `self.custom.clone()`.
- `pub fn custom_entries(&self) -> &[InstrumentEntry]`
- `pub fn active_id(&self) -> &str`
- `pub fn find(&self, id: &str) -> Option<InstrumentEntry>`
- `pub fn active_entry(&self) -> InstrumentEntry` — returns `find(&self.active_id)` or falls back to `guitar_6_standard` entry.
- `pub fn select(&mut self, id: &str) -> Result<InstrumentEntry, InstrumentError>` — validates `id` exists, updates `self.active_id`, returns the entry.
- `pub fn save_new(&mut self, name: &str, strings: Vec<u8>, max_fret: u8) -> Result<InstrumentEntry, InstrumentError>`:
  - Trims `name`, validates via `validate_instrument(trimmed, &strings, max_fret, None)`.
  - Allocates unique ID `format!("custom:{}", self.next_custom_seq)` (looping `next_custom_seq += 1` until unused).
  - Builds `InstrumentProfile::from_strings(trimmed.to_owned(), strings, max_fret)`.
  - Appends to `self.custom`, sets `self.active_id = id`, returns the new `InstrumentEntry`.
- `pub fn update_custom(&mut self, id: &str, strings: Vec<u8>, max_fret: u8) -> Result<InstrumentEntry, InstrumentError>`:
  - Rejects built-in IDs with `InstrumentError::BuiltinReadOnly`.
  - Finds custom entry by `id`, validates strings and `max_fret`, updates `profile.strings`, `profile.string_labels` (regenerated via `default_string_label`), and `profile.max_fret`.
- `pub fn rename_custom(&mut self, id: &str, new_name: &str) -> Result<InstrumentEntry, InstrumentError>`:
  - Rejects built-in IDs with `InstrumentError::BuiltinReadOnly`.
  - Trims `new_name`, checks length `1..=64` and case-insensitive uniqueness against all other entries (excluding `id` itself).
  - Updates `entry.profile.name` and returns the updated entry.
- `pub fn delete_custom(&mut self, id: &str) -> Result<(), InstrumentError>`:
  - Rejects built-in IDs with `InstrumentError::BuiltinReadOnly`.
  - Removes entry by `id` (or `NotFound`). If `self.active_id == id`, resets `self.active_id = BUILTIN_GUITAR_6_ID.to_owned()`.
- `pub fn to_json(&self) -> String` and `pub fn from_json_lossy(input: &str) -> Self`:
  - Schema version `1`:
    ```json
    {
      "version": 1,
      "active_id": "builtin:guitar-6",
      "custom": [
        {
          "id": "custom:1",
          "name": "Drop D Guitar",
          "strings": [64, 59, 55, 50, 45, 38],
          "max_fret": 24
        }
      ]
    }
    ```
  - Pure-`std` recursive-descent JSON value parser (~100 lines, handles strings with escapes `\"`, `\\`, `\n`, `\r`, `\t`, `\uXXXX`, numbers, arrays, objects, booleans, null) and string escaper.
  - `from_json_lossy` parses top-level object; on malformed JSON returns `Self::new()`. For each item in `"custom"`, validates `id` (non-empty, not starting with `"builtin:"`, unique), `name`, `strings`, `max_fret`; invalid entries are skipped. Sets `next_custom_seq` to `max_parsed_numeric_suffix + 1`. Falls back `active_id` to `BUILTIN_GUITAR_6_ID` if not found.

DAW project snapshot struct (also in `crates/notefy-dsp/src/tab/library.rs`):

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveInstrumentSnapshot {
    pub id: String,
    pub name: String,
    pub strings: Vec<u8>,
    pub max_fret: u8,
}
impl ActiveInstrumentSnapshot {
    pub fn from_entry(entry: &InstrumentEntry) -> Self;
    pub fn to_profile(&self) -> InstrumentProfile;
    pub fn to_json(&self) -> String;
    pub fn from_json(input: &str) -> Option<Self>;
}
```

*Rationale*: Putting the pure-`std` JSON codec in `notefy-dsp` keeps `notefy-dsp` strictly `std + realfft`, avoids adding `serde` to any crate, and lets `notefy-plugin` and `notefy-ui` share the exact same model and validation logic.

### 4. UI State, Actions & String Editor (`crates/notefy-ui`)

Add to `crates/notefy-ui/src/lib.rs`:

```rust
/// Instrument management requests emitted by the Tab panel UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstrumentAction {
    /// User picked an existing built-in or custom instrument by ID.
    Select { id: String },
    /// User saved current string settings as a brand-new custom instrument.
    SaveAsNew {
        name: String,
        strings: Vec<u8>,
        max_fret: u8,
    },
    /// User saved modified strings back to an existing custom instrument.
    UpdateCustom {
        id: String,
        strings: Vec<u8>,
        max_fret: u8,
    },
    /// User renamed an existing custom instrument.
    RenameCustom { id: String, new_name: String },
    /// User deleted an existing custom instrument.
    DeleteCustom { id: String },
    /// User temporarily edited strings without saving yet (syncs DAW project snapshot).
    EditWorking {
        strings: Vec<u8>,
        max_fret: u8,
    },
}
```

Add field to `UiActions`:
```rust
pub instrument_action: Option<InstrumentAction>,
```

Add setter on `NotefyUi`:
```rust
pub fn set_instrument_state(
    &mut self,
    entries: Vec<notefy_dsp::tab::InstrumentEntry>,
    active_id: String,
    working_profile: notefy_dsp::tab::InstrumentProfile,
)
```
- Syncs `state.instrument_entries`, `state.active_instrument_id`, and calls `state.tab_cache.set_profile(working_profile)`.
- In `NotefyViewState`:
  - `instrument_entries: Vec<InstrumentEntry>` (initialized to `InstrumentLibrary::builtin_entries()`)
  - `active_instrument_id: String` (initialized to `BUILTIN_GUITAR_6_ID.to_owned()`)
  - `instrument_editor_open: bool` (default `false`)
  - `instrument_editor: tab::editor::StringEditorState` (holds inline modal mode `None | SaveAs(String) | Rename(String)` and `error: Option<String>`)
- `dirty` check: computed dynamically as `state.tab_cache.profile().strings != saved_entry.profile.strings` (or `max_fret` differs). No stale dirty boolean to get out of sync!

Update `TabCache` in `crates/notefy-ui/src/tab.rs`:
- Add `pub(crate) fn set_profile(&mut self, profile: InstrumentProfile)` which updates `self.profile` when `self.profile != profile`.
- Update `fingerprint(events, profile)` to hash `(profile.strings.len() as u64).to_le_bytes()` before hashing each open MIDI note in `profile.strings`.

Tab Header Layout (`crates/notefy-ui/src/tab.rs`):
- Left side (in `header_rect`): `CollapsingHeader::new("Guitar Tab")` (kept as `"Guitar Tab"` to avoid breaking existing labels/tests; when expanded, immediately to its right on the same header row place:
  1. Instrument selector `egui::ComboBox::from_id_salt("tab_instrument_selector")` showing `<active_name>` (or `<active_name> *` when dirty). Inside the popup: the 7 built-in entries, then `ui.separator()` (if any custom entries exist), then each custom entry.
  2. `Tune` toggle button (`ui.selectable_label(state.instrument_editor_open, "Tune")`) that opens/closes the string editor panel.
- Right side: existing variant buttons (`1`, `2`, `3`) and `{N} omitted` badge (unchanged).

String Settings Panel (`crates/notefy-ui/src/tab/editor.rs`):
- Rendered as a compact `egui::Window::new("Instrument & Strings")` anchored near the tab header (collapsible = false, resizable = false, `default_width(260.0)`) while `expanded && state.instrument_editor_open`.
- Why `egui::Window` instead of an inline sub-panel inside `staff_rect`? Because `staff_rect` can be as short as `48–148 px`; an `egui::Window` overlay lets the user edit 6–12 strings comfortably while watching the tab staff live-update right behind it!
- Contents:
  1. Scrollable string rows (`ScrollArea::vertical().max_height(200.0)`): for each `(i, &midi)` in `profile.strings`:
     - Label `format!("String {}", i + 1)`
     - Note readout `InstrumentProfile::default_string_label(midi, snapshot.accidental_style)` (monospace, bold)
     - `-` button (enabled if `midi > MIN_STRING_MIDI`, decrements by 1)
     - `+` button (enabled if `midi < MAX_STRING_MIDI`, increments by 1)
     - `×` button (enabled if `strings.len() > MIN_STRINGS`, removes index `i`)
  2. `+ Add String` button (enabled if `strings.len() < MAX_STRINGS`, appends `InstrumentProfile::suggested_next_string_midi(&strings)`).
  3. Any string edit immediately updates `state.tab_cache.set_profile(...)` (so the tab recalculates on the exact same frame!) and emits `InstrumentAction::EditWorking { strings, max_fret }`.
  4. Action bar:
     - If active entry is built-in:
       - `Save As...` button (enabled whenever dirty or always? Always enabled so user can clone & customize a preset, or enabled when dirty — enabling `Save As...` always is more intuitive and lets users fork a preset before or after editing!)
       - `Reset` button (enabled only when dirty; restores standard tuning and emits `InstrumentAction::Select { id: active_id }`)
     - If active entry is custom:
       - `Save` button (enabled when dirty; emits `InstrumentAction::UpdateCustom`)
       - `Save As...` button (opens SaveAs inline prompt)
       - `Rename` button (opens Rename inline prompt pre-filled with current name)
       - `Delete` button (emits `InstrumentAction::DeleteCustom { id }`)
  5. Inline name prompt (when `SaveAs` or `Rename` is active):
     - `egui::TextEdit::singleline(&mut name_buf)` (max 64 chars) + `Confirm` + `Cancel` buttons (also Enter confirms, Escape cancels).
     - Client-side validation runs against `state.instrument_entries` before emitting `SaveAsNew` / `RenameCustom`; on error, displays the error in `theme::TUNE_RED` inline and keeps the prompt open.
     - Note on keyboard focus (compatibility with `host-transport-passthrough`): while `TextEdit` has focus, do not steal focus; clicking non-text buttons works normally.

### 5. Plugin Persistence & Wiring (`crates/notefy-plugin`)

1. **`crates/notefy-plugin/src/params.rs`**:
   - Add persisted field (NOT a host automatable parameter, so `param_map().len()` stays `11`!):
     ```rust
     /// Active tab instrument snapshot persisted with DAW projects/presets.
     #[persist = "tab-instrument"]
     pub tab_instrument: parking_lot::RwLock<String>,
     ```
   - Initialized to `parking_lot::RwLock::new(String::new())` in `NotefyParams::new(...)`.
2. **`crates/notefy-plugin/src/instruments.rs`** (new):
   - `pub fn default_config_path() -> Option<PathBuf>`:
     - Windows (`#[cfg(target_os = "windows")]`): `std::env::var_os("APPDATA")` -> `<APPDATA>/Notefy/instruments.json`.
     - Non-Windows: `std::env::var_os("XDG_CONFIG_HOME")` -> `<XDG>/notefy/instruments.json`, else `std::env::var_os("HOME")` -> `<HOME>/.config/notefy/instruments.json`.
   - `pub struct InstrumentStore`:
     - `library: InstrumentLibrary`
     - `working_profile: InstrumentProfile`
     - `config_path: Option<PathBuf>`
   - Exact methods:
     - `pub fn load(config_path: Option<PathBuf>, persisted_snapshot_json: &str) -> Self`:
       1. Reads `config_path` (if present and readable) via `InstrumentLibrary::from_json_lossy`; otherwise `InstrumentLibrary::new()`.
       2. If `!persisted_snapshot_json.is_empty()` and `ActiveInstrumentSnapshot::from_json(persisted_snapshot_json)` succeeds:
          - If `library.find(&snap.id)` exists: selects `snap.id`, sets `working_profile = snap.to_profile()` (preserving any unsaved per-project tuning tweaks too!).
          - Else (custom instrument was deleted globally or project opened on another machine): keeps `library.active_id()` as fallback ID (or `BUILTIN_GUITAR_6_ID`), sets `working_profile = snap.to_profile()` so the project's exact tuning is restored!
       3. Else: sets `working_profile = library.active_entry().profile`.
     - `pub fn save_to_disk(&self) -> std::io::Result<()>`:
       - Creates parent directories (`create_dir_all`), writes to `<path>.tmp`, and atomically renames (`std::fs::rename`) to `<path>`. (On Windows where `rename` fails if destination exists on older filesystems, remove target or write+replace; note Rust's `std::fs::rename` on Windows uses `MoveFileExW(..., MOVEFILE_REPLACE_EXISTING)` which replaces atomically!).
     - `pub fn apply_action(&mut self, action: InstrumentAction, persisted_field: &parking_lot::RwLock<String>) -> Result<(), InstrumentError>`:
       - Applies `Select` / `SaveAsNew` / `UpdateCustom` / `RenameCustom` / `DeleteCustom` / `EditWorking` to `self.library` and `self.working_profile`.
       - For library-mutating actions (`Select`, `SaveAsNew`, `UpdateCustom`, `RenameCustom`, `DeleteCustom`), calls `self.save_to_disk()` (logging any I/O error via `nih_plug::nih_log!` without panicking).
       - Always updates `*persisted_field.write() = self.active_snapshot().to_json()`.
     - Accessors: `pub fn entries(&self) -> Vec<InstrumentEntry>`, `pub fn active_id(&self) -> &str`, `pub fn working_profile(&self) -> &InstrumentProfile`, `pub fn active_snapshot(&self) -> ActiveInstrumentSnapshot`.
3. **`crates/notefy-plugin/src/editor.rs`**:
   - Add `instruments: InstrumentStore` to `EditorUserState`, initialized in `editor::create` via `InstrumentStore::load(instruments::default_config_path(), &params.tab_instrument.read())`.
   - Before `state.ui.show(ui, &snapshot)`:
     ```rust
     state.ui.set_instrument_state(
         state.instruments.entries(),
         state.instruments.active_id().to_owned(),
         state.instruments.working_profile().clone(),
     );
     ```
   - After `state.ui.show`:
     ```rust
     if let Some(action) = actions.instrument_action {
         if let Err(err) = state.instruments.apply_action(action, &state.params.tab_instrument) {
             nih_plug::nih_log!("Notefy: instrument action failed: {err}");
         }
     }
     ```
   - Note: `state.ui.set_instrument_state` is lightweight (7+ entries, cheap clone) or can be gated on a `dirty` / generation counter on `InstrumentStore` so we don't clone `Vec<InstrumentEntry>` every frame. Let's include `pub fn revision(&self) -> u64` on `InstrumentStore` and `last_instrument_rev: u64` in `EditorUserState` so `set_instrument_state` is only called on startup and when `revision` changes!

### 6. Parallel Execution Architecture (Multi-Agent Plan)

The work partitions into **3 sequential waves** with **2 fully parallel streams in Wave 2**:

```mermaid
flowchart LR
    W1["Wave 1 — Stream A\nnotefy-dsp\nPresets, Solver Cap, Library & JSON"]
    W2B["Wave 2 — Stream B (Parallel)\nnotefy-ui\nHeader Selector, String Editor, Preview"]
    W2C["Wave 2 — Stream C (Parallel)\nnotefy-plugin (store & params)\ninstruments.rs + params.rs"]
    W3["Wave 3 — Stream D\nnotefy-plugin (editor.rs)\nIntegration & Full Verification"]

    W1 --> W2B
    W1 --> W2C
    W2B --> W3
    W2C --> W3
```

Disjoint file ownership (zero merge conflicts between parallel agents):
- **Stream A (Wave 1)**: `crates/notefy-dsp/src/tab.rs`, `crates/notefy-dsp/src/tab/solver.rs`, `crates/notefy-dsp/src/tab/library.rs`, `crates/notefy-dsp/tests/tab_solver.rs`
- **Stream B (Wave 2 — parallel with C)**: `crates/notefy-ui/src/lib.rs`, `crates/notefy-ui/src/tab.rs`, `crates/notefy-ui/src/tab/editor.rs`, `crates/notefy-ui/src/tab/tests.rs`, `crates/notefy-ui/examples/preview.rs`
- **Stream C (Wave 2 — parallel with B)**: `crates/notefy-plugin/src/instruments.rs`, `crates/notefy-plugin/src/params.rs`, `crates/notefy-plugin/src/lib.rs`
- **Stream D (Wave 3 — after B & C)**: `crates/notefy-plugin/src/editor.rs`

*(Note: Stream C's `InstrumentStore::apply_action` takes `notefy_ui::InstrumentAction` — wait: if Stream B defines `InstrumentAction` in `notefy-ui`, Stream C would depend on Stream B unless `InstrumentAction` is defined in Wave 1 or Stream C defines its own methods!)*

**Key Parallelism Decision**: Define `InstrumentAction` in `crates/notefy-dsp/src/tab/library.rs` (Wave 1) and re-export it from `notefy_ui` (`pub use notefy_dsp::tab::InstrumentAction;`)!
- That way BOTH Stream B (`notefy-ui`) and Stream C (`notefy-plugin/src/instruments.rs`) compile and run `cargo test` 100% independently in parallel against Wave 1, with ZERO dependency between Stream B and Stream C!

## Risks / Trade-offs

- **[Risk] Hand-written JSON parser edge cases (unicode escapes, whitespace, corrupt files)** -> Mitigation: Keep the schema flat and strictly typed (`version`, `active_id`, `custom[]`), write thorough unit tests covering escaped quotes/backslashes, empty/truncated/corrupt JSON, and unknown fields, and always fall back cleanly to built-in defaults on parse failure.
- **[Risk] Simultaneous edits in two plugin instances overwriting `instruments.json`** -> Mitigation: Atomic temp-file + rename prevents file corruption; last-write-wins is acceptable for single-user DAW sessions.
- **[Risk] 8- to 12-string polyphonic chords causing UI frame drops in the tab solver** -> Mitigation: Cap `backtrack()` at `MAX_ENUMERATED_VOICINGS = 2048` and add a benchmark-style unit test asserting 8-note chords on an 8-string guitar solve cleanly and deterministically.
- **[Risk] `TextEdit` in Save As / Rename interacting with FL Studio Spacebar focus** -> Mitigation: Only show `TextEdit` while the user explicitly clicks `Save As...` or `Rename`; close it on Enter / Escape / Confirm / Cancel.
- **[Risk] Narrow plugin window (`480 px` min width) crowding the Tab header** -> Mitigation: Cap the ComboBox width (`width(155.0)`) with text truncation so `Guitar Tab`, the instrument dropdown, `Tune`, variant buttons `1 2 3`, and `N omitted` all fit within `480 px`.
