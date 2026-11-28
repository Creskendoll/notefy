# Design: Guitar Tab Visualization

## Context

Notefy captures monophonic and polyphonic notes into chronological `NoteEvent` slices (`crates/notefy-dsp/src/types.rs`) and renders them on a scrolling piano-roll timeline (`crates/notefy-ui/src/timeline.rs`). See `proposal.md` for motivation and scope.

Key existing constraints:
- **Crate isolation**: `notefy-dsp` has zero GUI/plugin deps; `notefy-ui` depends only on `egui 0.31` + `notefy-dsp`; `notefy-plugin` wires `nih_plug` + `nih_plug_egui` + `notefy-dsp` + `notefy-ui`.
- **Audio thread safety**: `process()` must remain allocation-free and lock-free. Tab generation runs strictly on the UI thread from `snapshot.events`.
- **Non-breaking `VisualizerSnapshot`**: `VisualizerSnapshot` is constructed in 25+ test/example sites; host-controlled UI flags (`show_confidence_meter`) are passed via setters on `NotefyUi` rather than adding fields to `VisualizerSnapshot`.

## Goals / Non-Goals

**Goals:**
- Pin exact public data types, constants, solver cost equations, UI layout geometry, and host parameter IDs so multiple coding agents can implement independent tracks in parallel with zero ambiguity and zero merge conflicts.
- Guarantee deterministic, ergonomic, headstock-to-body ordered tab variations (up to 3) for 6-string standard 24-fret guitar, with an open-ended `InstrumentProfile` ready for future fretted instruments.
- Align the tab panel pixel-for-pixel horizontally with the piano-roll timeline in the same frame (0-frame lag).

**Non-Goals:**
- Instrument/tuning selector UI, alternate tunings, capo, playing technique notation, tab file export, or manual fret editing (all deferred to future iterations).

---

## Decisions

### 1. Public Data Types & String Indexing Convention (`crates/notefy-dsp/src/tab.rs`)

**Decision:** Index strings top-to-bottom in tab display order (`string_idx = 0` is the top staff line / thinnest highest string; `string_idx = N - 1` is the bottom staff line / thickest lowest string).

**Rationale:** Eliminates row-inversion bugs between DSP solver and UI renderer. On a 6-string guitar, `string_idx + 1` matches standard guitarist string numbering (`1 = high e`, `6 = low E`), and painting rows iterates `0..profile.strings.len()` directly top-to-bottom.

**Alternatives considered:** Low-to-high indexing (`0 = low E2`), rejected because every UI loop and tooltip formatter would need `(len - 1 - idx)` inversion, increasing error risk for implementing agents.

**Pinned Public API (`crates/notefy-dsp/src/tab.rs`, re-exported from `crates/notefy-dsp/src/lib.rs` as `pub mod tab;`):**

