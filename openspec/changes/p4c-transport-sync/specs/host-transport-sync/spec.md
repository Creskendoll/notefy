# Spec Delta: host-transport-sync

## Purpose

Synchronizes Notefy's capture and freeze state with the DAW host's Play/Pause transport when enabled, while ensuring the plugin retains all captured notes permanently on the board.

## ADDED Requirements

### Requirement: Plugin retains notes permanently without time pruning
`UiPipeline` SHALL retain all captured notes without 60-second expiration or 512-event eviction until explicitly cleared or reset.

#### Scenario: Notes captured over more than 60 seconds remain in plugin snapshot
- **WHEN** `UiPipeline` processes pitch estimates spanning `0.0 s` to `180.0 s`
- **THEN** `pipeline.snapshot().events` SHALL still include the earliest note from `0.0 s`

### Requirement: Optional Sync to Host transport parameter
`NotefyParams` SHALL include a persisted `sync_transport` boolean parameter (`#[id = "sync_transport"]`, default `false`) toggleable from the plugin UI.

#### Scenario: Parameter persists and defaults to false
- **WHEN** `NotefyParams::default()` is constructed
- **THEN** `sync_transport.value()` SHALL be `false`

### Requirement: Host Play/Pause controls Notefy capture and freeze when synced
When `sync_transport` is `true`, Notefy SHALL pause pitch capture and freeze the timeline when host transport `playing` is `false`, and resume/unfreeze when `playing` becomes `true`.

#### Scenario: Pausing host transport freezes Notefy without clearing notes
- **WHEN** `sync_transport` is `true` and host `transport.playing` transitions from `true` to `false`
- **THEN** `AudioShared::host_playing()` SHALL become `false`, audio-thread pitch emission SHALL pause, `NotefyUi::is_frozen()` SHALL become `true`, and all previously captured notes SHALL remain visible

#### Scenario: Resuming host transport unfreezes Notefy
- **WHEN** `sync_transport` is `true` and host `transport.playing` transitions from `false` to `true`
- **THEN** `AudioShared::host_playing()` SHALL become `true` and `NotefyUi::is_frozen()` SHALL become `false`

#### Scenario: Sync disabled allows free-running capture
- **WHEN** `sync_transport` is `false` and host `transport.playing` is `false`
- **THEN** pitch detection SHALL continue running normally and manual Freeze SHALL remain under user control
