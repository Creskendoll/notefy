//! `nih_plug_egui` editor wiring `UiPipeline` to `NotefyUi`.

use crate::pipeline::{AudioShared, UiPipeline};
use nih_plug::prelude::Editor;
use nih_plug_egui::egui::Vec2;
use nih_plug_egui::{create_egui_editor, resizable_window::ResizableWindow, EguiState};
use notefy_dsp::PitchEstimate;
use notefy_ui::NotefyUi;
use parking_lot::Mutex;
use std::sync::Arc;

struct EditorUserState {
    ui: NotefyUi,
    pipeline: Mutex<UiPipeline>,
    shared: Arc<AudioShared>,
}

pub fn create(
    egui_state: Arc<EguiState>,
    shared: Arc<AudioShared>,
    consumer: rtrb::Consumer<PitchEstimate>,
) -> Option<Box<dyn Editor>> {
    let user_state = EditorUserState {
        ui: NotefyUi::new(),
        pipeline: Mutex::new(UiPipeline::new(consumer, &shared)),
        shared,
    };

    create_egui_editor(
        egui_state.clone(),
        user_state,
        |ctx, state| {
            notefy_ui::apply_theme(ctx);
            state.pipeline.lock().mark_opened();
        },
        move |ctx, _setter, state| {
            ResizableWindow::new("notefy")
                .min_size(Vec2::new(480.0, 300.0))
                .show(ctx, &egui_state, |ui| {
                    let mut pipeline = state.pipeline.lock();
                    pipeline.pump(&state.shared);
                    let actions = {
                        let snapshot = pipeline.snapshot();
                        state.ui.show(ui, &snapshot)
                    };
                    pipeline.apply_actions(actions);

                    #[cfg(debug_assertions)]
                    {
                        use nih_plug_egui::egui::{Align2, Color32, FontId, Pos2};
                        let rect = ui.max_rect();
                        let text = format!("dropped: {}", state.shared.dropped_frames());
                        ui.painter().text(
                            Pos2::new(rect.left() + 6.0, rect.bottom() - 4.0),
                            Align2::LEFT_BOTTOM,
                            text,
                            FontId::monospace(10.0),
                            Color32::from_gray(120),
                        );
                    }
                });
        },
    )
}