```rust
pub const MAX_TAB_VARIANTS: usize = 3;
pub const MAX_CLUSTER_FRETS: u8 = 5;
pub const CHORD_WINDOW_SEC: f64 = 0.030;
pub const OVERLAP_TOLERANCE_SEC: f64 = 0.015;

/// Extensible fretted instrument description.
/// Strings are ordered top-to-bottom in tab display order (index 0 = top staff line).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstrumentProfile {
    pub name: String,
    /// Open-string MIDI notes, top-to-bottom (e.g. `[64, 59, 55, 50, 45, 40]` for standard 6-string guitar).
    pub strings: Vec<u8>,
    /// Short display label per string, same length as `strings` (e.g. `["e", "B", "G", "D", "A", "E"]`).
    pub string_labels: Vec<String>,
    /// Highest playable fret inclusive (e.g. `24`).
    pub max_fret: u8,
}

impl InstrumentProfile {
    /// Traditional 6-string guitar in Standard E tuning (E2 A2 D3 G3 B3 E4), 24 frets.
    pub fn guitar_6_standard() -> Self {
        Self {
            name: "Guitar (6-String Standard)".to_owned(),
            strings: vec![64, 59, 55, 50, 45, 40],
            string_labels: vec![
                "e".to_owned(),
                "B".to_owned(),
                "G".to_owned(),
                "D".to_owned(),
                "A".to_owned(),
                "E".to_owned(),
            ],
            max_fret: 24,
        }
    }

    /// Inclusive playable MIDI range `(min_midi, max_midi)`, or `None` if `strings` is empty.
    pub fn playable_midi_range(&self) -> Option<(u8, u8)> {
        let min = *self.strings.iter().min()?;
        let max = self.strings.iter().max()?.saturating_add(self.max_fret).min(127);
        Some((min, max))
    }

    /// All `(string_idx, fret)` positions that produce `midi` on this instrument.
    pub fn positions_for_midi(&self, midi: u8) -> Vec<(usize, u8)> {
        self.strings
            .iter()
            .enumerate()
            .filter_map(|(idx, &open)| {
                if midi >= open {
                    let fret = midi - open;
                    if fret <= self.max_fret {
                        return Some((idx, fret));
                    }
                }
                None
            })
            .collect()
    }
}

/// One placed note on the tablature staff.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TabNote {
    pub event_id: u64,
    pub midi: u8,
    pub string_idx: usize,
    pub fret: u8,
    pub start_sec: f64,
    pub end_sec: f64,
    pub is_active: bool,
}

/// One complete fingering variation across the fretboard.
#[derive(Debug, Clone, PartialEq)]
pub struct TabVariant {
    /// Placed notes, ordered chronologically by `(start_sec, string_idx, event_id)`.
    pub notes: Vec<TabNote>,
    /// Mean fret across all placed notes (used for headstock-to-body sorting).
    pub mean_fret: f32,
    /// Median fret across all placed notes (tie-breaker).
    pub median_fret: f32,
}

/// Result of tab generation for a slice of `NoteEvent`s.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TabArrangement {
    /// Up to `MAX_TAB_VARIANTS` (3) distinct variations, ordered ascending by `mean_fret`
    /// (Variant 0 = closest to headstock, Variant N-1 = closest to body).
    pub variants: Vec<TabVariant>,
    /// Number of input notes omitted due to out-of-range pitch, >N simultaneous voices,
    /// or unresolvable same-string chord collisions.
    pub omitted_count: usize,
}

pub fn generate_tab_variants(
    events: &[crate::NoteEvent],
    profile: &InstrumentProfile,
) -> TabArrangement
```

---

### 2. Multi-Variant Clustering Solver (`crates/notefy-dsp/src/tab/solver.rs`)

**Decision:** Deterministic zone-anchored Viterbi (dynamic programming) solver over chronological `ChordGroup`s, executed for 3 fretboard zones (`Head`, `Mid`, `Body`), deduplicated, and sorted ascending by `mean_fret`.

**Rationale:** Viterbi DP finds the globally optimal path for each fretboard region in `O(M * K^2)` time (where `M` is chord group count and `K <= 64` candidate voicings per group, `K <= 6` for monophonic notes), naturally handling 5-fret clustering, fast-note jump penalties, unavoidable >5-fret leaps, and sustaining-note string separation.

**Alternatives considered:**
- Greedy left-to-right assignment: fails when a passage climbs out of a local minimum and cannot look ahead to avoid awkward jumps.
- K-shortest-paths Yen's algorithm: produces micro-variations differing by 1 note instead of distinct fretboard positions (Head / Mid / Body).

**Pinned Algorithm Specification:**

1. **Sanitization & Range Filter:**
   - If `events.is_empty()` or `profile.strings.is_empty()`, return `TabArrangement::default()`.
   - Compute `(min_midi, max_midi)` from `profile.playable_midi_range()`.
   - For each event in `events`:
     - Skip events where `!ev.start_sec.is_finite()` (do not panic; ignore malformed timestamps).
     - Sanitize `end_sec`: if `!ev.end_sec.is_finite() || ev.end_sec < ev.start_sec`, use `ev.start_sec`.
     - If `ev.midi < min_midi || ev.midi > max_midi`, increment `omitted_count` and skip.
   - Sort remaining playable events ascending by `(start_sec.total_cmp, id)`.

2. **Chord Grouping:**
   - Walk sorted playable events; start a new `ChordGroup` when `ev.start_sec - group_start_sec > CHORD_WINDOW_SEC` (`0.030 s`).
   - Within each `ChordGroup`:
     - Sort notes by `confidence` descending (NaN treated as `0.0`), tie-break by `midi` ascending, then `id` ascending.
     - If `group.len() > profile.strings.len()`, truncate to `profile.strings.len()` and add the dropped count to `omitted_count`.

