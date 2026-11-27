# Proposal: p5 — Documentation & README Update

## Why

Once polyphonic note recognition (`max_voices`) is implemented across `notefy-dsp`, `notefy-ui`, and `notefy-plugin`, the project documentation (`README.md`, `AGENTS.md`, `openspec/config.yaml`) still describes Notefy as strictly monophonic. Updating the docs ensures users and contributors understand the `Max Voices` setting, the MPM (`1`) vs. Multi-F0 (`2..=8`) modes, and the new CLI/preview flags.

## What Changes

- Update `README.md`:
  - Replace "monophonic" framing in the intro and *Scope & Limitations* with polyphonic support (`Max Voices` `1..=8` in Settings: `1` = low-latency monophonic MPM, `2..=8` = polyphonic multi-F0).
  - Document the polyphonic HUD badges, `gen_test_wav --chord`, `analyze_wav --max-voices`, and `preview` `P` chord-demo shortcut.
  - Refresh `Architecture` summary to mention `multi_f0`, `PitchFrame` over `rtrb`, and `docs/preview.png` if regenerated.
- Update `AGENTS.md` and `openspec/config.yaml` context summary to reflect polyphonic support (`max_voices: 1..=8`) while keeping guitar tab / fretboard mapping explicitly out of scope.

## Dependencies & Ownership

- **Depends on:** `p4-plugin-integration` (all code & CLI flags must be landed before documenting them).
- **Owned files:**
  - `README.md`
  - `AGENTS.md`
  - `openspec/config.yaml`
  - `docs/preview.png` (optional refresh from `preview -- --screenshot`)
- **Out of scope:**
  - Any Rust source code changes.
  - Guitar tab / fretboard mapping.

## Capabilities

### New Capabilities
- None (`skip_specs: true` — documentation-only change).

### Modified Capabilities
- None.

## Impact

- Documentation only; zero runtime or compile-time behavior changes.
