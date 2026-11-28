# Design: Guitar Tab Visualization

## Context

Notefy captures monophonic and polyphonic notes into chronological `NoteEvent` slices (`crates/notefy-dsp/src/types.rs`) and renders them on a scrolling piano-roll timeline (`crates/notefy-ui/src/timeline.rs`). See `proposal.md` for motivation and scope.

Key existing constraints:
- **Crate isolation**: `notefy-dsp` has zero GUI/plugin deps; `notefy-ui` depends only on `egui 0.31` + `notefy-dsp`; `notefy-plugin` wires `nih_plug` + `nih_plug_egui` + `notefy-dsp` + `notefy-ui`.
- **Audio thread safety**: `process()` must remain allocation-free and lock-free. Tab generation runs strictly on the UI thread from `snapshot.events`.
- **Non-breaking `VisualizerSnapshot`**: `VisualizerSnapshot` is constructed in 25+ test/example sites; host-controlled UI flags (`show_confidence_meter`) are passed via setters on `NotefyUi` rather than adding fields to `VisualizerSnapshot`.
- **`timeline::show` fills `ui.available_size()`**: it allocates ruler, canvas and a `SCROLLBAR_HEIGHT` scrollbar from whatever space the passed `Ui` has left (`timeline.rs` L132–152). Space is therefore reserved for the tab panel by constraining the `Ui` handed to the timeline, not by changing `timeline::show`.
- **`snapshot.events`** is the permanent history (`NoteHistory::new_permanent()` in `pipeline.rs`): ascending `id`, chronological, never time-expired; it is cleared on "Clear" and truncated on punch-in. Active notes have `is_active == true` and `end_sec == now`.
- **Existing click highlight**: `NotefyViewState.last_clicked: Option<(u64, Instant)>` and `timeline::CLICK_HIGHLIGHT` (200 ms) already implement the audition highlight; the tab reuses both.

## Goals / Non-Goals

**Goals:**
- Pin exact public data types, constants, solver cost equations, UI layout geometry, and host parameter IDs so multiple coding agents can implement independent tracks in parallel with zero ambiguity and zero merge conflicts.
- Guarantee deterministic, ergonomic, headstock-to-body ordered tab variations (up to 3) for 6-string standard 24-fret guitar, with an open-ended `InstrumentProfile` ready for future fretted instruments.
- Align the tab panel pixel-for-pixel horizontally with the piano-roll timeline in the same frame (0-frame lag).

**Non-Goals:**
- Instrument/tuning selector UI, alternate tunings, capo, playing technique notation, tab file export, or manual fret editing (all deferred to future iterations).
- Zoom / pan / seek interaction on the tab panel itself (see Decision 3, "Input policy").
- Marking omitted notes on the piano roll (only a count + tooltip is shown on the tab header).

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
/// Candidate voicings kept per chord group per zone before the Viterbi pass.
pub const MAX_ZONE_CANDIDATES: usize = 12;
/// Minimum `mean_fret` distance between two returned variants.
pub const MIN_VARIANT_MEAN_GAP: f32 = 2.0;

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

    /// Inclusive `(min_midi, max_midi)` envelope, or `None` if `strings` is empty.
    /// INFORMATIONAL ONLY (docs, tooltips, tests): for exotic tunings with a gap larger than
    /// `max_fret` between strings, an in-envelope pitch may still be unplayable. The solver
    /// decides playability with `positions_for_midi`, never with this envelope.
    pub fn playable_midi_range(&self) -> Option<(u8, u8)> {
        let min = *self.strings.iter().min()?;
        let max = self.strings.iter().max()?.saturating_add(self.max_fret).min(127);
        Some((min, max))
    }

    /// All `(string_idx, fret)` positions that produce `midi` on this instrument,
    /// ascending by `string_idx`.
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
/// Live state (`end_sec`, `is_active`) is deliberately NOT stored: the arrangement is cached, so
/// copies would go stale. Consumers look the event up by `event_id` in `snapshot.events`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TabNote {
    pub event_id: u64,
    pub midi: u8,
    pub string_idx: usize,
    pub fret: u8,
    pub start_sec: f64,
}

