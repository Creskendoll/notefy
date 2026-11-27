# Spec: hud-tuning-bar-stability

## ADDED Requirements

### Requirement: Constant vertical position of the HUD tuning bar across voice counts
The HUD center column (`crates/notefy-ui/src/hud.rs`) MUST reserve a fixed `22.0` px strip at the top of `center_rect` for polyphonic note pills regardless of whether `snapshot.active_notes.len()` is `0`, `1`, or `2..=8`, so the cents tuning bar and optional confidence meter never shift vertically as notes start or stop.

#### Scenario: Tuning bar Y-coordinates are identical for 0, 1, and 3 active notes
- **WHEN** `hud::show_with_rects` renders frames at `900×520` (and `480×300`) with `active_notes.len() == 0`, `active_notes.len() == 1`, and `active_notes.len() == 3`
- **THEN** the tuning bar `Rect` (`bar_rect`) has identical `top()` and `bottom()` coordinates (tolerance `<= 0.01` px) across all three frames
- **AND** when `show_confidence_meter == true`, `conf_bar.top()` and `conf_bar.bottom()` are identical (tolerance `<= 0.01` px) across all three frames and remain strictly inside the `120.0` px HUD band (`hud_rect.contains_rect(conf_bar)`).

#### Scenario: Chord pills render only for 2+ active notes
- **WHEN** `hud::show_with_rects` renders with `active_notes.len() <= 1`
- **THEN** no chord pill badges are painted (`rects.pills == Rect::NOTHING`)
- **AND** when `active_notes.len() == 3`, chord pills paint inside the reserved top `22.0` px strip without overlapping `bar_rect` (`rects.pills.bottom() <= rects.tuning_bar.top()`).

#### Scenario: Degenerate or shrunken HUD height does not panic or clip
- **WHEN** `hud::show_with_rects` renders inside a rect with height `0.0` px, `16.0` px, or `30.0` px (smaller than `PILLS_STRIP_HEIGHT + 24.0`)
- **THEN** rendering does not panic, `split` is clamped to `center_rect.bottom()`, and `paint_tuning_bar` cleanly returns `None` when remaining height is `< 24.0` px.
