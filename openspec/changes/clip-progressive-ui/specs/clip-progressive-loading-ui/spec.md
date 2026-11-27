# Spec: clip-progressive-loading-ui

## ADDED Requirements

### Requirement: Top-bar loading indicator during audio clip processing
When `VisualizerSnapshot.loading` is `Some(LoadingProgress { label, progress })`, `notefy-ui` MUST render a compact loading indicator on the right side of the `24.0` px top menu bar showing an animated spinner, the clip label, and—when `progress` is `Some(p)`—a percentage (`0%..=100%`) plus a determinate progress bar (`width >= 48.0` px, `height >= 4.0` px) clamped to `[0.0, 1.0]`. When `loading` is `None`, no loading indicator is painted.

#### Scenario: Determinate loading progress renders bar inside top menu bar
- **WHEN** `NotefyUi::show` renders at `900×520` with `loading: Some(LoadingProgress { label: "piano.wav".into(), progress: Some(0.5) })`
- **THEN** the loading progress bar rect is strictly contained inside the `24.0` px top menu bar (`width >= 48.0` px) and its fill width is within `1.0` px of `50%` of the bar width.

#### Scenario: Hostile progress values (NaN, negative, > 1.0) clamp cleanly without panic
- **WHEN** `progress` is `Some(f32::NAN)`, `Some(-0.5)`, or `Some(2.5)`
- **THEN** rendering does not panic and the progress fill clamps to `[0.0, bar_width]`.

#### Scenario: Indeterminate decoding state (`progress: None`) shows spinner without determinate fill
- **WHEN** `loading` is `Some(LoadingProgress { label: "song.mp3".into(), progress: None })`
- **THEN** the spinner and label render without panic and no determinate progress bar fill is drawn.

### Requirement: Progressive note drawing and non-blocking clip loading in `UiPipeline` and `editor.rs`
Opening or dropping an audio file MUST spawn a background `ClipAnalysisJob` rather than blocking `editor::update`. As `ClipJobUpdate::Progress` messages arrive, `UiPipeline` MUST replace its displayed `history` with the partial `events` so notes appear gradually in the timeline, drain and ignore live audio ring frames while loading, and upon `ClipJobUpdate::Finished(analyzed)` attach `analyzed.clip` for auditioning, set `playhead_sec = 0.0`, and clear `loading` to `None`.

#### Scenario: Progressive updates populate snapshot events incrementally before completion
- **WHEN** `pipeline.begin_clip_load("test.wav".into())` is called, followed by `pipeline.apply_clip_progress(0.25, vec![ev1], 0.5)` and `pipeline.apply_clip_progress(0.75, vec![ev1, ev2], 1.5)`
- **THEN** after the first update `snapshot.events.len() == 1`, `snapshot.loading.as_ref().unwrap().progress == Some(0.25)`, and `snapshot.now_sec == 0.5`
- **AND** after the second update `snapshot.events.len() == 2`, `snapshot.loading.as_ref().unwrap().progress == Some(0.75)`, and `snapshot.now_sec == 1.5`
- **AND** after `pipeline.finish_clip_load(analyzed)`, `snapshot.loading.is_none()`, `snapshot.now_sec == 0.0`, and `pipeline.loaded_clip().is_some()`.

#### Scenario: Live frames are ignored while a clip is loading
- **WHEN** `pipeline.begin_clip_load("test.wav".into())` is active and live `PitchFrame`s are pushed into the ring buffer and `pipeline.pump` runs
- **THEN** live frames are drained without appending notes to the loading clip's board.

#### Scenario: Clear or opening a second file cancels the in-flight job
- **WHEN** a `ClipAnalysisJob` is in flight and the user clicks `Clear` (or drops a second audio file)
- **THEN** the previous job is cancelled (`cancel()` / dropped), `loading` resets (or restarts for the new file), and stale updates from the cancelled job never overwrite the board.