/// One complete fingering variation across the fretboard.
#[derive(Debug, Clone, PartialEq)]
pub struct TabVariant {
    /// Placed notes, ordered chronologically by `(start_sec, string_idx, event_id)`.
    pub notes: Vec<TabNote>,
    /// Mean fret across all placed notes, open strings counted as `0` (used for headstock-to-body sorting).
    pub mean_fret: f32,
    /// Median fret across all placed notes (tie-breaker).
    pub median_fret: f32,
}

/// Result of tab generation for a slice of `NoteEvent`s.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TabArrangement {
    /// Up to `MAX_TAB_VARIANTS` (3) distinct variations, ordered ascending by `mean_fret`
    /// (Variant 0 = closest to headstock, Variant N-1 = closest to body).
    /// Variant numbers are POSITION-RELATIVE, not stable identities: dropping a near-duplicate
    /// variant renumbers the others (see section 2, step 6).
    pub variants: Vec<TabVariant>,
    /// Number of input notes with a finite `start_sec` that were NOT placed: no playable position,
    /// more than `profile.strings.len()` simultaneous notes, or an unresolvable same-string collision.
    pub omitted_count: usize,
}

pub fn generate_tab_variants(
    events: &[crate::NoteEvent],
    profile: &InstrumentProfile,
) -> TabArrangement
```

**Module layout (pinned, removes a cross-track edit):** `tab.rs` declares `mod solver;` and `generate_tab_variants` is exactly `solver::solve(events, profile)`. Wave 1 creates `tab/solver.rs` containing only the stub `pub(super) fn solve(_: &[NoteEvent], _: &InstrumentProfile) -> TabArrangement { TabArrangement::default() }`. The solver track then edits ONLY `tab/solver.rs` (+ its test file); it never edits `tab.rs`.

---

### 2. Multi-Variant Clustering Solver (`crates/notefy-dsp/src/tab/solver.rs`)

**Decision:** Deterministic zone-anchored Viterbi (dynamic programming) solver over chronological `ChordGroup`s, executed for 3 fretboard zones (`Head`, `Mid`, `Body`), deduplicated, and sorted ascending by `mean_fret`.

**Rationale:** Viterbi DP finds the globally optimal path for each fretboard region in `O(M * K^2)` time (where `M` is chord group count and `K <= MAX_ZONE_CANDIDATES = 12`), naturally handling 5-fret clustering, fast-note jump penalties, and unavoidable >5-fret leaps.

**Alternatives considered:**
- Greedy left-to-right assignment: fails when a passage climbs out of a local minimum and cannot look ahead to avoid awkward jumps.
- K-shortest-paths Yen's algorithm: produces micro-variations differing by 1 note instead of distinct fretboard positions (Head / Mid / Body).

**Solver is a pure function of the fields listed in step 1.** The UI cache fingerprint (section 3) hashes exactly those fields; keep both in sync.

**Definitions (used below):** a *voicing* `v` is a `Vec<(string_idx: usize, fret: u8)>` parallel to its group's notes (same order as the group's priority order). For a voicing or variant `x`:
- `fretted_span(x)`: if at least 2 entries have `fret > 0`, `max(fret>0) - min(fret>0)`; else `0`.
- `mean_fret(x)`: arithmetic mean of all `fret as f32`, open strings counted as `0`.
- `anchor_fret(x)`: mean of `fret as f32` over entries with `fret > 0`, or `0.0` if all open.
- `mean_string(x)`: mean of `string_idx as f32`.
- `has_open(x)`: any `fret == 0`. `max_fret_of(x)`: largest `fret` in `x` (not the profile field).
- `string_indices(v)`: tuple of `string_idx` in voicing order (used only as a lexicographic tie-break).

**Pinned Algorithm Specification:**

1. **Sanitization & playability filter:**
   - If `events.is_empty()` or `profile.strings.is_empty()`, return `TabArrangement::default()`.
   - For each event in `events`:
     - Skip events where `!ev.start_sec.is_finite()` (not counted in `omitted_count`).
     - **Live-note normalisation (internal copy only, never emitted):** if `ev.is_active`, use `end_sec = f64::INFINITY` and `confidence = 1.0`. Otherwise `end_sec = if ev.end_sec.is_finite() && ev.end_sec >= ev.start_sec { ev.end_sec } else { ev.start_sec }` and `confidence = if ev.confidence.is_nan() { 0.0 } else { ev.confidence.clamp(0.0, 1.0) }`. This makes the result independent of fields that change every frame while a note sustains.
     - Compute `positions = profile.positions_for_midi(ev.midi)`. If empty, increment `omitted_count` and skip.
   - Sort remaining events ascending by `(start_sec.total_cmp, id)`.

2. **Chord Grouping:**
   - Walk sorted events; start a new `ChordGroup` when `ev.start_sec - group_start_sec > CHORD_WINDOW_SEC` (`0.030 s`), where `group_start_sec` is the `start_sec` of the FIRST event of the current group (anchored, NOT a sliding window).
   - Within each `ChordGroup` (its `start_sec` = `group_start_sec`):
     - Sort notes by `confidence` descending, tie-break by `midi` ascending, then `id` ascending (this is the *priority order*).
     - If `group.len() > profile.strings.len()`, truncate to `profile.strings.len()` and add the dropped count to `omitted_count`.

3. **Voicing Enumeration per `ChordGroup` (zone-independent):**
   - Backtrack over notes in priority order; each note tries its `positions` in ascending `string_idx`; every note must use a distinct string. (At most `strings.len()!` = 720 complete voicings for 6 strings, so no cap is needed.)
   - If zero valid voicings exist (e.g. two simultaneous notes that only fit one string), drop the last (lowest-priority) note from the group, increment `omitted_count`, and retry until at least 1 voicing exists (guaranteed when `group.len() == 1`).
   - Prefer compact voicings: if any voicing has `fretted_span <= MAX_CLUSTER_FRETS` (`5`), discard all voicings with a larger span.
   - Do NOT truncate here (truncation is per zone, step 5).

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
     - `open_high = if has_open(v) && max_fret_of(v) > MAX_CLUSTER_FRETS { W_OPEN_HIGH } else { 0.0 }`
     - `state_cost = zone_cost + span_cost + open_high`
   - **Per-zone candidate pruning:** for zone `z`, sort each group's voicings ascending by `(state_cost(v, z).total_cmp, string_indices(v))` and keep the first `MAX_ZONE_CANDIDATES` (`12`). Pruning per zone (not globally) is required so the Body zone is not starved of high-fret voicings.
   - **Transition cost `trans_cost(u, g_prev, v, g_curr)`** (`u` from `g_prev`, `v` from `g_curr`):
     - `delta_t = (g_curr.start_sec - g_prev.start_sec).max(0.0) as f32`
     - `speed_factor = if delta_t < 0.25 { 2.0 } else if delta_t < 0.50 { 1.5 } else { 1.0 }`
     - `df = (anchor_fret(v) - anchor_fret(u)).abs()`
     - `jump_cost = df * W_JUMP * speed_factor + if df > 5.0 { (df - 5.0) * W_CLUSTER_BREAK * speed_factor } else { 0.0 }`
     - `ds = (mean_string(v) - mean_string(u)).abs() * W_STRING_JUMP`
     - `clash_cost`: count of entries `(s_v, f_v)` in `v` where `u` has an entry `(s_u, f_u)` with `s_u == s_v && f_u != f_v` and the *normalised* `end_sec` of that `u` note `> g_curr.start_sec + OVERLAP_TOLERANCE_SEC`, multiplied by `W_STRING_CLASH`.
     - `trans_cost = jump_cost + ds + clash_cost`
     - **Known limitation (must be kept as a code comment `// shortcut: clash checks only the previous group, upgrade by carrying sounding notes in the DP state`):** a long sustained note two or more groups back is not considered, and the clash is a soft penalty, so a physically impossible same-string overlap can still appear in dense polyphonic material.
   - **DP:** `dp[0][k] = state_cost(v_k, z)`; `dp[i][k] = state_cost(v_k, z) + min_j(dp[i-1][j] + trans_cost(v_j, g_{i-1}, v_k, g_i))`; backtrack from the minimal `dp[M-1][k]`.
   - **Tie-breaking**: When two DP costs are within `1e-5`, pick the candidate with smaller `anchor_fret`, then smaller lexicographic `string_indices` tuple.

