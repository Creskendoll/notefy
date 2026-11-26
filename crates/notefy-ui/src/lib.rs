//! egui visualizer widgets for Notefy.
//!
//! This crate must not depend on `nih_plug` (see `openspec/CONTRACTS.md` §1).

use notefy_dsp::{AccidentalStyle, NoteEvent, NoteInfo, PitchEstimate};

pub mod hud;
pub mod theme;
pub mod timeline;

/// Everything the visualizer needs for one frame.
pub struct VisualizerSnapshot<'a> {
    /// Latest frame, `Some` only if `is_voiced`.
    pub current_pitch: Option<PitchEstimate>,
    pub active_note: Option<NoteInfo>,
    /// Chronological; includes the active event as the last element.
    pub events: &'a [NoteEvent],
    /// Audio time of the playhead (right edge of the timeline).
    pub now_sec: f64,
    pub sample_rate: f32,
    /// Labels use this.
    pub accidental_style: AccidentalStyle,
    /// Visible time span; p3a turns this into a parameter.
    pub window_sec: f32,
}

/// Requests the host of the UI (plugin / preview) must apply.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct UiActions {
    pub clear_history: bool,
    pub toggle_accidental_style: bool,
}

/// UI-local view state. Freeze never leaves this struct.
pub struct NotefyUi {
    frozen: bool,
    /// Read by the p1c timeline implementation.
    #[allow(dead_code)]
    frozen_now_sec: f64,
}

impl NotefyUi {
    pub fn new() -> Self {
        Self {
            frozen: false,
            frozen_now_sec: 0.0,
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, snapshot: &VisualizerSnapshot<'_>) -> UiActions {
        // OWNER: p1c — replace this placeholder with the HUD + timeline.
        let _ = snapshot;
        ui.centered_and_justified(|ui| {
            ui.label(
                egui::RichText::new("Notefy v0.1 — Ready")
                    .size(20.0)
                    .strong(),
            );
        });

        UiActions::default()
    }

    pub fn is_frozen(&self) -> bool {
        self.frozen
    }
}

impl Default for NotefyUi {
    fn default() -> Self {
        Self::new()
    }
}

/// Dark theme; called once from the plugin `build` closure and from `preview.rs`.
pub fn apply_theme(ctx: &egui::Context) {
    ctx.set_visuals(egui::Visuals::dark());
}
