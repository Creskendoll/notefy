# Spec Delta

## Purpose
Defines the live heads-up display (HUD) and interactive view controls in `notefy-ui`.

## ADDED Requirements

### Requirement: Live Current Note and Cents Tuning Meter
The HUD SHALL display the active note label (name + octave per `accidental_style`), the exact frequency of `current_pitch` with one decimal (`"440.8 Hz"`), the signed cents, a `-50c..+50c` tuning bar (green within ±5 c, amber within ±15 c, red beyond), and a signal/confidence indicator; when `active_note` is `None` it SHALL show `--` and hide the needle without clearing the timeline.

#### Scenario: Active note vs. silence
- **WHEN** `active_note` is `Some(A4, +3c)` and `current_pitch.frequency_hz == 440.76`
- **THEN** the HUD displays `A4`, `440.8 Hz`, `+3 c`, and `cents_to_frac(3.0) == 0.53` (needle slightly right of center); when `None`, it displays `--`

#### Scenario: Tuning bar mapping
- **WHEN** `cents_to_frac` is evaluated at −50, 0, +50, −80, +80
- **THEN** it returns 0.0, 0.5, 1.0, 0.0, 1.0

### Requirement: Interactive View Controls
The HUD SHALL provide Freeze (UI-local, never returned in `UiActions`), Clear (sets `UiActions.clear_history` for exactly one frame), and a `#`/`b` button showing the current style (sets `UiActions.toggle_accidental_style` for exactly one frame).

#### Scenario: User toggles Freeze
- **WHEN** the user clicks Freeze ON while `now_sec = 12.0` and later snapshots have `now_sec = 15.0`
- **THEN** the timeline is rendered with `now = 12.0` until Freeze is toggled OFF, the HUD keeps showing the live note, and `is_frozen()` reflects the state

#### Scenario: Clear and accidental toggle
- **WHEN** the user clicks Clear, then in a later frame clicks `#`/`b`
- **THEN** `show()` returns `clear_history == true` once (and `false` on the next frame without a click), and later `toggle_accidental_style == true` once; the UI itself never mutates the snapshot