6. **Deduplication, Distinctness & Ordering:**
   - Convert each zone's backtracked path into a `TabVariant`, sorting `notes` by `(start_sec.total_cmp, string_idx, event_id)`.
   - Compute `mean_fret` and `median_fret` (middle value or average of two middle values of sorted frets).
   - Deduplicate variants whose `(event_id, string_idx, fret)` sequence is identical.
   - Sort unique variants ascending by `(mean_fret.total_cmp, median_fret.total_cmp, first_fret)`.
   - **Distinctness:** walk the sorted list and keep a variant only if it is the first, or `mean_fret - last_kept.mean_fret >= MIN_VARIANT_MEAN_GAP` (`2.0`). This removes micro-variations that differ from a lower variant by a few frets on a few notes. Result length is `<= MAX_TAB_VARIANTS`.
   - **Semantics for users/UI:** the order is always headstock → body, but variant *numbers* are positional. Variant `1` is the lowest-position arrangement, not a "best" arrangement.

---

### 3. UI Layout, Alignment & Caching (`crates/notefy-ui/src/tab.rs`, `lib.rs`, `theme.rs`)

**Decision (placement):** The tab panel sits **below the piano-roll scrollbar**. The scrollbar stays attached to the piano roll; the tab panel is a separate strip underneath. `timeline.rs` logic is unchanged.

