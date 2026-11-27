# Notefy — Frozen Contracts (read this before touching any code)

This file is the **single source of truth** for everything the parallel agents (`p1a`, `p1b`, `p1c`) must agree on without talking to each other: toolchain, dependency pins, conventions, type definitions, function signatures, threading model, and default values.

- `p0-bootstrap-and-contracts` implements this file **literally** (types, signatures, stubs).
- If code and this file disagree, **this file wins**. If this file is wrong or incomplete, stop and follow the *Contract Bump Protocol* at the bottom — do not silently diverge.
- Every `proposal.md` links here. Every agent must read: `openspec/PLAN.md` → this file → its own change (`proposal.md`, `design.md`, `specs/`, `tasks.md`).

---

## 1. Toolchain, platform and dependency pins

| Item | Decision | Why |
| :--- | :--- | :--- |
| Rust toolchain | `rust-toolchain.toml` pins **stable ≥ 1.85** (p0 picks the exact version and records it). The machine currently has **rustc 1.74, which is too old** (`nih_plug` needs ≥ 1.80, `egui 0.31` needs ≥ 1.81). | p0 task 0.1 must run `rustup toolchain install` first. |
| `nih_plug`, `nih_plug_egui`, `nih_plug_xtask` | **Git dependencies, all at the same pinned `rev`** of `https://github.com/robbert-vdh/nih-plug.git`. Starting point: `de421011f41a6d10fc8c7a6084e4f4dee0143683` (master on 2026-09-03). p0 may bump the rev if it does not build and must record the final rev here. | `nih_plug` is **not published on crates.io**. The `nih_plug_egui 0.1.2` / `nih_plug_core` crates on crates.io come from an unrelated Codeberg fork. **Never use them.** |
| `egui` | **0.31.x** — whatever `nih_plug_egui` re-exports (`nih_plug_egui::egui`, from `egui-baseview` which pins `egui = "0.31"`). `notefy-ui` uses `egui = { version = "0.31", default-features = false }`. | Newer egui (0.37 is current on crates.io) would cause two egui versions and a type mismatch in p2. |
| `eframe` (preview example only) | **0.31.x**, dev-dependency of `notefy-ui` | Must match egui 0.31. |
| `realfft` | `3.x` (dependency of `notefy-dsp`) | FFT-based NSDF for pitch detection (see p1a). |
| `rtrb` | `0.3`/`0.4` (dependency of `notefy-plugin`) | Lock-free SPSC ring buffer. |
| `hound` | `3.5` (dev-dependency of `notefy-dsp`) | WAV I/O for the CLI + test fixtures. |
| `assert_no_alloc` | `1.1` (dev-dependency of `notefy-dsp`) | Proves zero allocations in `push_samples`. |
| `parking_lot` | `0.12` (dependency of `notefy-plugin`) | `Mutex`, matches nih_plug_egui. |
| License | **GPL-3.0-or-later** for the whole workspace (`license` in `[workspace.package]`, plus a root `LICENSE` file). | `nih_export_vst3!()` pulls in GPLv3 `vst3-sys` bindings. Decided by the user. |

