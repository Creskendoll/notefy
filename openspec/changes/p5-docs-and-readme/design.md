# Design: p5 — Documentation & README Update

## Target Files & Exact Sections

1. **`README.md`:**
   - **Intro (line 3):** Update to describe real-time monophonic & polyphonic note detection (`1–8` voices).
   - **Features & Controls:** Add bullet for **Max Voices (`1–8`)** in Settings (`1` = monophonic MPM for lowest latency; `2–8` = polyphonic multi-F0 for chords/intervals) and multi-note HUD badges.
   - **Test Material & CLI:** Add `--chord "C4,E4,G4"` example for `gen_test_wav` and `--max-voices 4` example for `analyze_wav`.
   - **UI Preview:** Document `P` key and `--poly` CLI flag to toggle the polyphonic chord demo.
   - **Architecture:** Update `notefy-dsp` description (`MPM + multi-F0 pitch detectors`) and threading summary (`PitchFrame` over `rtrb`).
   - **Scope & Limitations:** Update from "Monophonic only" to note practical polyphonic limits (best on clean harmonic instruments like piano, clean guitar, and synths; percussive transients or heavy distortion may produce ghost notes).
2. **`AGENTS.md` & `openspec/config.yaml`:**
   - Update project purpose/scope line from "monophonic only" to "monophonic (MPM) and polyphonic (multi-F0, up to 8 voices)".
   - Keep all hard invariants and out-of-scope rules (guitar tabs) intact.