3. **Candidate Voicing Enumeration per `ChordGroup`:**
   - Let `MAX_CHORD_CANDIDATES: usize = 64`.
   - Find all injective assignments mapping each note in the group to a distinct `(string_idx, fret)` via backtracking.
   - If zero valid injective assignments exist (e.g., two simultaneous notes can only be played on the same string), drop the last (lowest-priority) note from the group, increment `omitted_count`, and retry until at least 1 assignment exists (guaranteed when `group.len() == 1`).
   - Define `fretted_span(voicing)`: if at least 2 notes have `fret > 0`, `max_fretted - min_fretted`; else `0`.
   - Prefer voicings with `fretted_span <= MAX_CLUSTER_FRETS` (`5`): if any exist, keep only those; otherwise keep all valid voicings.
   - Sort candidate voicings ascending by `(fretted_span, mean_fret_ordered, string_indices_lex)` and truncate to `MAX_CHORD_CANDIDATES` (`64`).

4. **Three Fretboard Zones:**
   - `low_end = MAX_CLUSTER_FRETS.min(profile.max_fret)` (`5` for 24-fret guitar).
   - `mid_end = (profile.max_fret / 2).max(low_end)` (`12` for 24-fret guitar).
   - Zones `(zone_lo, zone_hi)`:
     - Zone 0 (Head): `(0, low_end)` → `(0, 5)`
     - Zone 1 (Mid): `(low_end, mid_end)` → `(5, 12)`
     - Zone 2 (Body): `(mid_end, profile.max_fret)` → `(12, 24)`

5. **Viterbi Cost Function (per Zone `z`):**
   - Pinned constants:
     - `W_ZONE: f32 = 4.0`
     - `W_SPAN: f32 = 1.5`
     - `W_STRETCH: f32 = 8.0` (per fret beyond `MAX_CLUSTER_FRETS = 5`)
     - `W_OPEN_HIGH: f32 = 2.0` (if voicing mixes `fret == 0` with `fret > 5`)
     - `W_JUMP: f32 = 1.0`
     - `W_CLUSTER_BREAK: f32 = 3.0` (per fret jump beyond `5.0`)
     - `W_STRING_JUMP: f32 = 0.25`
     - `W_STRING_CLASH: f32 = 12.0` (overlapping previous group uses same string at different fret)
   - **State cost `state_cost(v, z)`**:
     - For each `(s, f)` in `v`:
       - `d = if f == 0 && z == 0 { 0.0 } else if f < zone_lo { (zone_lo - f) as f32 } else if f > zone_hi { (f - zone_hi) as f32 } else { 0.0 }`
     - `zone_cost = (sum(d) / v.len() as f32) * W_ZONE`
     - `span = fretted_span(v)`
     - `span_cost = (span as f32) * W_SPAN + if span > MAX_CLUSTER_FRETS { (span - MAX_CLUSTER_FRETS) as f32 * W_STRETCH } else { 0.0 }`
     - `open_high = if has_open(v) && max_fret(v) > MAX_CLUSTER_FRETS { W_OPEN_HIGH } else { 0.0 }`
     - `state_cost = zone_cost + span_cost + open_high`
   - **Transition cost `trans_cost(u, g_prev, v, g_curr)`**:
     - `delta_t = (g_curr.start_sec - g_prev.start_sec).max(0.0) as f32`
     - `speed_factor = if delta_t < 0.25 { 2.0 } else if delta_t < 0.50 { 1.5 } else { 1.0 }`
     - `anchor_fret(x)`: mean of `f > 0` in `x`, or `0.0` if all open.
     - `df = (anchor_fret(v) - anchor_fret(u)).abs()`
     - `jump_cost = df * W_JUMP * speed_factor + if df > 5.0 { (df - 5.0) * W_CLUSTER_BREAK * speed_factor } else { 0.0 }`
     - `ds = (mean_string(v) - mean_string(u)).abs() * W_STRING_JUMP`
     - `clash_cost`: count of notes `(s_v, f_v)` in `v` where `u` has a note `(s_u, f_u)` with `s_u == s_v && f_u != f_v` and `u_note.end_sec > g_curr.start_sec + OVERLAP_TOLERANCE_SEC`, multiplied by `W_STRING_CLASH`.
     - `trans_cost = jump_cost + ds + clash_cost`
   - **Tie-breaking**: When two DP costs are within `1e-5`, pick the candidate with smaller `anchor_fret`, then smaller lexicographic `string_idx` tuple.