**Pinned layout code shape (`NotefyUi::show`, after the 1 px HUD/timeline separator):**
```rust
let avail = ui.available_size();
let tab_h = if self.state.show_tab { tab::panel_height(avail.y) } else { 0.0 };
let top_left = ui.cursor().min;
let timeline_rect = egui::Rect::from_min_size(top_left, egui::vec2(avail.x, (avail.y - tab_h).max(0.0)));
ui.scope_builder(egui::UiBuilder::new().max_rect(timeline_rect), |ui| {
    timeline::show(ui, snapshot, &mut self.state, render_now, dt, &mut actions);
});
if tab_h > 0.0 {
    let tab_rect = egui::Rect::from_min_size(timeline_rect.left_bottom(), egui::vec2(avail.x, tab_h));
    ui.scope_builder(egui::UiBuilder::new().max_rect(tab_rect), |ui| {
        tab::show(ui, snapshot, &mut self.state, &mut actions);
    });
}
```
`timeline::show` runs first so it updates `state.view_start_sec` / `state.view_span_sec` (incl. follow-playhead and clamping) for the current frame; `tab::show` reads them afterwards (0-frame lag).

**Pinned geometry (`tab.rs`, all pure functions, unit-tested):**
- `panel_height(avail_h) = TAB_PANEL_HEIGHT.min(avail_h * TAB_MAX_HEIGHT_FRAC)`; if the result `< TAB_MIN_PANEL_HEIGHT` return `0.0` (panel not rendered; top-bar toggle still reflects `show_tab`).
- Panel layout top→bottom: 1 px divider (`theme::GRID`), `TAB_HEADER_HEIGHT` header, `staff_rect` (the rest).
- `staff_rect` x-range: gutter = `[panel.left, panel.left + GUTTER_WIDTH]`; **tab canvas = `[panel.left + GUTTER_WIDTH, panel.right]`**, which is by construction the same x-range as the timeline canvas (same `avail.x`, same left edge, same `GUTTER_WIDTH`).
- `row_h = staff_rect.height() / string_count as f32`; `string_y(i, n, staff) = staff.top() + (i as f32 + 0.5) * staff.height() / n as f32`.
- `badge_h = TAB_BADGE_HEIGHT.min(row_h - 1.0).max(4.0)`; badge width is the fixed `TAB_BADGE_MIN_WIDTH`. The fret number is drawn only when `badge_h >= 9.0`; below that the badge is a coloured block (hover tooltip still works). This keeps badges from overlapping vertically at the 45 % clamp.
- Badge X: `timeline::time_to_x(note.start_sec, view_end_sec, span, canvas_rect)` where `view_end_sec = state.view_start_sec + state.view_span_sec as f64` read AFTER `timeline::show`. Badge is **centred** on the note onset (the piano-roll block's left edge is the onset).
- Painting is clipped to the canvas rect (the gutter is never overdrawn). Cull a note when `x + w/2 < canvas.left() || x - w/2 > canvas.right()` or `x` is non-finite.
- Hit-testing iterates badges in reverse draw order (latest-drawn wins) and only considers badges whose clipped rect is non-empty.

**Pinned UI Constants (`crates/notefy-ui/src/theme.rs`):**
- `pub const TAB_PANEL_HEIGHT: f32 = 148.0;`
- `pub const TAB_MIN_PANEL_HEIGHT: f32 = 48.0;`
- `pub const TAB_HEADER_HEIGHT: f32 = 24.0;`
- `pub const TAB_MAX_HEIGHT_FRAC: f32 = 0.45;`
- `pub const TAB_BADGE_MIN_WIDTH: f32 = 18.0;`
- `pub const TAB_BADGE_HEIGHT: f32 = 15.0;`

**Input policy (pinned):** the tab panel allocates its rects with `Sense::click()` / `Sense::hover()` only (never `drag`). Mouse wheel, Ctrl/Cmd+wheel, Shift+wheel, middle/primary drag, double-click and Ctrl+right-click over the tab panel do NOTHING: they never change `view_start_sec`, `view_span_sec`, `follow_live` or `seek_to_sec`. Zoom, pan and seek remain exclusively on the piano roll, ruler and scrollbar (the timeline's wheel handling is gated on its own `response.hovered()`, so this holds automatically). Only left-click on a badge (audition) and left-click on a variant button are handled.

**Header (pinned):** `"Guitar Tab"` label at `panel.left + 8`, then variant buttons `"1"`..`"N"` (`N = variants.len()`, each `20 × 18` px, 4 px gap), then, right-aligned, the amber (`theme::ACTIVE_NOTE`) `"{n} omitted"` badge when `omitted_count > 0`.
- Effective variant: `effective = if state.tab_variant < variants.len() { state.tab_variant } else { 0 }`. The highlighted button and the drawn notes both use `effective`. `state.tab_variant` / the host param are NEVER overwritten by this fallback, so the user's choice returns when more variants become available.
- Variant button hover text: `"Frets {min}–{max} · avg {mean_fret:.1}"` where `min`/`max` are the lowest/highest `fret` over that variant's notes (open strings count as `0`).
- Omitted badge hover text: `"{n} notes not shown: pitch outside the instrument range, more than {string_count} simultaneous notes, or same-string clash"`.
- With `variants.len() == 0` no variant buttons are drawn.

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
  - `#[cfg(test)] pub(crate) last_tab_badge_rects: Vec<(u64, egui::Rect)>` (event id + rect of each drawn badge)
  - (Reuse the existing `last_clicked: Option<(u64, Instant)>` for the audition highlight; no new field.)
- Top menu bar (`draw_menu_bar`):
  - Add `Tab` `selectable_label(state.show_tab, "Tab")` right after `Auto-Focus`; clicking sets `actions.toggle_tab = true` and does NOT flip `state.show_tab` (the host owns the state, like `Follow Host`). Add `tab: egui::Rect` to `MenuRects` (+ `EMPTY`) so tests can click it.
- Visibility-only edit in `crates/notefy-ui/src/timeline.rs`: `const CLICK_HIGHLIGHT` becomes `pub(crate) const CLICK_HIGHLIGHT`. No other change to `timeline.rs`.
- Event lookup helper (`tab.rs`): `fn find_event(events: &[NoteEvent], id: u64) -> Option<&NoteEvent>` using `binary_search_by_key(&id, |e| e.id)` (events are ascending by `id`). Used for live `is_active` highlighting and for building the `audition_note` payload; a missing id means no highlight and no action.
- **`TabCache`** (`crates/notefy-ui/src/tab.rs`):
  ```rust
  pub(crate) type SolverFn = fn(&[NoteEvent], &InstrumentProfile) -> TabArrangement;
  pub(crate) struct TabCache { /* profile, solver, fingerprint: Option<u64>, arrangement, recomputes: usize */ }
  impl TabCache {
      pub(crate) fn new() -> Self;                    // guitar_6_standard() + notefy_dsp::tab::generate_tab_variants
      pub(crate) fn with_solver(solver: SolverFn) -> Self; // same profile, injected solver (tests)
      pub(crate) fn profile(&self) -> &InstrumentProfile;
      pub(crate) fn update(&mut self, events: &[NoteEvent]) -> &TabArrangement; // recompute only if fingerprint changed
      #[cfg(test)] pub(crate) fn recompute_count(&self) -> usize;
  }
  ```
  - The injectable `SolverFn` is the seam that lets the UI track test against a fixture solver before the real solver exists.
  - Fingerprint = 64-bit FNV-1a over `events.len()`, `profile.strings`, `profile.max_fret`, and per event: `id`, `midi`, `start_sec.to_bits()`, `is_active as u8`, and **only when `!is_active`**: `end_sec.to_bits()` and `confidence.to_bits()`. These are exactly the fields the solver reads (section 2, step 1), so a sustaining live note (growing `end_sec`, drifting `confidence`) causes ZERO recomputes per frame, and when the note ends the fingerprint changes once and the arrangement is recomputed once.
  - Hashing is `O(events)` per frame (cheap; 10 k events ≈ well under 1 ms).

---

### 4. Plugin Persistence & Wiring (`crates/notefy-plugin/src/{params,settings,editor}.rs`)

**Decision:** Add `show_tab: BoolParam` (`#[id = "show_tab"]`, default `false`) and `tab_variant: IntParam` (`#[id = "tab_variant"]`, range `1..=3`, default `1`) to `NotefyParams`, following the exact pattern of `show_confidence_meter` and `sync_transport`.

**Pinned helpers (`editor.rs`, `pub(crate)` so the wiring is unit-testable):**
```rust
pub(crate) fn tab_variant_param_to_idx(v: i32) -> usize {
    (v - 1).clamp(0, (notefy_dsp::tab::MAX_TAB_VARIANTS - 1) as i32) as usize
}
pub(crate) fn tab_variant_idx_to_param(idx: usize) -> i32 {
    (idx as i32 + 1).clamp(1, notefy_dsp::tab::MAX_TAB_VARIANTS as i32)
}
```

**Wiring in `editor.rs`:**
- Before `state.ui.show`:
  ```rust
  state.ui.set_show_tab(state.params.show_tab.value());
  state.ui.set_tab_variant(tab_variant_param_to_idx(state.params.tab_variant.value()));
  ```
- After `state.ui.show`:
  - If `actions.toggle_tab`: flip `state.params.show_tab` via `setter.begin_set_parameter` / `set_parameter` / `end_set_parameter`.
  - If `let Some(idx) = actions.select_tab_variant`: set `state.params.tab_variant` to `tab_variant_idx_to_param(idx)` via `setter`.
- The Settings drawer checkbox and the top-bar `Tab` button drive the same `show_tab` param; both stay in sync because the UI reads the param every frame.

---

### 5. Parallel Execution Architecture (Waves & Blockers)

To allow multiple coding agents to implement this feature concurrently without merge conflicts, work is partitioned into 4 waves with strictly disjoint file ownership inside each parallel wave:

```mermaid
flowchart TD
    W1["Wave 1 — Track A: Tab Data Contract\n(crates/notefy-dsp/src/tab.rs, tab/solver.rs stub, lib.rs)"]
    W2A["Wave 2 — Track B1: DP Solver\n(crates/notefy-dsp/src/tab/solver.rs,\ntests/tab_solver.rs)"]
    W2B["Wave 2 — Track B2: Tab UI Panel\n(crates/notefy-ui/src/tab.rs, theme.rs,\nlib.rs, tests.rs, timeline.rs visibility)"]
    W2C["Wave 2 — Track B3: Host Params & Settings\n(crates/notefy-plugin/src/params.rs,\nsettings.rs)"]
    W3A["Wave 3 — Track C1: Editor Wiring\n(crates/notefy-plugin/src/editor.rs)"]
    W3B["Wave 3 — Track C2: Standalone Preview\n(crates/notefy-ui/examples/preview.rs)"]
    W4["Wave 4 — Workspace Verification, Docs & Manual Check"]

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

- **Wave 1 (Sequential Foundation — 1 agent):** Defines `InstrumentProfile`, `TabNote`, `TabVariant`, `TabArrangement`, constants, `generate_tab_variants` (calls `solver::solve`), and the stub `tab/solver.rs`.
- **Wave 2 (3 Parallel Agents — zero overlapping files):**
  - Track B1 touches ONLY `crates/notefy-dsp/src/tab/solver.rs` + `crates/notefy-dsp/tests/tab_solver.rs`.
  - Track B2 touches ONLY `crates/notefy-ui/src/{tab.rs, theme.rs, lib.rs, tests.rs}` plus the one-word visibility edit in `timeline.rs`. Tests inject a fixture solver via `TabCache::with_solver` so B2 never depends on B1.
  - Track B3 touches ONLY `crates/notefy-plugin/src/{params.rs, settings.rs}`.
- **Wave 3 (2 Parallel Agents — zero overlapping files):**
  - Track C1 (blocked by B2 + B3) touches ONLY `crates/notefy-plugin/src/editor.rs`.
  - Track C2 (blocked by B1 + B2) touches ONLY `crates/notefy-ui/examples/preview.rs`.
- **Wave 4 (Final Verification — 1 agent + `[USER]` FL Studio check):** Runs workspace checks, visual/DAW verification, and updates user-facing docs (`README.md`, `openspec/config.yaml`).

---

## Risks / Trade-offs

- **[Dense rapid notes overlapping visually in tab panel]** → When zoomed far out, adjacent fret badges on the same string may visually touch or overlap. Mitigation: render badges in chronological order with a crisp `1 px` dark outline so the latest badge remains readable (and wins hit-tests); users can zoom in horizontally using the piano roll's existing Ctrl+wheel / ruler zoom (the tab panel itself does not zoom, see Input policy).
- **[Solver latency on very large clips (10,000+ notes)]** → Viterbi DP is linear in chord groups: `O(M * K^2)` with `K <= 12`, so `10,000` groups cost about `10,000 × 3 zones × 144 ≈ 4.3 M` transition evaluations (a few tens of ms in release). Mitigation: `TabCache` recomputes only when the fingerprint changes (once per new/finished note), and `MAX_ZONE_CANDIDATES = 12` bounds worst-case `K^2`. A perf test in `tab_solver.rs` guards regressions; the agent MUST report the measured time and lower `MAX_ZONE_CANDIDATES` rather than weaken the test if it fails.
- **[Live recording mutating the active note every frame]** → An active note's `end_sec` and `confidence` change every frame. Mitigation: the solver normalises active notes (`end_sec = +inf`, `confidence = 1.0`) and the cache fingerprint hashes `end_sec`/`confidence` only for finished notes. Live recording therefore causes zero solver runs per frame and exactly one when a note ends or a new note starts.
- **[Retroactive re-fingering during live recording]** → Every new note re-solves the whole history, so already-displayed badges can change string/fret. Accepted for v1 (history is permanent, solve is cached); freezing old fingerings is deferred. Document in the final report; no code needed.
- **[Variant numbers are positional]** → Dedup / distinctness can renumber variants as content changes, and the persisted `tab_variant` may exceed `variants.len()`. Mitigation: the effective-variant fallback never overwrites the stored choice, and each variant button shows a fret-range tooltip.
- **[Soft same-string clash]** → See the pinned `// shortcut:` limitation in section 2, step 5.
- **[Omitted notes are not marked on the piano roll]** → Only the header count + tooltip is shown. Accepted for v1.
