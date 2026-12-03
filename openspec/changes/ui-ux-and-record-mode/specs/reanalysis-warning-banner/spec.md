# Spec Delta

## Purpose

Styles the "Settings changed" re-analysis confirmation prompt as a high-visibility yellow/amber warning banner with explicit spacing, destructive/primary action buttons, and pointing-hand hover cursors.

## ADDED Requirements

### Requirement: Re-analysis prompt uses yellow warning banner styling with spacing
When `reanalysis_pending_confirm` is `true`, the prompt bar below the top menu bar SHALL render in a full-width frame with fill `WARNING_BANNER_BG` (`rgb(0x3B, 0x2F, 0x17)`), a `1.0 px` `TUNE_AMBER` (`rgb(0xFF, 0xB7, 0x4D)`) bottom border, `10 px` horizontal and `6 px` vertical inner margin, `8.0 px` horizontal item spacing, and `TUNE_AMBER` text `"Settings changed — re-analyze audio and discard manual edits?"`. When `false`, the banner height SHALL be `0.0 px`.

#### Scenario: Warning banner displays with yellow styling and positive spacing between elements
- **WHEN** `reanalysis_pending_confirm` is `true` in a 900×520 viewport
- **THEN** the warning banner renders with fill `rgb(0x3B, 0x2F, 0x17)`, amber text `rgb(0xFF, 0xB7, 0x4D)`, and a horizontal gap `>= 6.0 px` between `"Re-analyze (discard edits)"` and `"Keep edits"`

#### Scenario: Warning banner is absent when no confirmation is pending
- **WHEN** `reanalysis_pending_confirm` is `false`
- **THEN** neither warning banner text nor action buttons are painted and both test button rects equal `Rect::NOTHING`

### Requirement: Re-analysis prompt buttons use destructive and primary styles with hover cursor
Inside the warning banner, `"Re-analyze (discard edits)"` SHALL use the destructive button fill `BTN_DESTRUCTIVE_BG` (`rgb(0x6A, 0x36, 0x3B)`), and `"Keep edits"` SHALL use the primary button fill `BTN_PRIMARY_BG` (`rgb(0x32, 0x5E, 0x76)`), matching the instrument editor's button styles. Hovering either button SHALL set `CursorIcon::PointingHand`. Clicking `"Re-analyze (discard edits)"` SHALL emit `confirm_reanalysis == true` and clicking `"Keep edits"` SHALL emit `dismiss_reanalysis == true`.

#### Scenario: Hovering either prompt button sets pointing-hand cursor
- **WHEN** `reanalysis_pending_confirm` is `true` and the pointer moves over `"Re-analyze (discard edits)"` or `"Keep edits"`
- **THEN** `platform_output.cursor_icon` equals `CursorIcon::PointingHand`

#### Scenario: Clicking destructive and primary buttons emits distinct actions
- **WHEN** `reanalysis_pending_confirm` is `true` and the user clicks `"Re-analyze (discard edits)"`, or in a separate frame clicks `"Keep edits"`
- **THEN** the first click emits `confirm_reanalysis == true` (and `dismiss_reanalysis == false`), and the second emits `dismiss_reanalysis == true` (and `confirm_reanalysis == false`)

#### Scenario: Narrow viewport wraps or clips without panicking
- **WHEN** `reanalysis_pending_confirm` is `true` in a narrow 480×300 viewport
- **THEN** both buttons remain clickable with positive width and height and no `NaN` layout coordinates
