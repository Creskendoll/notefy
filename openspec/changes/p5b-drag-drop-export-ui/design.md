# Design: P5B — Drag-and-Drop Overlay & Export/Open UI Controls

## Type Additions (`crates/notefy-ui/src/lib.rs`)
```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DroppedAudio {
    pub name: String,
    pub path: Option<std::path::PathBuf>,
    pub bytes: Option<std::sync::Arc<[u8]>>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UiActions {
    pub clear_history: bool,
    pub toggle_accidental_style: bool,
    pub export_midi: bool,
    pub open_audio: bool,
    pub dropped_audio: Option<DroppedAudio>,
}
```
- `UiActions` drops `Copy` (keeps `Clone`, `Default`, `Debug`, `PartialEq`, `Eq`).

## Drag-and-Drop Handling (`crates/notefy-ui/src/lib.rs` / `timeline.rs`)
- Read `ui.ctx().input(|i| (!i.raw.hovered_files.is_empty(), i.raw.dropped_files.first().cloned()))`.
- If `hovered`, paint a centered semi-transparent rounded rect over the timeline with `"Drop audio clip to analyze"` text.
- If `Some(file)` dropped, construct `DroppedAudio` from `file.path`, `file.bytes`, and `file.name` (falling back to path filename or `"dropped_audio"`).

## HUD Layout (`crates/notefy-ui/src/hud.rs`)
- Add `Open` and `MIDI` compact buttons next to `Freeze` / `Clear` / `#`/`b` (widening `right_w` slightly, e.g. `clamp(190.0, 265.0)`, while still fitting cleanly at the `480 px` minimum window width).
- `MIDI` button uses `ui.add_enabled(!snapshot.events.is_empty(), ...)`.
