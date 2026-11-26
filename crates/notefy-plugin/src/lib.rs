//! Notefy plugin glue. p2 wires the DSP pipeline; p0 only proves the host wrapper,
//! the placeholder editor and transparent passthrough work.

// Upstream nih-plug's VST3 export macro expands with a trailing semicolon.
#![allow(semicolon_in_expressions_from_non_local_macros)]

use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui::Vec2, resizable_window::ResizableWindow};
use notefy_dsp::AccidentalStyle;
use notefy_ui::{NotefyUi, VisualizerSnapshot};
use std::sync::Arc;

pub mod params;

// Declared in p0 for p2; keeps Cargo's unused-dependency lint quiet until it is used.
extern crate rtrb as _;

use params::NotefyParams;

pub struct NotefyPlugin {
    params: Arc<NotefyParams>,
}

impl Default for NotefyPlugin {
    fn default() -> Self {
        Self {
            params: Arc::new(NotefyParams::default()),
        }
    }
}

impl Plugin for NotefyPlugin {
    const NAME: &'static str = "Notefy";
    const VENDOR: &'static str = "Notefy";
    const URL: &'static str = "https://github.com/Creskendoll/notefy";
    const EMAIL: &'static str = "info@example.com";

    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(1),
            ..AudioIOLayout::const_default()
        },
    ];

    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        let egui_state = self.params.editor_state.clone();
        create_egui_editor(
            egui_state.clone(),
            NotefyUi::new(),
            |ctx, _ui_state| notefy_ui::apply_theme(ctx),
            move |ctx, _setter, ui_state| {
                ResizableWindow::new("notefy")
                    .min_size(Vec2::new(480.0, 300.0))
                    .show(ctx, &egui_state, |ui| {
                        // OWNER: p2 — feed real pitch estimates and note events here.
                        let snapshot = VisualizerSnapshot {
                            current_pitch: None,
                            active_note: None,
                            events: &[],
                            now_sec: 0.0,
                            sample_rate: 48_000.0,
                            accidental_style: AccidentalStyle::Sharps,
                            window_sec: 10.0,
                        };
                        ui_state.show(ui, &snapshot);
                    });
            },
        )
    }

    /// Transparent passthrough: nih-plug hands the buffers in place, so doing nothing
    /// is bit-exact and adds no latency.
    fn process(
        &mut self,
        _buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        ProcessStatus::Normal
    }
}

impl ClapPlugin for NotefyPlugin {
    const CLAP_ID: &'static str = "dev.notefy.notefy";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Real-time monophonic note visualizer");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Analyzer];
}

impl Vst3Plugin for NotefyPlugin {
    const VST3_CLASS_ID: [u8; 16] = *b"NotefyNotePlugin";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Analyzer];
}

nih_export_vst3!(NotefyPlugin);
nih_export_clap!(NotefyPlugin);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_constructs() {
        let _plugin = NotefyPlugin::default();
    }

    #[test]
    fn params_are_exposed() {
        let plugin = NotefyPlugin::default();
        let _params: Arc<dyn Params> = plugin.params();
    }

    #[test]
    fn audio_io_layouts_are_stereo_and_mono() {
        let layouts = NotefyPlugin::AUDIO_IO_LAYOUTS;
        assert_eq!(layouts.len(), 2);
        assert_eq!(layouts[0].main_input_channels.unwrap().get(), 2);
        assert_eq!(layouts[0].main_output_channels.unwrap().get(), 2);
        assert_eq!(layouts[1].main_input_channels.unwrap().get(), 1);
        assert_eq!(layouts[1].main_output_channels.unwrap().get(), 1);
    }

    #[test]
    fn vst3_class_id_is_16_bytes() {
        assert_eq!(NotefyPlugin::VST3_CLASS_ID.len(), 16);
    }
}
