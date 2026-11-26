# Design: P3A — Host Parameters & Settings Panel

## Context
Runs in parallel with `p3b-docs-and-packaging` after `p2-plugin-integration`. Standard `nih-plug` `Params` persistence, no FL-Studio-specific hacks.

## Goals / Non-Goals

**Goals:**
- Stable, host-persisted parameters with sensible ranges.
- Uncluttered HUD via a collapsible Settings drawer.
- Zero-allocation audio-thread parameter reads.

**Non-Goals:** documentation & packaging (`p3b`), `notefy-ui` changes.

## Decisions

### Parameter table (IDs are **forever**: hosts save them in projects — never rename after release)
| Rust field | `#[id = "…"]` | Display name | Type / range | Default | Unit / formatting | Read by |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `noise_gate_db` | `noise_gate` | Noise Gate | `FloatParam`, `Linear −80.0 … −20.0` | −50.0 | ` dB`, 1 decimal | audio thread: `detector.set_noise_gate_db(params.noise_gate_db.value())` once per `process()` |
| `min_confidence` | `min_confidence` | Min Confidence | `FloatParam`, `Linear 0.30 … 0.95` | 0.60 | 2 decimals | UI thread → `TrackerConfig.min_confidence` |
| `a4_hz` | `a4_hz` | A4 Reference | `FloatParam`, `Linear 415.0 … 466.0`, step 0.1 | 440.0 | ` Hz`, 1 decimal | UI thread → `TrackerConfig.a4_hz` |
| `min_note_ms` | `min_note_ms` | Min Note Duration | `FloatParam`, `Linear 10.0 … 200.0`, step 1 | 40.0 | ` ms`, 0 decimals | UI thread → `TrackerConfig.min_note_duration_ms` |
| `timeline_window_sec` | `window_sec` | Timeline Window | `FloatParam`, `Linear 2.0 … 30.0`, step 0.5 | 10.0 | ` s`, 1 decimal | UI thread → `VisualizerSnapshot.window_sec` |
| `accidental_style` | `accidental` | Accidentals | `EnumParam<AccidentalStyleParam>` (`Sharps` "♯" / `Flats` "♭") | Sharps | | UI thread → `TrackerConfig.accidental_style` + snapshot |

- `AccidentalStyleParam` is a **mirror enum in `notefy-plugin`** (`#[derive(Enum, PartialEq, Clone, Copy)]`, variants with `#[name = "…"]`) because `notefy-dsp` cannot depend on `nih_plug`. A `From<AccidentalStyleParam> for AccidentalStyle` (and reverse) converts.
- No parameter smoothers (values only change when the user moves them). `FloatParam::value()` is atomic and safe on the audio thread.
- Unit tests assert IDs, defaults and ranges exactly as in the table so accidental renames fail CI.

### Applying parameters on the UI thread
Every UI frame, `settings::tracker_config(&params) -> TrackerConfig` is compared with `UiPipeline::config`; if different, `tracker.set_config(new)` is called (cheap, no allocation concerns on the UI thread). `release_hang_ms` and `hysteresis_cents` keep their defaults.

### Settings panel (`settings.rs`)
`egui::CollapsingHeader::new("Settings")` (collapsed by default) containing a `ParamSlider::for_param(&params.x, setter)` for each of the six params, rendered in `editor.rs` below `NotefyUi::show` (or in a bottom panel) inside the existing `ResizableWindow`. The HUD's `#`/`b` button (`UiActions.toggle_accidental_style`) is applied with `setter.begin_set_parameter / set_parameter / end_set_parameter` so the host records it as an automatable, undoable change and the project becomes dirty. Whether the Settings panel is open is UI-local and not persisted.

### Persistence
- `#[persist = "editor-state"] editor_state: Arc<EguiState>` already exists from p0 (window size).
- A unit test round-trips the params through `Params::serialize_fields()` / `deserialize_fields()` and the parameter values via the `ParamPtr` APIs, asserting size and values survive.
- `reset()` (p2) is unchanged; `initialize()` additionally re-applies `noise_gate_db` to the freshly prepared detector (**important**: `prepare()` resets the gate to −50 dB, so set it right after `prepare()`).

## Risks / Trade-offs
- **Hosts fire parameter changes from the UI thread and the audio thread**; reading with `.value()` is lock-free, but never call `ParamSetter` from `process()`.
- **FL Studio project save/restore** of `EguiState` size: standard nih-plug mechanism, verification is manual on the user's machine.
- **Changing `a4_hz` mid-note** can legitimately switch the active note via the tracker's normal rules; acceptable.
