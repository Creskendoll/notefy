# Spec Delta

## Purpose

Halves the top HUD height to 60 px so the timeline and Guitar Tab panel have more vertical space while keeping note readout, cents bar, chord pills, and confidence meter legible.

## ADDED Requirements

### Requirement: 60 px top HUD height
The top HUD strip SHALL have a nominal height of `60.0` logical pixels (50% of the previous `120.0` px height), clamping gracefully when available height is smaller.

#### Scenario: HUD occupies 60 px at standard window size
- **WHEN** the plugin window is rendered at `>= 480x300` logical pixels
- **THEN** the top HUD strip height SHALL be `60.0` px

### Requirement: Non-overlapping compact HUD contents
Within the `60.0` px HUD height, the note name, Hz/cents readout, cents tuning bar (`[-50c, +50c]`), optional chord pills (when `active_notes.len() > 1`), and optional confidence meter SHALL all render inside the HUD bounds without clipping or overlapping.

#### Scenario: Active note with confidence meter fits within 60 px HUD
- **WHEN** `show_confidence_meter` is `true` and multiple `active_notes` are present in a `900x60` HUD rect
- **THEN** `conf_bar`, `tuning_bar`, and `pills` rects SHALL each have positive width and height and lie completely inside `[0, 60]` vertically
