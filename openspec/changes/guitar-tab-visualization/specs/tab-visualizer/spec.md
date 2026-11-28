## ADDED Requirements

### Requirement: Optional Collapsible Tab Panel Toggle

`NotefyUi` SHALL provide a top-bar `Tab` toggle button reflecting `show_tab` (default `false`). When hidden, the tab panel SHALL consume `0 px`. When visible, it SHALL render beneath the piano roll at `148 px` clamped to `<= 45%` of post-HUD vertical height so the piano roll remains usable at `480 x 300 px`. Clicking `Tab` SHALL set `UiActions::toggle_tab = true`.

#### Scenario: Tab panel hidden by default
- **WHEN** `NotefyUi::new()` renders a frame without enabling `show_tab`
- **THEN** `ui.show_tab()` is `false`, the tab panel rect is empty, and clicking the top-bar `Tab` button returns `UiActions { toggle_tab: true, .. }`

#### Scenario: Minimum window height clamp prevents piano-roll collapse
- **WHEN** `NotefyUi::show` renders inside a `480 x 300` viewport with `show_tab == true`
- **THEN** both the piano-roll canvas and the tab panel have positive heights (`> 0 px`), the tab panel height does not exceed `45%` of the post-HUD area, and no panic occurs

---

### Requirement: Horizontal Time Alignment with Piano Roll

When visible, the tab panel SHALL share the exact horizontal viewport (`view_start_sec`, `view_span_sec`), left gutter width (`48 px`), and playhead X coordinate with the piano-roll timeline in the same frame (zero-frame lag). Fret badges and playhead SHALL align within `1.0 px` of the piano roll.

#### Scenario: Fret badge aligns horizontally with piano-roll note start
- **WHEN** a playable `NoteEvent` at `start_sec = 2.5` is visible in both the piano roll and the tab panel (`show_tab == true`)
- **THEN** the center X coordinate of the tab fret badge equals `timeline::time_to_x(2.5, ...)` within `1.0 px` and the tab canvas shares the same `left` and `right` X bounds as the piano-roll canvas

---

### Requirement: Tab Header, Variation Selector, and Out-of-Range Badge

The tab panel SHALL render a `24 px` header with `"Guitar Tab"`, variation buttons `"1"`..`"3"` for `0..variants.len()`, and a `"{n} out of range"` badge shown only when `omitted_count > 0`. Clicking button `i` SHALL emit `UiActions::select_tab_variant = Some(i)`. Out-of-bounds `tab_variant` indices SHALL fall back to index `0`.

#### Scenario: Selecting a tab variation emits action
- **WHEN** `show_tab == true`, `variants.len() >= 2`, and the user clicks variation button `"2"`
- **THEN** `NotefyUi::show` returns `UiActions { select_tab_variant: Some(1), .. }`

#### Scenario: Out-of-range badge visibility
- **WHEN** `snapshot.events` contains MIDI `36` (C2, out of guitar range) and MIDI `64` (E4)
- **THEN** the tab header renders the `"1 out of range"` badge; when all events are in `40..=88` and `<= 6` voices, no out-of-range badge is rendered

#### Scenario: Out-of-bounds selected variant index falls back safely
- **WHEN** `set_tab_variant(2)` is active but the current notes only produce `1` unique variant
- **THEN** the panel renders variant `0` without panicking

---

### Requirement: Fretboard Staff Rendering and Theme Consistency

The tab panel SHALL render `profile.strings.len()` (6) horizontal string lines (`1.0 px`, `theme::GRID`) over `theme::BG`, string labels (`e`, `B`, `G`, `D`, `A`, `E`) in the `48 px` gutter (`theme::PANEL_BG`), and a `theme::ACCENT` playhead. Active fret badges SHALL use `theme::ACTIVE_NOTE` fill with `theme::BLOCK_LABEL_TEXT` text; inactive badges SHALL use `theme::PANEL_BG` fill, `theme::pitch_class_color(midi)` border, and `theme::TEXT` text.

#### Scenario: Empty events render clean staff
- **WHEN** `show_tab == true` and `snapshot.events` is empty (`&[]`)
- **THEN** the 6 string lines, gutter labels, and playhead render with zero fret badges and zero panics

#### Scenario: Hostile and large event slices render safely
- **WHEN** `show_tab == true` and `snapshot.events` contains `10,000` events or events with `NaN`/`inf` timestamps
- **THEN** rendering skips non-finite and off-screen events and completes without panicking

---

### Requirement: Hover Tooltip, Click-to-Audition, and Cached Recomputation

Hovering a fret badge SHALL show `"{note_label} · String {n} ({str_label}) · Fret {fret} · {t:.2}s"` (respecting `accidental_style`). Left-clicking a fret badge SHALL emit `UiActions::audition_note = Some(event)` and highlight its border for `200 ms`. `NotefyUi` SHALL cache `TabArrangement` by event fingerprint so unchanged frames skip recomputation.

#### Scenario: Left-clicking a fret badge triggers audition
- **WHEN** `show_tab == true` and the user left-clicks a visible fret badge for event ID `42`
- **THEN** `NotefyUi::show` returns `UiActions { audition_note: Some(ev), .. }` where `ev.id == 42`

#### Scenario: Unchanged events hit the arrangement cache
- **WHEN** `NotefyUi::show` is called twice consecutively with identical `snapshot.events`
- **THEN** the tab solver runs only once and the second frame reuses the cached `TabArrangement`
