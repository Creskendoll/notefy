//! `nih_plug_egui` editor wiring `UiPipeline`, `NotefyUi`, and the Settings panel.

use crate::clip::{analyze_audio_file, analyze_clip, decode_audio, export_midi_to_path};
use crate::params::{AccidentalStyleParam, NotefyParams};
use crate::pipeline::{AudioShared, UiPipeline};
use crate::settings;
use nih_plug::prelude::Editor;
use nih_plug_egui::egui::{self, Vec2};
use nih_plug_egui::{create_egui_editor, resizable_window::ResizableWindow};
use notefy_dsp::PitchEstimate;
use notefy_ui::{NotefyUi, UiActions};
use parking_lot::Mutex;
use std::path::PathBuf;
use std::sync::Arc;

/// Tempo assumed when exporting the board; Notefy has no tempo parameter.
const EXPORT_TEMPO_BPM: f64 = 120.0;

fn audio_open_dialog() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Audio", &["wav", "mp3", "flac", "ogg"])
        .pick_file()
}

fn midi_save_dialog() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("MIDI", &["mid"])
        .set_file_name("notefy.mid")
        .save_file()
}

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
                            ..Default::default()
                        });
                    }

                    let config = pipeline.config();
                    let noise_gate_db = state.params.noise_gate_db.value();

                    if let Some(dropped) = actions.dropped_audio {
                        match decode_audio(
                            dropped.name,
                            dropped.path.as_deref(),
                            dropped.bytes.as_deref(),
                        ) {
                            Ok(clip) => {
                                let analyzed = analyze_clip(clip, config, noise_gate_db);
                                pipeline.load_analyzed_clip(analyzed);
                            }
                            Err(err) => nih_plug::nih_log!("Notefy: {err}"),
                        }
                    }

                    if actions.open_audio {
                        if let Some(path) = audio_open_dialog() {
                            let name = path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| "audio".to_owned());
                            match analyze_audio_file(name, &path, config, noise_gate_db) {
                                Ok(analyzed) => pipeline.load_analyzed_clip(analyzed),
                                Err(err) => nih_plug::nih_log!("Notefy: {err}"),
                            }
                        }
                    }

                    if actions.export_midi {
                        if let Some(path) = midi_save_dialog() {
                            let events = pipeline.snapshot().events.to_vec();
                            if let Err(err) = export_midi_to_path(&path, &events, EXPORT_TEMPO_BPM)
                            {
                                nih_plug::nih_log!("Notefy: could not write MIDI: {err}");
                            }
                        }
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
