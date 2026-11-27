# Spec Delta: note-audition-integration

## Purpose

Connects timeline note-click events to the lock-free `AuditionPlayer` and audio output so clicking any note in Notefy plays back its audio immediately.

## ADDED Requirements

### Requirement: Clicking a note in the plugin editor triggers audio playback
When `NotefyUi::show()` returns `audition_note: Some(ev)`, the plugin editor SHALL trigger `AuditionPlayer` and stream samples into the audio output ring buffer across subsequent frames.

#### Scenario: Clicking a clip note plays the loaded clip slice
- **WHEN** a `LoadedClip` is active in `UiPipeline` and `UiActions::audition_note` is `Some(ev)`
- **THEN** `AuditionPlayer` SHALL stream samples sliced from `LoadedClip` into `audition_tx` and `NotefyPlugin::process_channels()` SHALL output non-zero audio

#### Scenario: Clicking a live note plays synthesized pitch
- **WHEN** `UiPipeline::loaded_clip()` is `None` and `UiActions::audition_note` is `Some(ev)`
- **THEN** `AuditionPlayer` SHALL stream synthesized samples at `ev.midi` + `ev.avg_cents` into `audition_tx`