6. **Deduplication & Ordering:**
   - Convert each zone's backtracked path into a `TabVariant`, sorting `notes` by `(start_sec.total_cmp, string_idx, event_id)`.
   - Compute `mean_fret` (arithmetic mean of `fret as f32`) and `median_fret` (middle value or average of two middle values of sorted frets).
   - Deduplicate variants whose `(event_id, string_idx, fret)` sequence is identical.
   - Sort unique variants ascending by `(mean_fret.total_cmp, median_fret.total_cmp, first_fret)` and truncate to `MAX_TAB_VARIANTS` (`3`).

---

### 3. UI Layout, Alignment & Caching (`crates/notefy-ui/src/tab.rs`, `lib.rs`, `theme.rs`)

**Decision:** Split the post-HUD vertical area inside `NotefyUi::show` into `(timeline_h, tab_h)`, render `timeline::show` first (so it updates `state.view_start_sec` and `state.view_span_sec` for the current frame), then render `tab::show` immediately beneath it using the updated viewport state.

**Rationale:** Zero-frame horizontal lag, zero changes to `timeline::show`'s signature, and zero changes to `VisualizerSnapshot`.

**Pinned UI Constants (`crates/notefy-ui/src/theme.rs`):**
- `pub const TAB_PANEL_HEIGHT: f32 = 148.0;`
- `pub const TAB_HEADER_HEIGHT: f32 = 24.0;`
- `pub const TAB_MAX_HEIGHT_FRAC: f32 = 0.45;`
- `pub const TAB_BADGE_MIN_WIDTH: f32 = 18.0;`
- `pub const TAB_BADGE_HEIGHT: f32 = 15.0;`

**Pinned `NotefyUi` & `UiActions` Additions (`crates/notefy-ui/src/lib.rs`):**
- On `UiActions`:
  - `pub toggle_tab: bool`
  - `pub select_tab_variant: Option<usize>` (0-based index `0..MAX_TAB_VARIANTS`)
- On `NotefyUi`:
  - `pub fn set_show_tab(&mut self, show: bool)`
  - `pub fn show_tab(&self) -> bool`
  - `pub fn set_tab_variant(&mut self, variant: usize)` (clamped to `0..MAX_TAB_VARIANTS`)
  - `pub fn tab_variant(&self) -> usize`
- On `NotefyViewState`:
  - `pub(crate) show_tab: bool` (default `false`)
  - `pub(crate) tab_variant: usize` (default `0`)
  - `pub(crate) tab_cache: tab::TabCache`
  - `#[cfg(test)] pub(crate) last_tab_rect: egui::Rect`
  - `#[cfg(test)] pub(crate) last_tab_variant_rects: Vec<egui::Rect>`
- Top menu bar (`draw_menu_bar`):
  - Add `Tab` `selectable_label(state.show_tab, "Tab")` right after `Auto-Focus`; clicking sets `actions.toggle_tab = true`.
- Event fingerprint cache (`TabCache` in `crates/notefy-ui/src/tab.rs`):
  - Computes a 64-bit FNV-1a hash over `events.len()` and each event's `(id, midi, start_sec.to_bits())` plus `profile.strings` and `profile.max_fret` (deliberately excluding `end_sec` and `is_active` so a sustaining live note does not invalidate the cache at 60 fps; `tab::show` looks up live `is_active`/`end_sec` from `snapshot.events` by `event_id` when highlighting active badges).
  - Only calls `generate_tab_variants` when the fingerprint changes (or cache is empty).
  - Exposes `recompute_count()` under `#[cfg(test)]` so unit tests can assert cache hits.

---

### 4. Plugin Persistence & Wiring (`crates/notefy-plugin/src/{params,settings,editor}.rs`)

**Decision:** Add `show_tab: BoolParam` (`#[id = "show_tab"]`, default `false`) and `tab_variant: IntParam` (`#[id = "tab_variant"]`, range `1..=3`, default `1`) to `NotefyParams`, following the exact pattern of `show_confidence_meter` and `sync_transport`.

**Wiring in `editor.rs`:**
- Before `state.ui.show`:
  ```rust
  state.ui.set_show_tab(state.params.show_tab.value());
  let variant_idx = (state.params.tab_variant.value() - 1)
      .clamp(0, (notefy_dsp::tab::MAX_TAB_VARIANTS - 1) as i32) as usize;
  state.ui.set_tab_variant(variant_idx);
  ```
