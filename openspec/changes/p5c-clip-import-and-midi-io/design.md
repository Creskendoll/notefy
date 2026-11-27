# Design: P5C — Audio Clip Decoding, Offline Analysis & MIDI Save I/O

## Dependencies (`Cargo.toml`, `crates/notefy-plugin/Cargo.toml`)
- `symphonia = { version = "0.5", default-features = false, features = ["wav", "mp3", "flac", "ogg", "pcm", "vorbis"] }`
- `rfd = "0.15"`
- Declared in `notefy-plugin` only so `notefy-dsp` and `notefy-ui` stay minimal and fast to compile.

## `crates/notefy-plugin/src/clip.rs`
```rust
#[derive(Debug, Clone)]
pub struct LoadedClip {
    pub name: String,
    pub sample_rate: f32,
    pub samples: Vec<f32>, // mono downmix
}

pub struct AnalyzedClip {
    pub clip: LoadedClip,
    pub events: Vec<NoteEvent>,
    pub duration_sec: f64,
}

pub fn decode_audio(name: String, path: Option<&Path>, bytes: Option<&[u8]>) -> Result<LoadedClip, String>;
pub fn analyze_clip(clip: LoadedClip, config: TrackerConfig, noise_gate_db: f32) -> AnalyzedClip;
```
- Uses `symphonia::default::get_probe()` to decode all packets, downmixing multi-channel frames to mono `f32` (`sum / channels`).
- Runs `PitchDetector` (`prepare(sample_rate)`, `set_noise_gate_db`) + `NoteTracker` (`process`, then `finish` at EOF) over `clip.samples` in `1024`-sample chunks into a temporary `NoteHistory::new_permanent()`.

## Pipeline Integration (`crates/notefy-plugin/src/pipeline.rs`)
- `UiPipeline` gains `loaded_clip: Option<LoadedClip>` and `clip_duration_sec: Option<f64>`.
- `pub fn load_analyzed_clip(&mut self, analyzed: AnalyzedClip)`:
  - Calls `self.history.reset()`, `self.tracker.reset()`, drains stale `self.consumer` items.
  - Inserts all `analyzed.events` into `self.history` (ensuring `is_active = false`).
  - Sets `self.loaded_clip = Some(analyzed.clip)` and `self.clip_duration_sec = Some(analyzed.duration_sec)`.
- `snapshot()`: when `clip_duration_sec` is `Some(d)`, `now_sec` reports `d` (or `state.ui.set_frozen(true, d)` is set by `editor.rs`) so the full clip is visible without live silence overwriting it.
- Real-time safety: all decoding/analysis happens on the UI/worker thread, never on `process()`.
