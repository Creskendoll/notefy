//! `nih_plug_egui` editor wiring `UiPipeline`, `NotefyUi`, and the Settings panel.

use crate::params::{AccidentalStyleParam, NotefyParams};
use crate::pipeline::{AudioShared, UiPipeline};
use crate::settings;
use nih_plug::prelude::Editor;
use nih_plug_egui::egui::{self, Vec2};
use nih_plug_egui::{create_egui_editor, resizable_window::ResizableWindow};
use notefy_dsp::PitchEstimate;
use notefy_ui::{NotefyUi, UiActions};
use parking_lot::Mutex;
use std::sync::Arc;

struct EditorUserState {
    ui: NotefyUi,
    pipeline: Mutex<UiPipeline>,
    shared: Arc<AudioShared>,
    params: Arc<NotefyParams>,
}

pub fn create(
    params: Arc<NotefyParams>,
    shared: Arc<AudioShared>,
    consumer: rtrb::Consumer<PitchEstimate>,
) -> Option<Box<dyn Editor>> {
    let egui_state = params.editor_state.clone();
    let user_state = EditorUserState {
        ui: NotefyUi::new(),
        pipeline: Mutex::new(UiPipeline::new(consumer, &shared)),
        shared,
        params,
    };

    create_egui_editor(
        egui_state.clone(),
        user_state,
        |ctx, state| {
            notefy_ui::apply_theme(ctx);
            state.pipeline.lock().mark_opened();
        },
        move |ctx, setter, state| {
            ResizableWindow::new("notefy")
                .min_size(Vec2::new(480.0, 300.0))
                .show(ctx, &egui_state, |ui| {
                    let mut pipeline = state.pipeline.lock();
                    settings::sync_pipeline(&state.params, &mut pipeline);
                    pipeline.pump(&state.shared);

                    // Reserve bottom strip before NotefyUi consumes remaining height.
                    egui::TopBottomPanel::bottom("notefy_settings").show_inside(ui, |ui| {
                        settings::show(ui, &state.params, setter);
                    });

                    let actions = {
                        let snapshot = pipeline.snapshot();
                        // Sync Transport: the host's Play/Pause drives the timeline freeze.
                        if state.params.sync_transport.value() {
                            state
                                .ui
                                .set_frozen(!state.shared.host_playing(), snapshot.now_sec);
                        }
                        state.ui.show(ui, &snapshot)
                    };

                    if actions.toggle_accidental_style {
                        let next = match state.params.accidental_style.value() {
                            AccidentalStyleParam::Sharps => AccidentalStyleParam::Flats,
                            AccidentalStyleParam::Flats => AccidentalStyleParam::Sharps,
                        };
                        setter.begin_set_parameter(&state.params.accidental_style);
                        setter.set_parameter(&state.params.accidental_style, next);
                        setter.end_set_parameter(&state.params.accidental_style);
                        settings::sync_pipeline(&state.params, &mut pipeline);
                    }

                    if actions.clear_history {
                        pipeline.apply_actions(UiActions {
                            clear_history: true,
                            toggle_accidental_style: false,
                            ..Default::default()
                        });
                    }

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