- After `state.ui.show`:
  - If `actions.toggle_tab`: flip `state.params.show_tab` via `setter.begin_set_parameter` / `set_parameter` / `end_set_parameter`.
  - If `let Some(idx) = actions.select_tab_variant`: set `state.params.tab_variant` to `(idx as i32 + 1).clamp(1, notefy_dsp::tab::MAX_TAB_VARIANTS as i32)` via `setter`.

---

### 5. Parallel Execution Architecture (Waves & Blockers)

To allow multiple coding agents to implement this feature concurrently without merge conflicts, work is partitioned into 4 waves with strictly disjoint file ownership inside each parallel wave:

```mermaid
flowchart TD
    W1["Wave 1 — Track A: Tab Data Contract\n(crates/notefy-dsp/src/tab.rs, lib.rs)"]
    W2A["Wave 2 — Track B1: DP Solver\n(crates/notefy-dsp/src/tab/solver.rs,\ntests/tab_solver.rs)"]
    W2B["Wave 2 — Track B2: Tab UI Panel\n(crates/notefy-ui/src/tab.rs, theme.rs,\nlib.rs, tests.rs)"]
    W2C["Wave 2 — Track B3: Host Params & Settings\n(crates/notefy-plugin/src/params.rs,\nsettings.rs)"]
    W3A["Wave 3 — Track C1: Editor Wiring\n(crates/notefy-plugin/src/editor.rs)"]
    W3B["Wave 3 — Track C2: Standalone Preview\n(crates/notefy-ui/examples/preview.rs)"]
    W4["Wave 4 — Workspace Verification & Manual Check"]

    W1 --> W2A
    W1 --> W2B
    W1 --> W2C
    W2B --> W3A
    W2C --> W3A
    W2A --> W3B
    W2B --> W3B
    W3A --> W4
    W3B --> W4
```

- **Wave 1 (Sequential Foundation — 1 agent):** Defines `InstrumentProfile`, `TabNote`, `TabVariant`, `TabArrangement`, constants, and `generate_tab_variants` stub returning `TabArrangement::default()`.
- **Wave 2 (3 Parallel Agents — zero overlapping files):**
  - Track B1 touches ONLY `crates/notefy-dsp/src/tab/solver.rs` + `crates/notefy-dsp/tests/tab_solver.rs` (plus wiring `solver::solve` inside `tab.rs`).
  - Track B2 touches ONLY `crates/notefy-ui/src/{tab.rs, theme.rs, lib.rs, tests.rs}`. Uses synthetic `TabArrangement` fixtures in `tab.rs` unit tests so it does not depend on B1 being finished.
  - Track B3 touches ONLY `crates/notefy-plugin/src/{params.rs, settings.rs}`.
- **Wave 3 (2 Parallel Agents — zero overlapping files):**
  - Track C1 (blocked by B2 + B3) touches ONLY `crates/notefy-plugin/src/editor.rs`.
  - Track C2 (blocked by B1 + B2) touches ONLY `crates/notefy-ui/examples/preview.rs`.
- **Wave 4 (Final Verification — 1 agent + `[USER]` FL Studio check):** Runs workspace checks and visual/DAW verification.

---

## Risks / Trade-offs

- **[Dense rapid notes overlapping visually in tab panel]** → When zoomed far out, adjacent fret badges on the same string may visually touch or overlap. Mitigation: render badges in chronological order with a crisp `1 px` dark outline so the latest badge remains readable; users can zoom in horizontally using existing Ctrl+wheel / ruler zoom.
- **[Solver latency on very large clips (10,000+ notes)]** → Viterbi DP is linear in chord groups (`O(M * K^2)`), typically `< 2 ms` for 1,000 monophonic notes, but could take tens of milliseconds on dense 10,000-note polyphonic clips if re-run every frame. Mitigation: `TabCache` fingerprints `snapshot.events` and only recomputes on change; `MAX_CHORD_CANDIDATES = 64` bounds worst-case `K^2`.
- **[Live recording mutating the active note every frame]** → While a note is actively sounding, its `end_sec` grows every frame, which would invalidate a cache that hashes `end_sec`. Mitigation: `TabCache` fingerprint hashes `(id, midi, start_sec.to_bits())` only (not `end_sec` or `is_active`) for the solver input, and `tab::show` reads live `is_active` / `end_sec` from `snapshot.events` when highlighting active badges. This keeps live 60 fps recording at zero solver recomputations per frame while a note sustains!
