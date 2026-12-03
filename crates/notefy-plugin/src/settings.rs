//! Parameter-to-pipeline mapping and collapsible Settings panel.
//!
//! Lives in `notefy-plugin` (not `notefy-ui`) because `ParamSlider` and `ParamSetter`
//! depend on `nih_plug`.

use crate::params::NotefyParams;
use crate::pipeline::{AudioShared, UiPipeline};
use nih_plug::prelude::{Param, ParamSetter};
use nih_plug_egui::egui;
use nih_plug_egui::widgets::ParamSlider;
use notefy_dsp::tracker::TrackerConfig;
use notefy_dsp::MAX_VOICES;

const ACCIDENTALS_TOOLTIP: &str = "Display sharp (C#) or flat (Db) note names";
const MAX_VOICES_TOOLTIP: &str = "1 = monophonic MPM; 2-8 = polyphonic multi-F0";

pub const MIN_EXPANDED_HEIGHT: f32 = 80.0;
pub const DEFAULT_EXPANDED_HEIGHT: f32 = 220.0;
pub const MAX_EXPANDED_HEIGHT_FRAC: f32 = 0.60;

/// Detection-relevant parameter values; changing any of these changes analyzed notes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DetectionSettings {
    pub noise_gate_db: f32,
    pub max_voices: u8,
    pub min_confidence: f32,
    pub min_note_ms: f32,
    pub a4_hz: f32,
}

/// Snapshot of the detection parameters (display-only params are excluded).
pub fn detection_settings(params: &NotefyParams) -> DetectionSettings {
    DetectionSettings {
        noise_gate_db: params.noise_gate_db.value(),
        max_voices: params.max_voices.value().clamp(1, MAX_VOICES as i32) as u8,
        min_confidence: params.min_confidence.value(),
        min_note_ms: params.min_note_ms.value(),
        a4_hz: params.a4_hz.value(),
    }
}

/// Settings panel interactions that the editor turns into audio previews.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct SettingsFeedback {
    /// `Some(min_note_ms)` when Min Note Duration was dragged or changed.
    pub preview_duration_ms: Option<f32>,
    /// `Some(noise_gate_db)` when Noise Gate was dragged or changed.
    pub preview_gate_db: Option<f32>,
    /// True on a final release/commit (bypasses the editor's drag throttle).
    pub immediate: bool,
}

fn is_open_id() -> egui::Id {
    egui::Id::new("notefy_settings_open")
}

/// Whether the Settings drawer was open on the previous frame.
pub fn is_open(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(is_open_id()).unwrap_or(false))
}

/// Maximum height for the expanded Settings panel given the available height.
pub fn max_expanded_height(available_height: f32) -> f32 {
    (available_height * MAX_EXPANDED_HEIGHT_FRAC).max(MIN_EXPANDED_HEIGHT)
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
struct SettingsProbe {
    header_rect: egui::Rect,
    confidence_rect: egui::Rect,
    silence_rect: egui::Rect,
    silence_enabled: bool,
    gate_rect: egui::Rect,
    duration_rect: egui::Rect,
}

impl Default for SettingsProbe {
    fn default() -> Self {
        Self {
            header_rect: egui::Rect::NOTHING,
            confidence_rect: egui::Rect::NOTHING,
            silence_rect: egui::Rect::NOTHING,
            silence_enabled: false,
            gate_rect: egui::Rect::NOTHING,
            duration_rect: egui::Rect::NOTHING,
        }
    }
}

fn probe_id() -> egui::Id {
    egui::Id::new("notefy_settings_probe")
}

#[allow(dead_code)]
fn current_probe(ctx: &egui::Context) -> SettingsProbe {
    ctx.data(|d| d.get_temp::<SettingsProbe>(probe_id()).unwrap_or_default())
}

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
pub fn sync_pipeline(params: &NotefyParams, pipeline: &mut UiPipeline, shared: &AudioShared) {
    let cfg = tracker_config(params);
    if cfg != pipeline.config() {
        pipeline.set_config(cfg);
    }
    pipeline.set_record_armed(params.sync_transport.value(), shared);
    pipeline.set_silence_stop_sec(params.silence_stop_sec.value() as f64);
}

/// Compact "Reset" button shown only while `current` differs from `param`'s default.
fn reset_button<P: Param>(
    ui: &mut egui::Ui,
    param: &P,
    current: P::Plain,
    setter: &ParamSetter,
) -> Option<egui::Response> {
    if param.preview_normalized(current) == param.default_normalized_value() {
        return None;
    }
    let resp = ui.add(egui::Button::new("Reset").small());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        setter.begin_set_parameter(param);
        setter.set_parameter(param, param.default_plain_value());
        setter.end_set_parameter(param);
    }
    Some(resp)
}

