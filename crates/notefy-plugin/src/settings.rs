//! Parameter-to-pipeline mapping and collapsible Settings panel.
//!
//! Lives in `notefy-plugin` (not `notefy-ui`) because `ParamSlider` and `ParamSetter`
//! depend on `nih_plug`.

use crate::params::NotefyParams;
use crate::pipeline::UiPipeline;
use nih_plug::prelude::ParamSetter;
use nih_plug_egui::egui;
use nih_plug_egui::widgets::ParamSlider;
use notefy_dsp::tracker::TrackerConfig;
use notefy_dsp::MAX_VOICES;

const ACCIDENTALS_TOOLTIP: &str = "Display sharp (C#) or flat (Db) note names";
const MAX_VOICES_TOOLTIP: &str = "1 = monophonic MPM; 2-8 = polyphonic multi-F0";

/// Settings rows, most frequently adjusted first.
pub const SETTINGS_ORDER: [&str; 8] = [
    "Max Voices",
    "Noise Gate",
    "Min Confidence",
    "Min Note Duration",
    "Silence Auto-Stop",
    "Accidentals",
    "Show Confidence Meter",
    "A4 Reference",
];

/// Build a `TrackerConfig` from the current host parameter values.
/// `release_hang_ms` and `hysteresis_cents` stay at their v1 defaults.
pub fn tracker_config(params: &NotefyParams) -> TrackerConfig {
    TrackerConfig {
        min_confidence: params.min_confidence.value(),
        min_note_duration_ms: params.min_note_ms.value(),
        a4_hz: params.a4_hz.value(),
        accidental_style: params.accidental_style.value().into(),
        max_voices: params.max_voices.value().clamp(1, MAX_VOICES as i32) as u8,
        ..TrackerConfig::default()
    }
}

/// Apply current UI-thread parameters into `UiPipeline` (only calls `set_config` on change).
pub fn sync_pipeline(params: &NotefyParams, pipeline: &mut UiPipeline) {
    let cfg = tracker_config(params);
    if cfg != pipeline.config() {
        pipeline.set_config(cfg);
    }
    pipeline.set_follow_host(params.sync_transport.value());
    pipeline.set_silence_stop_sec(params.silence_stop_sec.value() as f64);
}

/// Collapsible Settings drawer rendered inside the editor window.
pub fn show(ui: &mut egui::Ui, params: &NotefyParams, setter: &ParamSetter) {
    egui::CollapsingHeader::new("Settings")
        .default_open(false)
        .show(ui, |ui| {
            egui::Grid::new("notefy_settings_grid")
                .num_columns(2)
                .spacing([8.0, 4.0])
                .show(ui, |ui| {
                    ui.label("Max Voices").on_hover_text(MAX_VOICES_TOOLTIP);
                    ui.add(ParamSlider::for_param(&params.max_voices, setter))
                        .on_hover_text(MAX_VOICES_TOOLTIP);
                    ui.end_row();

                    ui.label("Noise Gate");
                    ui.add(ParamSlider::for_param(&params.noise_gate_db, setter));
                    ui.end_row();

                    ui.label("Min Confidence");
                    ui.add(ParamSlider::for_param(&params.min_confidence, setter));
                    ui.end_row();

                    ui.label("Min Note Duration");
                    ui.add(ParamSlider::for_param(&params.min_note_ms, setter));
                    ui.end_row();

                    ui.label("Silence Auto-Stop")
                        .on_hover_text("Seconds of silence before free-play recording stops");
                    ui.add(ParamSlider::for_param(&params.silence_stop_sec, setter));
                    ui.end_row();

                    ui.label("Accidentals").on_hover_text(ACCIDENTALS_TOOLTIP);
                    ui.add(ParamSlider::for_param(&params.accidental_style, setter))
                        .on_hover_text(ACCIDENTALS_TOOLTIP);
                    ui.end_row();

                    ui.label("Show Confidence Meter");
                    let mut show_confidence = params.show_confidence_meter.value();
                    if ui.checkbox(&mut show_confidence, "").changed() {
                        setter.begin_set_parameter(&params.show_confidence_meter);
                        setter.set_parameter(&params.show_confidence_meter, show_confidence);
                        setter.end_set_parameter(&params.show_confidence_meter);
                    }
                    ui.end_row();

                    ui.label("A4 Reference");
                    ui.add(ParamSlider::for_param(&params.a4_hz, setter));
                    ui.end_row();
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::AccidentalStyleParam;
    use notefy_dsp::AccidentalStyle;

    #[test]
    fn settings_order_matches_priority_list() {
        assert_eq!(
            SETTINGS_ORDER,
            [
                "Max Voices",
                "Noise Gate",
                "Min Confidence",
                "Min Note Duration",
                "Silence Auto-Stop",
                "Accidentals",
                "Show Confidence Meter",
                "A4 Reference",
            ]
        );
        assert!(!SETTINGS_ORDER.contains(&"Sync Transport"));
    }

    #[test]
    fn sync_pipeline_forwards_follow_host_and_silence_stop() {
        use crate::pipeline::{AudioShared, UiPipeline, RING_CAPACITY};

        let (_prod, cons) = rtrb::RingBuffer::new(RING_CAPACITY);
        let shared = AudioShared::new(48_000.0);
        let mut pipeline = UiPipeline::new(cons, &shared);
        let params = NotefyParams::default()
            .with_sync_transport(false)
            .with_silence_stop(1.5);

        assert_eq!(pipeline.silence_stop_sec(), 3.0);
        sync_pipeline(&params, &mut pipeline);

        assert!(!pipeline.follow_host());
        assert!((pipeline.silence_stop_sec() - 1.5).abs() < 1e-4);
    }

    #[test]
    fn tracker_config_from_params() {
        let default_params = NotefyParams::default();
        assert_eq!(tracker_config(&default_params), TrackerConfig::default());

        let custom =
            NotefyParams::with_test_values(-35.0, 0.8, 432.0, 120.0, AccidentalStyleParam::Flats)
                .with_max_voices(4);
        let cfg = tracker_config(&custom);
        let def = TrackerConfig::default();
        assert!((cfg.min_confidence - 0.8).abs() < 1e-4);
        assert!((cfg.a4_hz - 432.0).abs() < 1e-4);
        assert!((cfg.min_note_duration_ms - 120.0).abs() < 1e-4);
        assert_eq!(cfg.accidental_style, AccidentalStyle::Flats);
        assert_eq!(cfg.max_voices, 4);
        assert_eq!(cfg.release_hang_ms, def.release_hang_ms);
        assert_eq!(cfg.hysteresis_cents, def.hysteresis_cents);
    }
}
