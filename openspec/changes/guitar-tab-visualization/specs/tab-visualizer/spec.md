## ADDED Requirements

### Requirement: Optional Collapsible Tab Panel Toggle and Input Isolation

`NotefyUi` SHALL provide a top-bar `Tab` toggle button reflecting `show_tab` (default `false`). When hidden, it consumes `0 px`. When visible, it renders below the piano-roll scrollbar at `148 px` clamped to `<= 45%` of post-HUD height (hidden if `< 48 px`). Clicking `Tab` sets `UiActions::toggle_tab = true`. Wheel, drag, double-click, and Ctrl+right-click over the tab panel SHALL NOT zoom, pan, or seek.

#### Scenario: Tab panel hidden by default
- **WHEN** `NotefyUi::new()` renders a frame without enabling `show_tab`
- **THEN** `ui.show_tab()` is `false`, the tab panel rect is empty, and clicking the top-bar `Tab` button returns `UiActions { toggle_tab: true, .. }`

#### Scenario: Minimum window height clamp prevents piano-roll collapse
- **WHEN** `NotefyUi::show` renders inside a `480 x 300` viewport with `show_tab == true`
- **THEN** both the piano-roll canvas and the tab panel have positive heights (`> 0 px`), the tab panel height does not exceed `45%` of the post-HUD area, and no panic occurs

#### Scenario: Wheel and drag over tab panel do not scroll or zoom
- **WHEN** `show_tab == true` and the user scrolls the mouse wheel, Ctrl+wheels, or middle-drags over the tab panel
- **THEN** `view_start_sec`, `view_span_sec`, `follow_live`, and `seek_to_sec` remain unchanged

---

### Requirement: Horizontal Time Alignment with Piano Roll

When visible, the tab panel SHALL share the exact horizontal viewport (`view_start_sec`, `view_span_sec`), left gutter width (`48 px`), and playhead X coordinate with the piano-roll timeline in the same frame (zero-frame lag). Fret badges (centered on note onset) and playhead SHALL align within `1.0 px` of the piano roll, clipped to the tab canvas rect.

#### Scenario: Fret badge aligns horizontally with piano-roll note start
- **WHEN** a playable `NoteEvent` at `start_sec = 2.5` is visible in both the piano roll and the tab panel (`show_tab == true`)
- **THEN** the center X coordinate of the tab fret badge equals `timeline::time_to_x(2.5, ...)` within `1.0 px` and the tab canvas shares the same `left` and `right` X bounds as the piano-roll canvas

---

### Requirement: Tab Header, Variation Selector, and Omitted Badge

The `24 px` header SHALL show `"Guitar Tab"`, variation buttons `"1"`..`"N"` (`0..variants.len()`, hover `"Frets {min}–{max} · avg {mean_fret:.1}"`), and a `"{n} omitted"` badge with reason tooltip when `omitted_count > 0`. Clicking button `i` emits `UiActions::select_tab_variant = Some(i)`. Out-of-bounds `tab_variant` renders and highlights index `0` without mutating `tab_variant`.

#### Scenario: Selecting a tab variation emits action
- **WHEN** `show_tab == true`, `variants.len() >= 2`, and the user clicks variation button `"2"`
- **THEN** `NotefyUi::show` returns `UiActions { select_tab_variant: Some(1), .. }`

#### Scenario: Omitted badge visibility
- **WHEN** `snapshot.events` contains MIDI `36` (C2, out of guitar range) and MIDI `64` (E4)
- **THEN** the tab header renders the `"1 omitted"` badge; when all events are in `40..=88` and `<= 6` voices with no same-string clash, no omitted badge is rendered

#### Scenario: Out-of-bounds selected variant index falls back safely without mutating state
- **WHEN** `set_tab_variant(2)` is active but the current notes only produce `1` unique variant
- **THEN** the panel highlights button `"1"` and renders variant `0` without panicking, and `ui.tab_variant()` remains `2`

---

### Requirement: Fretboard Staff Rendering and Theme Consistency

The staff SHALL draw `profile.strings.len()` lines (`1.0 px`, `theme::GRID`) on `theme::BG`, string labels (`e`..`E`) in the `48 px` gutter (`theme::PANEL_BG`), and a `theme::ACCENT` playhead. Badge height clamps to `TAB_BADGE_HEIGHT.min(row_h - 1.0).max(4.0)` (text if `>= 9.0`). Active badges (live `event_id` lookup) use `theme::ACTIVE_NOTE` + `theme::BLOCK_LABEL_TEXT`; inactive use `theme::PANEL_BG`, `theme::pitch_class_color(midi)` border, and `theme::TEXT`.

#### Scenario: Empty events render clean staff
- **WHEN** `show_tab == true` and `snapshot.events` is empty (`&[]`)
- **THEN** the 6 string lines, gutter labels, and playhead render with zero fret badges and zero panics

#### Scenario: Hostile and large event slices render safely
- **WHEN** `show_tab == true` and `snapshot.events` contains `10,000` events or events with `NaN`/`inf` timestamps
- **THEN** rendering skips non-finite and off-screen events and completes without panicking

---

### Requirement: Hover Tooltip, Click-to-Audition, and Cached Recomputation

Hovering a badge SHALL show `"{note_label} · String {n} ({str_label}) · Fret {fret} · {t:.2}s"` (`midi_to_label`). Left-clicking a badge (reverse draw-order hit-test) emits `UiActions::audition_note = Some(event)` and highlights its border for `200 ms` (`timeline::CLICK_HIGHLIGHT`). `TabCache` hashes `(id, midi, start_sec.to_bits(), is_active)` plus `end_sec`/`confidence` only when `!is_active`, skipping recomputes while live notes sustain.

#### Scenario: Left-clicking a fret badge triggers audition
- **WHEN** `show_tab == true` and the user left-clicks a visible fret badge for event ID `42`
- **THEN** `NotefyUi::show` returns `UiActions { audition_note: Some(ev), .. }` where `ev.id == 42`

#### Scenario: Unchanged or sustaining live events hit the arrangement cache
- **WHEN** `NotefyUi::show` is called twice consecutively with identical `snapshot.events`, or with an active note (`is_active == true`) whose `end_sec` and `confidence` update
- **THEN** the tab solver runs only once and the second frame reuses the cached `TabArrangement`