/// Collapsible Settings drawer rendered inside the editor window.
pub fn show(
    ui: &mut egui::Ui,
    params: &NotefyParams,
    setter: &ParamSetter,
    standalone: bool,
) -> SettingsFeedback {
    let mut feedback = SettingsFeedback::default();
    ui.ctx().data_mut(|d| {
        let mut probe = d.get_temp::<SettingsProbe>(probe_id()).unwrap_or_default();
        probe.silence_rect = egui::Rect::NOTHING;
        probe.silence_enabled = false;
        probe.gate_rect = egui::Rect::NOTHING;
        probe.duration_rect = egui::Rect::NOTHING;
        d.insert_temp(probe_id(), probe);
    });
    let collapsing = egui::CollapsingHeader::new("Settings")
        .default_open(false)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    egui::Grid::new("notefy_settings_grid")
                        .num_columns(3)
                        .spacing([8.0, 4.0])
                        .show(ui, |ui| {
                            ui.label("Max Voices").on_hover_text(MAX_VOICES_TOOLTIP);
                            ui.add(ParamSlider::for_param(&params.max_voices, setter))
                                .on_hover_text(MAX_VOICES_TOOLTIP);
                            reset_button(ui, &params.max_voices, params.max_voices.value(), setter);
                            ui.end_row();

                            ui.label("Noise Gate");
                            let gate =
                                ui.add(ParamSlider::for_param(&params.noise_gate_db, setter));
                            ui.ctx().data_mut(|d| {
                                let mut p =
                                    d.get_temp::<SettingsProbe>(probe_id()).unwrap_or_default();
                                p.gate_rect = gate.rect;
                                d.insert_temp(probe_id(), p);
                            });
                            if gate.drag_stopped() || gate.changed() {
                                feedback.preview_gate_db = Some(params.noise_gate_db.value());
                                feedback.immediate |= gate.drag_stopped();
                            }
                            if reset_button(
                                ui,
                                &params.noise_gate_db,
                                params.noise_gate_db.value(),
                                setter,
                            )
                            .is_some_and(|resp| resp.clicked())
                            {
                                feedback.preview_gate_db =
                                    Some(params.noise_gate_db.default_plain_value());
                                feedback.immediate = true;
                            }
                            ui.end_row();

                            ui.label("Min Confidence");
                            ui.add(ParamSlider::for_param(&params.min_confidence, setter));
                            reset_button(
                                ui,
                                &params.min_confidence,
                                params.min_confidence.value(),
                                setter,
                            );
                            ui.end_row();

                            ui.label("Min Note Duration");
                            let duration =
                                ui.add(ParamSlider::for_param(&params.min_note_ms, setter));
                            ui.ctx().data_mut(|d| {
                                let mut p =
                                    d.get_temp::<SettingsProbe>(probe_id()).unwrap_or_default();
                                p.duration_rect = duration.rect;
                                d.insert_temp(probe_id(), p);
                            });
                            if duration.drag_stopped() || duration.changed() {
                                feedback.preview_duration_ms = Some(params.min_note_ms.value());
                                feedback.immediate |= duration.drag_stopped();
                            }
                            if reset_button(
                                ui,
                                &params.min_note_ms,
                                params.min_note_ms.value(),
                                setter,
                            )
                            .is_some_and(|resp| resp.clicked())
                            {
                                feedback.preview_duration_ms =
                                    Some(params.min_note_ms.default_plain_value());
                                feedback.immediate = true;
                            }
                            ui.end_row();

                            if !standalone {
                                ui.label("Silence Auto-Stop").on_hover_text(
                                    "Seconds of silence before recording auto-stops",
                                );
                                let resp = ui
                                    .add(ParamSlider::for_param(&params.silence_stop_sec, setter));
                                ui.ctx().data_mut(|d| {
                                    let mut p =
                                        d.get_temp::<SettingsProbe>(probe_id()).unwrap_or_default();
                                    p.silence_rect = resp.rect;
                                    p.silence_enabled = resp.enabled();
                                    d.insert_temp(probe_id(), p);
                                });
                                reset_button(
                                    ui,
                                    &params.silence_stop_sec,
                                    params.silence_stop_sec.value(),
                                    setter,
                                );
                                ui.end_row();
                            }

                            ui.label("Accidentals").on_hover_text(ACCIDENTALS_TOOLTIP);
                            ui.add(ParamSlider::for_param(&params.accidental_style, setter))
                                .on_hover_text(ACCIDENTALS_TOOLTIP);
                            reset_button(
                                ui,
                                &params.accidental_style,
                                params.accidental_style.value(),
                                setter,
                            );
                            ui.end_row();

                            ui.label("Show Confidence Meter");
                            let mut show_confidence = params.show_confidence_meter.value();
                            let cb = ui.checkbox(&mut show_confidence, "");
                            ui.ctx().data_mut(|d| {
                                let mut p =
                                    d.get_temp::<SettingsProbe>(probe_id()).unwrap_or_default();
                                p.confidence_rect = cb.rect;
                                d.insert_temp(probe_id(), p);
                            });
                            if cb.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if cb.changed() {
                                setter.begin_set_parameter(&params.show_confidence_meter);
                                setter
                                    .set_parameter(&params.show_confidence_meter, show_confidence);
                                setter.end_set_parameter(&params.show_confidence_meter);
                            }
                            reset_button(
                                ui,
                                &params.show_confidence_meter,
                                params.show_confidence_meter.value(),
                                setter,
                            );
                            ui.end_row();

                            ui.label("A4 Reference");
                            ui.add(ParamSlider::for_param(&params.a4_hz, setter));
                            reset_button(ui, &params.a4_hz, params.a4_hz.value(), setter);
                            ui.end_row();
                        });
                });
        });
    let open = collapsing.openness > 0.0 || collapsing.body_returned.is_some();
    ui.ctx().data_mut(|d| {
        d.insert_temp(is_open_id(), open);
        let mut p = d.get_temp::<SettingsProbe>(probe_id()).unwrap_or_default();
        p.header_rect = collapsing.header_response.rect;
        d.insert_temp(probe_id(), p);
    });
    if collapsing.header_response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    feedback
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::AccidentalStyleParam;
    use nih_plug::prelude::{GuiContext, Param, ParamPtr, PluginApi, PluginState};
    use notefy_dsp::AccidentalStyle;
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    #[test]
    fn sync_pipeline_forwards_record_armed_and_silence_stop() {
        use crate::pipeline::{AudioShared, UiPipeline, RING_CAPACITY};

        let (_prod, cons) = rtrb::RingBuffer::new(RING_CAPACITY);
        let shared = AudioShared::new(48_000.0);
        let mut pipeline = UiPipeline::new(cons, &shared);
        let params = NotefyParams::default()
            .with_sync_transport(false)
            .with_silence_stop(1.5);

        assert_eq!(pipeline.silence_stop_sec(), 2.0);
        sync_pipeline(&params, &mut pipeline, &shared);

        assert!(!pipeline.record_armed());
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

    #[test]
    fn detection_settings_ignores_display_only_params() {
        let base = detection_settings(&NotefyParams::default());
        let display_only = NotefyParams::default()
            .with_sync_transport(false)
            .with_silence_stop(1.5);
        assert_eq!(detection_settings(&display_only), base);

        let custom =
            NotefyParams::with_test_values(-35.0, 0.8, 432.0, 120.0, AccidentalStyleParam::Flats)
                .with_max_voices(4);
        let detection = detection_settings(&custom);
        assert!((detection.noise_gate_db + 35.0).abs() < 1e-4);
        assert_eq!(detection.max_voices, 4);
        assert!((detection.min_confidence - 0.8).abs() < 1e-4);
        assert!((detection.min_note_ms - 120.0).abs() < 1e-4);
        assert!((detection.a4_hz - 432.0).abs() < 1e-4);
    }

    struct CountingContext {
        sets: Arc<AtomicUsize>,
        last_normalized: Arc<std::sync::Mutex<Option<f32>>>,
    }

    impl CountingContext {
        fn new(sets: Arc<AtomicUsize>) -> Self {
            Self {
                sets,
                last_normalized: Arc::default(),
            }
        }
    }

    impl GuiContext for CountingContext {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Standalone
        }

        fn request_resize(&self) -> bool {
            true
        }

        unsafe fn raw_begin_set_parameter(&self, _param: ParamPtr) {}

        unsafe fn raw_set_parameter_normalized(&self, _param: ParamPtr, normalized: f32) {
            self.sets.fetch_add(1, Ordering::SeqCst);
            *self.last_normalized.lock().unwrap() = Some(normalized);
        }

        unsafe fn raw_end_set_parameter(&self, _param: ParamPtr) {}

        fn get_state(&self) -> PluginState {
            PluginState {
                version: String::new(),
                params: BTreeMap::new(),
                fields: BTreeMap::new(),
            }
        }

        fn set_state(&self, _state: PluginState) {}
    }

    fn screen_rect(h: f32) -> egui::Rect {
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, h))
    }

    fn run_settings(
        ctx: &egui::Context,
        params: &NotefyParams,
        setter: &ParamSetter,
        rect: egui::Rect,
        events: Vec<egui::Event>,
        time: f64,
    ) -> egui::FullOutput {
        run_settings_mode(ctx, params, setter, rect, events, time, false)
    }

    fn run_settings_mode(
        ctx: &egui::Context,
        params: &NotefyParams,
        setter: &ParamSetter,
        rect: egui::Rect,
        events: Vec<egui::Event>,
        time: f64,
        standalone: bool,
    ) -> egui::FullOutput {
        let raw = egui::RawInput {
            screen_rect: Some(rect),
            time: Some(time),
            events,
            ..Default::default()
        };
        ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                show(ui, params, setter, standalone);
            });
        })
    }

    fn run_settings_feedback(
        ctx: &egui::Context,
        params: &NotefyParams,
        setter: &ParamSetter,
        rect: egui::Rect,
        events: Vec<egui::Event>,
        time: f64,
    ) -> SettingsFeedback {
        let raw = egui::RawInput {
            screen_rect: Some(rect),
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut feedback = SettingsFeedback::default();
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                feedback = show(ui, params, setter, false);
            });
        });
        feedback
    }

    fn click_at(
        ctx: &egui::Context,
        params: &NotefyParams,
        setter: &ParamSetter,
        rect: egui::Rect,
        pos: egui::Pos2,
        time: &mut f64,
    ) -> egui::FullOutput {
        let _ = run_settings(
            ctx,
            params,
            setter,
            rect,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            *time,
        );
        *time += 0.05;
        run_settings(
            ctx,
            params,
            setter,
            rect,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            *time,
        )
    }

    fn open_drawer(
        ctx: &egui::Context,
        params: &NotefyParams,
        setter: &ParamSetter,
        rect: egui::Rect,
        time: &mut f64,
    ) {
        let _ = run_settings(ctx, params, setter, rect, vec![], *time);
        *time += 0.05;
        let _ = run_settings(ctx, params, setter, rect, vec![], *time);
        *time += 0.05;
        let header = current_probe(ctx).header_rect;
        assert!(
            header.width() > 0.0 && header.height() > 0.0,
            "header rect missing: {header:?}"
        );
        let _ = click_at(ctx, params, setter, rect, header.center(), time);
        *time += 0.05;
        for _ in 0..12 {
            let _ = run_settings(ctx, params, setter, rect, vec![], *time);
            *time += 0.05;
        }
        assert!(is_open(ctx), "drawer should be open after header click");
    }

    fn all_shape_texts(output: &egui::FullOutput) -> Vec<String> {
        output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::epaint::Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect()
    }

    fn run_reset_button(
        ctx: &egui::Context,
        param: &nih_plug::prelude::FloatParam,
        current: f32,
        setter: &ParamSetter,
        rect: egui::Rect,
        events: Vec<egui::Event>,
        time: f64,
    ) -> Option<egui::Rect> {
        let raw = egui::RawInput {
            screen_rect: Some(rect),
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut button = None;
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                button = reset_button(ui, param, current, setter).map(|resp| resp.rect);
            });
        });
        button
    }

    #[test]
    fn reset_button_only_appears_for_non_default_values() {
        let rect = screen_rect(520.0);
        let mock = CountingContext::new(Arc::new(AtomicUsize::new(0)));
        let setter = ParamSetter::new(&mock);
        let params = NotefyParams::default();

        // End-to-end: a fully default grid shows no Reset button.
        let ctx = egui::Context::default();
        let mut time = 0.0;
        open_drawer(&ctx, &params, &setter, rect, &mut time);
        let out = run_settings(&ctx, &params, &setter, rect, vec![], time);
        assert!(
            !all_shape_texts(&out).iter().any(|t| t == "Reset"),
            "default settings must not show Reset buttons"
        );

        let default = params.noise_gate_db.default_plain_value();
        assert!(
            run_reset_button(
                &egui::Context::default(),
                &params.noise_gate_db,
                default,
                &setter,
                rect,
                vec![],
                0.0,
            )
            .is_none(),
            "default value must not show Reset"
        );
        assert!(
            run_reset_button(
                &egui::Context::default(),
                &params.noise_gate_db,
                -30.0,
                &setter,
                rect,
                vec![],
                0.0,
            )
            .is_some(),
            "changed value must show Reset"
        );
    }

    #[test]
    fn reset_button_click_restores_default_value() {
        let ctx = egui::Context::default();
        let params = NotefyParams::default();
        let sets = Arc::new(AtomicUsize::new(0));
        let mock = CountingContext::new(sets.clone());
        let setter = ParamSetter::new(&mock);
        let rect = screen_rect(120.0);
        let mut time = 0.0;

        let pos = run_reset_button(
            &ctx,
            &params.noise_gate_db,
            -30.0,
            &setter,
            rect,
            vec![],
            time,
        )
        .expect("changed setting must show Reset")
        .center();
        sets.store(0, Ordering::SeqCst);
        time += 0.05;

        let _ = run_reset_button(
            &ctx,
            &params.noise_gate_db,
            -30.0,
            &setter,
            rect,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            time,
        );
        time += 0.05;
        let _ = run_reset_button(
            &ctx,
            &params.noise_gate_db,
            -30.0,
            &setter,
            rect,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            time,
        );

        assert_eq!(sets.load(Ordering::SeqCst), 1, "click must set the param");
        assert_eq!(
            *mock.last_normalized.lock().unwrap(),
            Some(params.noise_gate_db.default_normalized_value()),
            "Reset must send the parameter default"
        );
    }

    #[test]
    fn show_guitar_tab_absent_from_settings() {
        let ctx = egui::Context::default();
        let params = NotefyParams::default();
        let mock = CountingContext::new(Arc::new(AtomicUsize::new(0)));
        let setter = ParamSetter::new(&mock);
        let rect = screen_rect(520.0);
        let mut time = 0.0;
        open_drawer(&ctx, &params, &setter, rect, &mut time);
        let out = run_settings(&ctx, &params, &setter, rect, vec![], time);
        let texts = all_shape_texts(&out);
        assert!(
            texts.iter().any(|t| t == "Settings"),
            "Settings header missing: {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t == "Silence Auto-Stop"),
            "Silence label missing: {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t == "Show Confidence Meter"),
            "Confidence label missing: {texts:?}"
        );
        assert!(
            !texts.iter().any(|t| t.contains("Show Guitar Tab")),
            "Show Guitar Tab must not be rendered: {texts:?}"
        );
        // Param stays for host automation / top-bar button.
        assert!(!params.show_tab.value());
    }

    #[test]
    fn standalone_hides_silence_auto_stop_in_settings() {
        let ctx = egui::Context::default();
        let params = NotefyParams::default();
        let mock = CountingContext::new(Arc::new(AtomicUsize::new(0)));
        let setter = ParamSetter::new(&mock);
        let rect = screen_rect(520.0);
        let mut time = 0.0;
        open_drawer(&ctx, &params, &setter, rect, &mut time);
        let out = run_settings_mode(&ctx, &params, &setter, rect, vec![], time, true);
        let texts = all_shape_texts(&out);
        for label in [
            "Max Voices",
            "Noise Gate",
            "Min Confidence",
            "Min Note Duration",
            "Accidentals",
            "Show Confidence Meter",
            "A4 Reference",
        ] {
            assert!(texts.iter().any(|text| text == label), "{label} missing");
        }
        assert!(!texts.iter().any(|text| text == "Silence Auto-Stop"));
        assert_eq!(current_probe(&ctx).silence_rect, egui::Rect::NOTHING);
    }

    #[test]
    fn daw_mode_keeps_silence_auto_stop_in_settings() {
        let ctx = egui::Context::default();
        let params = NotefyParams::default();
        let mock = CountingContext::new(Arc::new(AtomicUsize::new(0)));
        let setter = ParamSetter::new(&mock);
        let rect = screen_rect(520.0);
        let mut time = 0.0;
        open_drawer(&ctx, &params, &setter, rect, &mut time);
        let out = run_settings_mode(&ctx, &params, &setter, rect, vec![], time, false);
        let texts = all_shape_texts(&out);
        assert!(texts.iter().any(|text| text == "Silence Auto-Stop"));
        assert!(current_probe(&ctx).silence_rect.width() > 0.0);
    }

    #[test]
    fn silence_auto_stop_always_enabled_regardless_of_record_state() {
        for armed in [true, false] {
            let ctx = egui::Context::default();
            let params = NotefyParams::default().with_sync_transport(armed);
            let sets = Arc::new(AtomicUsize::new(0));
            let mock = CountingContext::new(sets.clone());
            let setter = ParamSetter::new(&mock);
            let rect = screen_rect(520.0);
            let mut time = 0.0;
            open_drawer(&ctx, &params, &setter, rect, &mut time);

            let probe = current_probe(&ctx);
            assert!(
                probe.silence_rect.width() > 0.0,
                "silence slider rect missing: {probe:?}"
            );
            assert!(
                probe.silence_enabled,
                "silence slider must stay enabled with record_armed={armed}"
            );

            sets.store(0, Ordering::SeqCst);
            let target = egui::Pos2::new(
                probe.silence_rect.right() - 4.0,
                probe.silence_rect.center().y,
            );
            let _ = click_at(&ctx, &params, &setter, rect, target, &mut time);
            for _ in 0..2 {
                let _ = run_settings(&ctx, &params, &setter, rect, vec![], time);
                time += 0.05;
            }
            let count = sets.load(Ordering::SeqCst);
            assert!(
                count > 0,
                "enabled slider should call setter with record_armed={armed}, got {count}"
            );
        }
    }

    fn drag_slider(
        ctx: &egui::Context,
        params: &NotefyParams,
        setter: &ParamSetter,
        rect: egui::Rect,
        slider: egui::Rect,
        time: &mut f64,
    ) -> (SettingsFeedback, SettingsFeedback) {
        let start = egui::Pos2::new(slider.left() + 8.0, slider.center().y);
        let end = egui::Pos2::new(slider.center().x, slider.center().y);
        let press = run_settings_feedback(
            ctx,
            params,
            setter,
            rect,
            vec![
                egui::Event::PointerMoved(start),
                egui::Event::PointerButton {
                    pos: start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            *time,
        );
        *time += 0.05;
        let _ = run_settings_feedback(
            ctx,
            params,
            setter,
            rect,
            vec![egui::Event::PointerMoved(end)],
            *time,
        );
        *time += 0.05;
        let release = run_settings_feedback(
            ctx,
            params,
            setter,
            rect,
            vec![
                egui::Event::PointerMoved(end),
                egui::Event::PointerButton {
                    pos: end,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            *time,
        );
        *time += 0.05;
        (press, release)
    }

    #[test]
    fn settings_slider_change_emits_feedback() {
        let ctx = egui::Context::default();
        let params = NotefyParams::default();
        let mock = CountingContext::new(Arc::new(AtomicUsize::new(0)));
        let setter = ParamSetter::new(&mock);
        let rect = screen_rect(520.0);
        let mut time = 0.0;
        open_drawer(&ctx, &params, &setter, rect, &mut time);

        let probe = current_probe(&ctx);
        assert!(
            probe.gate_rect.width() > 0.0 && probe.duration_rect.width() > 0.0,
            "slider rects missing: {probe:?}"
        );

        let (press, release) =
            drag_slider(&ctx, &params, &setter, rect, probe.gate_rect, &mut time);
        assert_eq!(
            press.preview_gate_db,
            Some(params.noise_gate_db.value()),
            "Noise Gate drag should request a gate preview"
        );
        assert!(
            release.immediate,
            "Noise Gate release must commit immediately"
        );

        let duration_rect = current_probe(&ctx).duration_rect;
        let (press, release) = drag_slider(&ctx, &params, &setter, rect, duration_rect, &mut time);
        assert_eq!(
            press.preview_duration_ms,
            Some(params.min_note_ms.value()),
            "Min Note Duration drag should request a duration preview"
        );
        assert!(
            release.immediate,
            "Min Note Duration release must commit immediately"
        );
    }

    #[test]
    fn hovering_settings_controls_sets_pointing_hand() {
        let ctx = egui::Context::default();
        let params = NotefyParams::default().with_sync_transport(false);
        let mock = CountingContext::new(Arc::new(AtomicUsize::new(0)));
        let setter = ParamSetter::new(&mock);
        let rect = screen_rect(520.0);
        let mut time = 0.0;
        open_drawer(&ctx, &params, &setter, rect, &mut time);

        let probe = current_probe(&ctx);
        assert!(probe.header_rect.width() > 0.0, "header missing");
        assert!(
            probe.confidence_rect.width() > 0.0,
            "confidence checkbox missing: {probe:?}"
        );

        let out = run_settings(
            &ctx,
            &params,
            &setter,
            rect,
            vec![egui::Event::PointerMoved(probe.header_rect.center())],
            time,
        );
        assert_eq!(
            out.platform_output.cursor_icon,
            egui::CursorIcon::PointingHand,
            "header hover should set PointingHand"
        );
        time += 0.05;

        let out = run_settings(
            &ctx,
            &params,
            &setter,
            rect,
            vec![egui::Event::PointerMoved(probe.confidence_rect.center())],
            time,
        );
        assert_eq!(
            out.platform_output.cursor_icon,
            egui::CursorIcon::PointingHand,
            "checkbox hover should set PointingHand"
        );
        time += 0.05;

        let out = run_settings(
            &ctx,
            &params,
            &setter,
            rect,
            vec![egui::Event::PointerMoved(egui::Pos2::new(850.0, 480.0))],
            time,
        );
        assert_ne!(
            out.platform_output.cursor_icon,
            egui::CursorIcon::PointingHand,
            "empty area should not set PointingHand"
        );
    }

    fn render_panel_height(expanded: bool, window_h: f32) -> f32 {
        let ctx = egui::Context::default();
        let params = NotefyParams::default();
        let mock = CountingContext::new(Arc::new(AtomicUsize::new(0)));
        let setter = ParamSetter::new(&mock);
        let rect = screen_rect(window_h);
        let mut height = 0.0;
        for frame in 0..4 {
            ctx.data_mut(|d| d.insert_temp(is_open_id(), expanded));
            let raw = egui::RawInput {
                screen_rect: Some(rect),
                time: Some(frame as f64 * 0.05),
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                let panel = if is_open(ctx) {
                    let max_h = max_expanded_height(rect.height());
                    egui::TopBottomPanel::bottom("notefy_settings")
                        .resizable(true)
                        .default_height(DEFAULT_EXPANDED_HEIGHT)
                        .height_range(MIN_EXPANDED_HEIGHT..=max_h)
                } else {
                    egui::TopBottomPanel::bottom("notefy_settings").resizable(false)
                };
                let inner = panel.show(ctx, |ui| show(ui, &params, &setter, false));
                height = inner.response.rect.height();
            });
        }
        height
    }

    #[test]
    fn expanded_panel_is_resizable_and_collapsed_locks_height() {
        assert!((MIN_EXPANDED_HEIGHT - 80.0).abs() < 1e-4);
        assert!((DEFAULT_EXPANDED_HEIGHT - 220.0).abs() < 1e-4);
        assert!((MAX_EXPANDED_HEIGHT_FRAC - 0.60).abs() < 1e-4);
        assert!((max_expanded_height(300.0) - 180.0).abs() < 1e-4);
        assert!((max_expanded_height(520.0) - 312.0).abs() < 1e-4);
        assert!((max_expanded_height(100.0) - MIN_EXPANDED_HEIGHT).abs() < 1e-4);
        assert!(max_expanded_height(300.0) >= MIN_EXPANDED_HEIGHT);

        let ctx = egui::Context::default();
        assert!(!is_open(&ctx));
        ctx.data_mut(|d| d.insert_temp(is_open_id(), true));
        assert!(is_open(&ctx));
        ctx.data_mut(|d| d.insert_temp(is_open_id(), false));
        assert!(!is_open(&ctx));

        let collapsed = render_panel_height(false, 520.0);
        assert!(
            collapsed <= 32.0,
            "collapsed panel height {collapsed} must be <= 32"
        );
        let expanded = render_panel_height(true, 520.0);
        let max_h = max_expanded_height(520.0);
        assert!(
            expanded >= MIN_EXPANDED_HEIGHT && expanded <= max_h + 1.0,
            "expanded {expanded} out of [80, {max_h}]"
        );
        let expanded_300 = render_panel_height(true, 300.0);
        let max_300 = max_expanded_height(300.0);
        assert!(
            expanded_300 >= MIN_EXPANDED_HEIGHT && expanded_300 <= max_300 + 1.0,
            "expanded@300 {expanded_300} out of [80, {max_300}]"
        );
    }
}
