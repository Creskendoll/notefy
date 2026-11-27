# Proposal: ui-hud-stability — Stop HUD Pitch/Tuning Bar Vertical Twitching

## Parallelization & Dependencies

- **Wave:** `Wave 1` (`[PARALLEL]`)
- **Can run in parallel with:** `ui-timeline-ux`, `clip-streaming-worker`
- **Depends on:** None
- **Owned crates/files:**
  - `crates/notefy-ui/src/hud.rs`
- **Out of scope:**
  - Timeline rendering (`timeline.rs`), top menu bar (`lib.rs`), plugin parameters/settings (`notefy-plugin`), guitar tab / fretboard mapping.

## Why

In `crates/notefy-ui/src/hud.rs`, `show_inner` currently reserves the `22.0` px polyphonic chord-pill strip above the cents tuning bar only when `snapshot.active_notes.len() > 1`. As a musician plays and the active voice count fluctuates between `0`/`1` and `2+`, `bar_rect_area` shifts vertically by `22.0` px (`11.0` px center shift), making the tuning bar and optional confidence meter visibly twitch up and down.

## What Changes

- Always reserve the fixed `22.0` px pill strip at the top of `center_rect` in `crates/notefy-ui/src/hud.rs` regardless of `snapshot.active_notes.len()`, so `bar_rect_area` has a constant vertical position across `0`, `1`, and `2..=8` active notes.
- Continue painting chord badges only when `snapshot.active_notes.len() > 1` (leaving the reserved strip blank when `0` or `1` note is active so single-note layout stays uncluttered and `HudButtonRects.pills` remains `Rect::NOTHING`).
- Add unit tests in `crates/notefy-ui/src/hud.rs` verifying zero vertical shift (`0.0` px delta) of the tuning bar and confidence meter across `0`, `1`, and `3` active notes at both `900×520` and `480×300`.

## Capabilities

### New Capabilities
- `hud-tuning-bar-stability`: Constant-geometry vertical layout for the HUD cents tuning bar and confidence meter regardless of polyphonic chord-pill visibility.

### Modified Capabilities
- None.

## Impact

- Pure UI layout change inside `crates/notefy-ui/src/hud.rs`; no public API changes, no audio-thread changes, and zero file overlap with other Wave 1 changes.