**All dependencies of all crates are declared in p0** (in `[workspace.dependencies]` and each crate's `Cargo.toml`) and `Cargo.lock` is committed by p0. Phase 1 agents (`p1a`/`p1b`/`p1c`) **must not edit any `Cargo.toml` or `Cargo.lock`** — this removes the biggest merge-conflict hotspot. If an agent truly needs a new dependency, it uses the Contract Bump Protocol.

**p0 verification record (2026-11-26):** bootstrapped on Windows 10 x86_64-msvc with **rustc/cargo 1.100.0** (VS 2017 Build Tools, Windows SDK 10.0.17763). `nih_plug*` stayed at rev **`de421011f41a6d10fc8c7a6084e4f4dee0143683`** and built cleanly. Linux is CI-only (not a dev priority); its package list below is scripted in `scripts/linux-deps.sh` for the optional Linux CI job (`p3b`) and was not exercised on the Windows bootstrap machine.

**Sanity checks p0 must pass** (also run in CI via `scripts/check-isolation.sh`):
- `cargo tree -p notefy-dsp` contains **no** `nih_plug`, `egui`, `baseview`.
- `cargo tree -p notefy-ui` contains **no** `nih_plug`.
- `cargo tree -d` shows **exactly one** `egui` version.

**Linux (CI-only) system packages** (needed by baseview/OpenGL/standalone on the optional Linux CI job; p0 documented the exact list): `build-essential pkg-config libasound2-dev libjack-dev libgl1-mesa-dev libx11-xcb-dev libxcb1-dev libxcb-icccm4-dev libxcb-dri2-0-dev libxcb-randr0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev libxcursor-dev python3`.

**Bundler setup** (p0, all mandatory — without them `cargo xtask bundle` fails or names the bundle wrong):
- `.cargo/config.toml`: `[alias] xtask = "run --package xtask --release --"`
- `bundler.toml` at the repo root: `[notefy-plugin]` / `name = "Notefy"` (this is what makes the output `Notefy.vst3` instead of `notefy-plugin.vst3`).
- `crates/notefy-plugin/Cargo.toml`: `[lib] crate-type = ["cdylib", "lib"]` (cdylib for the bundles, lib so `main.rs` can link it), `nih_plug` with `features = ["assert_process_allocs", "standalone"]`.
- Root `[profile.release]`: `lto = "thin"`, `strip = "symbols"`, `codegen-units = 1`.

---

## 2. Repository layout (exact paths)

```
Cargo.toml  Cargo.lock  rust-toolchain.toml  bundler.toml  LICENSE  .gitignore
.cargo/config.toml
scripts/check-isolation.sh
xtask/{Cargo.toml, src/main.rs}
crates/notefy-dsp/            # NO nih_plug, NO egui. Pure Rust, std only (+ realfft).
  src/{lib.rs, types.rs, pitch.rs, note.rs, tracker.rs, history.rs}
  examples/{analyze_wav.rs, gen_test_wav.rs}
  tests/                      # integration tests (p1a: no_alloc.rs, p2: pipeline.rs)
crates/notefy-ui/             # NO nih_plug. egui 0.31 + notefy-dsp.
  src/{lib.rs, theme.rs, hud.rs, timeline.rs}
  examples/preview.rs
crates/notefy-plugin/         # nih_plug + nih_plug_egui + notefy-dsp + notefy-ui
  src/{lib.rs, main.rs, params.rs, editor.rs (p2), pipeline.rs (p2), settings.rs (p3a)}
```

`crates/notefy-dsp/src/lib.rs` already contains `pub mod types; pub mod pitch; pub mod note; pub mod tracker; pub mod history;` (p0) and re-exports `pub use types::*;`. Phase-1 agents only fill in their own module files — nobody edits `lib.rs`.

---

## 3. Conventions (the things agents otherwise get subtly wrong)

| Topic | Convention |
| :--- | :--- |
| MIDI / octave naming | MIDI 69 = **A4** = `a4_hz` (default 440). `octave = midi / 12 - 1` (so MIDI 60 = **C4**, MIDI 21 = **A0**, MIDI 40 = **E2**). Supported display range MIDI **21..=108** (A0..C8); `freq_to_note` itself accepts 0..=127. |
| Cents | `cents = (midi_float - round(midi_float)) * 100`, always in `[-50.0, +50.0]`. Positive = sharp. `midi_float = 69 + 12*log2(f / a4_hz)`. |
| Note name | `NoteInfo.name` is the **pitch class only** (`"C#"`, `"Db"`, `"A"`), a `&'static str` from two static tables. `midi_to_label` returns name + octave (`"C#4"`). |
| Time | DSP time is **samples** (`u64`). Seconds are `f64` = `samples as f64 / sample_rate as f64`. All times start at 0 at `prepare()`/`reset()` of the detector. |
| `PitchEstimate.timestamp_samples` | Sample index of the **end** of the analysis window (= number of samples pushed so far at the moment of emission). Monotonic and hop-aligned. Reported notes therefore appear on screen up to ~`window/2` late; this is accepted for a visual analyzer. |
| dB | `rms_db` = `20*log10(rms)` of the analysed window in dBFS, clamped to `[-120.0, 0.0]` (silence = `-120.0`, never `-inf`/NaN). |
| Unvoiced frames | `is_voiced = false`, `frequency_hz = 0.0`, `confidence = 0.0`. A frame is voiced iff `rms_db >= noise_gate_db` **and** the detector found a pitch candidate with clarity ≥ 0.3. The tracker applies its own, stricter `min_confidence` on top. |
| Stereo → mono | `(L + R) * 0.5`, computed in fixed-size chunks on the stack (no allocation). If `left.len() != right.len()` use the shorter. |
| Empty slices | `push_*` with `&[]` is a valid no-op (FL Studio can send 0-length blocks). |
| Float hygiene | Never emit NaN/inf in any public struct. `UI` must also survive NaN/inf and `end_sec < start_sec` without panicking. |
| Supported pitch range | **Required A0 (27.5 Hz) … C7 (2093 Hz)**, accuracy ±5 cents on clean tones. Stretch: up to C8 (4186 Hz) with correct semitone. Target material: **monophonic** melodies (piano, guitar, voice, bass). Chords/polyphony are out of scope: they should simply come out as low-confidence/unvoiced. |

---

## 4. Shared data types — `crates/notefy-dsp/src/types.rs` (exact)

```rust
/// One pitch-analysis frame, emitted every hop. `Copy`, 24 bytes → cheap to send through rtrb.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PitchEstimate {
    pub frequency_hz: f32,      // 0.0 when !is_voiced
    pub confidence: f32,        // 0.0..=1.0 (MPM clarity)
    pub rms_db: f32,            // dBFS, [-120, 0]
    pub is_voiced: bool,
    pub timestamp_samples: u64, // end of analysis window, see conventions
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AccidentalStyle { #[default] Sharps, Flats }

/// Quantized note + deviation. `Copy`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoteInfo {
    pub midi: u8,
    pub name: &'static str, // pitch class only: "C#" / "Db" / "A"
    pub octave: i8,
    pub cents: f32,         // [-50, +50]
}

/// A (possibly still running) note on the timeline. `Copy`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoteEvent {
    pub id: u64,        // unique, strictly increasing per tracker (never reused, survives clear)
    pub midi: u8,
    pub start_sec: f64, // timestamp of the FIRST frame of the note (backdated, see p1b)
    pub end_sec: f64,   // timestamp of the LAST voiced frame so far; == now for the active note
    pub avg_cents: f32, // mean cents deviation over the note
    pub confidence: f32,// mean confidence over the note
    pub is_active: bool,// true while the note is still sounding
}

// ---- Pure helpers implemented by p0 in types.rs (so p1c does not depend on p1b) ----
pub fn midi_octave(midi: u8) -> i8;                                     // midi/12 - 1
pub fn midi_to_name(midi: u8, style: AccidentalStyle) -> &'static str;  // "C#" or "Db"
pub fn midi_to_label(midi: u8, style: AccidentalStyle) -> String;       // "C#4" (allocates; UI thread only)
pub fn midi_to_hz(midi: f32, a4_hz: f32) -> f32;                        // a4_hz * 2^((midi-69)/12)
```

`p1b`'s `note.rs` does `pub use crate::types::{midi_octave, midi_to_name, midi_to_label, midi_to_hz};` and adds `freq_to_note` + `hz_to_midi`.

---

## 5. Function signatures (frozen; p0 creates compiling stubs with these exact signatures)

### 5.1 `notefy-dsp::pitch` (owner p1a)
```rust
pub struct PitchDetector { /* private */ }
impl PitchDetector {
    pub fn new() -> Self;                                   // may allocate (not on audio thread)
    pub fn prepare(&mut self, sample_rate: f32);            // allocates ALL buffers/FFT plans; implies reset()
    pub fn reset(&mut self);                                // zero state, timestamp := 0, NO allocation
    pub fn set_noise_gate_db(&mut self, db: f32);           // default -50.0, clamp to [-100, -10]
    pub fn push_samples(&mut self, mono: &[f32], on_estimate: impl FnMut(PitchEstimate));
    pub fn push_stereo(&mut self, left: &[f32], right: &[f32], on_estimate: impl FnMut(PitchEstimate));
    pub fn samples_processed(&self) -> u64;
}
impl Default for PitchDetector { /* = new() */ }
```
`push_*` may call `on_estimate` zero or more times (once per hop boundary crossed). **No heap allocation, no locks, no I/O, no panics** inside `push_*` once `prepare()` ran. Calling `push_*` before `prepare()` is a no-op.

### 5.2 `notefy-dsp::note` (owner p1b)
```rust
pub fn hz_to_midi(freq_hz: f32, a4_hz: f32) -> f32;   // NaN-free: returns f32::NAN only if input <= 0 / non-finite — callers use freq_to_note
pub fn freq_to_note(freq_hz: f32, a4_hz: f32, style: AccidentalStyle) -> Option<NoteInfo>;
// None if freq_hz <= 0, non-finite, a4_hz <= 0, or the rounded MIDI number is outside 0..=127.
pub use crate::types::{midi_octave, midi_to_name, midi_to_label, midi_to_hz};
```

### 5.3 `notefy-dsp::tracker` (owner p1b)
```rust
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackerConfig {
    pub min_confidence: f32,        // 0.6   frames below this count as "unvoiced"
    pub min_note_duration_ms: f32,  // 40.0  onset confirmation time
    pub release_hang_ms: f32,       // 60.0  silence needed to close a note
    pub hysteresis_cents: f32,      // 15.0  extra deviation (beyond ±50) tolerated before switching notes
    pub a4_hz: f32,                 // 440.0
    pub accidental_style: AccidentalStyle, // Sharps
}
impl Default for TrackerConfig { /* values above */ }

pub struct NoteTracker { /* private */ }
impl NoteTracker {
    pub fn new(sample_rate: f32, config: TrackerConfig) -> Self;
    pub fn set_config(&mut self, config: TrackerConfig);   // takes effect on the next frame; never splits the active note
    pub fn set_sample_rate(&mut self, sample_rate: f32);   // also performs reset()
    /// Feed ONE frame. Creates / updates / closes events inside `history`.
    pub fn process(&mut self, est: &PitchEstimate, history: &mut NoteHistory);
    /// Close the active note now (used when the audio stream stalls). Idempotent.
    pub fn finish(&mut self, history: &mut NoteHistory);
    /// Forget all tracking state (not the history). The id counter keeps counting.
    pub fn reset(&mut self);
    /// Stabilized note currently sounding (live cents from the latest frame), None if idle.
    pub fn active_note(&self) -> Option<NoteInfo>;
    /// Timestamp (seconds) of the most recently processed frame, 0.0 before the first.
    pub fn now_sec(&self) -> f64;
}
```

### 5.4 `notefy-dsp::history` (owner p1b)
```rust
pub struct NoteHistory { /* VecDeque<NoteEvent> inside */ }
impl NoteHistory {
    pub fn new(max_events: usize /* 512 */, max_age_sec: f64 /* 60.0 */) -> Self;
    pub fn begin_event(&mut self, ev: NoteEvent);                       // ev.is_active must be true; at most 1 active
    pub fn update_active(&mut self, end_sec: f64, avg_cents: f32, confidence: f32) -> bool; // false if none active
    pub fn close_active(&mut self, end_sec: f64);                       // sets is_active=false, end_sec
    pub fn prune(&mut self, now_sec: f64);                              // drop completed events with end_sec < now-max_age; FIFO cap
    pub fn clear(&mut self);                                            // drops COMPLETED events only; keeps the active one
    pub fn reset(&mut self);                                            // drops everything incl. active
    pub fn events(&mut self) -> &[NoteEvent];                           // chronological, contiguous (make_contiguous)
    pub fn len(&self) -> usize;  pub fn is_empty(&self) -> bool;  pub fn active(&self) -> Option<&NoteEvent>;
}
```
Eviction never removes the active event. The active event, when present, is always the **last** element of `events()`.

### 5.5 `notefy-ui` (owner p1c; `lib.rs` signatures created by p0)
```rust
pub struct VisualizerSnapshot<'a> {
    pub current_pitch: Option<PitchEstimate>, // latest frame, Some only if is_voiced
    pub active_note: Option<NoteInfo>,
    pub events: &'a [NoteEvent],              // chronological; includes the active event as last element
    pub now_sec: f64,                         // audio time of the playhead (right edge of the timeline)
    pub sample_rate: f32,
    pub accidental_style: AccidentalStyle,    // labels use this
    pub window_sec: f32,                      // visible time span, default 10.0 (p3a makes it a parameter)
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct UiActions { pub clear_history: bool, pub toggle_accidental_style: bool }

pub struct NotefyUi { /* owns NotefyViewState: freeze flag + frozen_now, vertical scroll override, smoothed view range */ }
impl NotefyUi {
    pub fn new() -> Self;
    pub fn show(&mut self, ui: &mut egui::Ui, snapshot: &VisualizerSnapshot<'_>) -> UiActions;
    pub fn is_frozen(&self) -> bool;
}
impl Default for NotefyUi { /* = new() */ }
pub fn apply_theme(ctx: &egui::Context);   // dark theme; called once from the plugin `build` closure and from preview.rs
```
**Freeze is purely UI-local** (it never appears in `UiActions`): while frozen, `show()` renders with `frozen_now_sec` instead of `snapshot.now_sec`; events keep accumulating underneath; un-freezing jumps back to live. `clear_history` and `toggle_accidental_style` are requests the *host of the UI* (plugin / preview) must apply.

### 5.6 `notefy-plugin` glue (owners p2, p3a)
See `p2-plugin-integration/design.md` (message flow) and `p3a-host-parameters/design.md` (parameter table). Fixed here:
- `NotefyPlugin::VST3_CLASS_ID = *b"NotefyNotePlugin"` (exactly 16 bytes ✔), `CLAP_ID = "dev.notefy.notefy"`, `VST3_SUBCATEGORIES = [Vst3SubCategory::Fx, Vst3SubCategory::Analyzer]`, `CLAP_FEATURES = [ClapFeature::AudioEffect, ClapFeature::Analyzer]`, `AUDIO_IO_LAYOUTS = [stereo 2→2, mono 1→1]`, no MIDI, no sidechain, **latency 0**.
- Default editor size 900×520 logical px, min 480×300.
- Notefy is an **effect** (insert it on a mixer track in FL Studio, not on a channel-rack generator slot).
- `pipeline.rs` public surface (p2; frozen for p3a — additive only):
  ```rust
  pub const RING_CAPACITY: usize = 256;
  impl AudioShared {
      pub fn new(initial_sample_rate: f32) -> Self;
      pub fn sample_rate(&self) -> f32;
      pub fn set_sample_rate(&self, sample_rate: f32);
      pub fn bump_epoch(&self);
      pub fn epoch(&self) -> u32;
      pub fn record_drop(&self);
      pub fn dropped_frames(&self) -> u32;
  }
  impl UiPipeline {
      pub fn new(consumer: rtrb::Consumer<PitchEstimate>, shared: &AudioShared) -> Self;
      pub fn mark_opened(&mut self);                 // called from every Editor::spawn() build closure
      pub fn pump(&mut self, shared: &AudioShared);  // epoch/reopen reset, drain, prune, 250 ms stall
      pub fn snapshot(&mut self) -> VisualizerSnapshot<'_>;
      pub fn apply_actions(&mut self, actions: UiActions);
      pub fn config(&self) -> TrackerConfig;         // p3a reads this each UI frame
      pub fn set_config(&mut self, config: TrackerConfig);
      pub fn window_sec(&self) -> f32;               // default 10.0
      pub fn set_window_sec(&mut self, sec: f32);    // clamped 2.0..=30.0
  }
  ```
  `set_config` forwards to `NoteTracker::set_config` and must not split the active note. `p3a` replaces the const `window_sec` default with the parameter value; it must not change these signatures.

---

## 6. Threading model (non-negotiable)

```
audio thread (process())                                   editor/UI thread (egui update ~60 fps)
────────────────────────                                   ─────────────────────────────────────
PitchDetector::push_*  ──► rtrb::Producer<PitchEstimate>  ──►  Consumer (behind parking_lot::Mutex, UI-only)
                           (capacity 256, push() Err ⇒ drop)       drain ─► NoteTracker::process ─► NoteHistory
Arc<AtomicU32> sample_rate_bits  (written in initialize())  ──►  read each frame
Arc<AtomicU32> reset_epoch       (bumped in reset()/initialize()) ─► UI: on change ⇒ discard ring, tracker.reset(), history.reset()
                                                                   VisualizerSnapshot ─► NotefyUi::show ─► UiActions
```
- The audio thread **never** allocates, locks, logs, or does I/O. `nih_plug`'s `assert_process_allocs` feature enforces this in debug builds.
- `NoteTracker` and `NoteHistory` live **only** on the UI thread.
- `rtrb::Consumer` is `Send` but **not `Sync`**; `nih_plug_egui::create_egui_editor` requires the user state to be `Send + Sync`, so wrap the consumer (and tracker/history) in a `parking_lot::Mutex` that only the UI thread locks.
- The channel is created in `NotefyPlugin::default()` (`consumer: Option<rtrb::Consumer<PitchEstimate>>` taken via `self.consumer.take()` in `Plugin::editor(&mut self, ...)`, which `nih-plug` queries once at startup).
- When the editor is closed (`EguiState::is_open() == false`), the audio thread **skips pitch detection** (saves CPU in projects with many instances) and tracks `was_editor_open: bool` so on `false → true` reopen it resets the detector and bumps `reset_epoch`. Additionally, the editor `build` closure (run on every `Editor::spawn()`) marks `just_opened = true` on `UiPipeline` so the first `update` frame discards any stale ring items and resets tracker + history (note: `update` never runs while the window is closed, so do **not** try to detect reopen by polling `is_open()` inside `update`).
- If no estimate arrived for > 250 ms of wall-clock time (FL Studio "smart disable" stops `process()` on silent effects), the UI calls `tracker.finish()` so no note stays "active" forever.
- `Plugin::process` delegates to `process_buffer(&mut Buffer)` (p2-fixes seam); it reads `editor_state.is_open()` and calls `process_channels`. `nih_plug`'s `assert_process_allocs` wraps only the host-facing entry point, not unit-test calls, so the in-crate real-time test must wrap the seam in `assert_no_alloc` explicitly — using the **same git source** `nih_plug` pins (`feature/nested-permit-forbid`), never the crates.io copy used by `notefy-dsp`.

---

## 7. Defaults and ranges (single table; p3a turns the tunable ones into parameters)

| Name | Default | Range | Used by |
| :--- | :--- | :--- | :--- |
| `noise_gate_db` | −50.0 dBFS | −80 … −20 | detector (audio thread) |
| `min_confidence` | 0.6 | 0.30 … 0.95 | tracker |
| `a4_hz` | 440.0 | 415.0 … 466.0 (step 0.1) | tracker |
| `min_note_ms` | 40 | 10 … 200 | tracker |
| `release_hang_ms` | 60 (not a param in v1) | — | tracker |
| `hysteresis_cents` | 15 (not a param in v1) | — | tracker |
| `timeline_window_sec` | 10.0 | 2 … 30 | UI |
| `accidental_style` | Sharps | Sharps / Flats | tracker + UI |
| Pitch hop | 256 samples @ 44.1/48 kHz (≈5.3 ms), scaled by `sample_rate/48000` and rounded for other rates | | detector |
| Short-window accept cutoff | 75 Hz (p2 lowered it from p1a's 110 Hz; below it the long window is used) | — (internal constant) | detector |
| History | 512 events / 60 s | | history |
| Ring buffer | 256 `PitchEstimate`s (≈1.4 s) | | plugin |

---

## 8. Contract Bump Protocol

Contracts change rarely and only like this:
1. The agent that finds the gap **stops** and writes a short note in its change folder (`CONTRACT_REQUEST.md`: what is missing, proposed exact change, why).
2. The owner of the current integration step (human or p2 agent) edits **this file and `types.rs`** in one small commit tagged `contract-bump-N`, and tells every active branch to rebase.
3. Additive changes (new fields with `Default`, new pure helpers) are preferred over changing existing signatures.

Until a bump lands, an agent works around the gap inside **its own files only** (e.g. a private helper in `timeline.rs`) and lists the workaround in its final report so `p2` can clean it up.
