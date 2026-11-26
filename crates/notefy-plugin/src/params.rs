//! Host parameters. p3a extends this struct; keep `editor_state` persisted.

use nih_plug::prelude::*;
use nih_plug_egui::EguiState;
use std::sync::Arc;

#[derive(Params)]
pub struct NotefyParams {
    /// The editor state, saved with the plugin state so the window size survives reloads.
    #[persist = "editor-state"]
    pub editor_state: Arc<EguiState>,
}

impl Default for NotefyParams {
    fn default() -> Self {
        Self {
            editor_state: EguiState::from_size(900, 520),
        }
    }
}
