//! Host parameters persisted with DAW projects/presets.
//!
//! Parameter IDs are frozen per `openspec/changes/p3a-host-parameters/design.md`
//! and `openspec/CONTRACTS.md` §7 — never rename after release.

use nih_plug::prelude::*;
use nih_plug_egui::EguiState;
use notefy_dsp::AccidentalStyle;
use std::sync::Arc;

/// Mirror of `notefy_dsp::AccidentalStyle` deriving `nih_plug::Enum` so
/// `notefy-dsp` stays free of `nih_plug`.
#[derive(Enum, Debug, PartialEq, Eq, Clone, Copy)]
pub enum AccidentalStyleParam {
    #[name = "♯"]
    Sharps,
    #[name = "♭"]
    Flats,
}

impl From<AccidentalStyleParam> for AccidentalStyle {
    fn from(value: AccidentalStyleParam) -> Self {
        match value {
            AccidentalStyleParam::Sharps => AccidentalStyle::Sharps,
            AccidentalStyleParam::Flats => AccidentalStyle::Flats,
        }
    }
}

impl From<AccidentalStyle> for AccidentalStyleParam {
    fn from(value: AccidentalStyle) -> Self {
        match value {
            AccidentalStyle::Sharps => AccidentalStyleParam::Sharps,
            AccidentalStyle::Flats => AccidentalStyleParam::Flats,
        }
    }
}

#[derive(Params)]
pub struct NotefyParams {
    /// Editor state, saved with plugin state so the window size survives reloads.
    #[persist = "editor-state"]
    pub editor_state: Arc<EguiState>,

    #[id = "noise_gate"]
    pub noise_gate_db: FloatParam,

    #[id = "min_confidence"]
    pub min_confidence: FloatParam,

    #[id = "a4_hz"]
    pub a4_hz: FloatParam,

    #[id = "min_note_ms"]
    pub min_note_ms: FloatParam,

    #[id = "window_sec"]
    pub timeline_window_sec: FloatParam,

    #[id = "accidental"]
    pub accidental_style: EnumParam<AccidentalStyleParam>,

    /// Follow the host's Play/Pause transport: pause capture and freeze the timeline while stopped.
    #[id = "sync_transport"]
    pub sync_transport: BoolParam,
}

impl Default for NotefyParams {
    fn default() -> Self {
        Self::new(-50.0, 0.60, 440.0, 40.0, 10.0, AccidentalStyleParam::Sharps)
    }
}

impl NotefyParams {
    fn new(
        noise_gate_db: f32,
        min_confidence: f32,
        a4_hz: f32,
        min_note_ms: f32,
        timeline_window_sec: f32,
        accidental_style: AccidentalStyleParam,
    ) -> Self {
        Self {
            editor_state: EguiState::from_size(900, 520),
            noise_gate_db: FloatParam::new(
                "Noise Gate",
                noise_gate_db,
                FloatRange::Linear {
                    min: -80.0,
                    max: -20.0,
                },
            )
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),
            min_confidence: FloatParam::new(
                "Min Confidence",
                min_confidence,
                FloatRange::Linear {
                    min: 0.30,
                    max: 0.95,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),
            a4_hz: FloatParam::new(
                "A4 Reference",
                a4_hz,
                FloatRange::Linear {
                    min: 415.0,
                    max: 466.0,
                },
            )
            .with_step_size(0.1)
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),
            min_note_ms: FloatParam::new(
                "Min Note Duration",
                min_note_ms,
                FloatRange::Linear {
                    min: 10.0,
                    max: 200.0,
                },
            )
            .with_step_size(1.0)
            .with_unit(" ms")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),
            timeline_window_sec: FloatParam::new(
                "Timeline Window",
                timeline_window_sec,
                FloatRange::Linear {
                    min: 2.0,
                    max: 30.0,
                },
            )
            .with_step_size(0.5)
            .with_unit(" s")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),
            accidental_style: EnumParam::new("Accidentals", accidental_style),
            sync_transport: BoolParam::new("Sync Transport", false),
        }
    }

    #[cfg(test)]
    pub(crate) fn with_sync_transport(mut self) -> Self {
        self.sync_transport = BoolParam::new("Sync Transport", true);
        self
    }

    #[cfg(test)]
    pub(crate) fn with_test_values(
        noise_gate_db: f32,
        min_confidence: f32,
        a4_hz: f32,
        min_note_ms: f32,
        timeline_window_sec: f32,
        accidental_style: AccidentalStyleParam,
    ) -> Self {
        Self::new(
            noise_gate_db,
            min_confidence,
            a4_hz,
            min_note_ms,
            timeline_window_sec,
            accidental_style,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn param_ids_defaults_ranges_are_stable() {
        let params = NotefyParams::default();
        let map: HashMap<String, ParamPtr> = params
            .param_map()
            .into_iter()
            .map(|(id, ptr, _group)| (id, ptr))
            .collect();

        assert_eq!(map.len(), 7, "expected exactly 7 host parameters");

        // (id, display_name, default, min, max, unit)
        let float_specs = [
            ("noise_gate", "Noise Gate", -50.0f32, -80.0, -20.0, " dB"),
            ("min_confidence", "Min Confidence", 0.60, 0.30, 0.95, ""),
            ("a4_hz", "A4 Reference", 440.0, 415.0, 466.0, " Hz"),
            ("min_note_ms", "Min Note Duration", 40.0, 10.0, 200.0, " ms"),
            ("window_sec", "Timeline Window", 10.0, 2.0, 30.0, " s"),
        ];

        for (id, name, def, min, max, unit) in float_specs {
            let ptr = map
                .get(id)
                .unwrap_or_else(|| panic!("missing param id {id}"));
            unsafe {
                assert_eq!(ptr.name(), name, "name mismatch for {id}");
                assert_eq!(ptr.unit(), unit, "unit mismatch for {id}");
                assert!(
                    (ptr.default_plain_value() - def).abs() < 1e-4,
                    "default mismatch for {id}: got {}, expected {def}",
                    ptr.default_plain_value()
                );
                assert!(
                    (ptr.preview_plain(0.0) - min).abs() < 1e-4,
                    "min mismatch for {id}: got {}, expected {min}",
                    ptr.preview_plain(0.0)
                );
                assert!(
                    (ptr.preview_plain(1.0) - max).abs() < 1e-4,
                    "max mismatch for {id}: got {}, expected {max}",
                    ptr.preview_plain(1.0)
                );
            }
        }

        let acc_ptr = map.get("accidental").expect("missing param id accidental");
        unsafe {
            assert_eq!(acc_ptr.name(), "Accidentals");
            assert_eq!(acc_ptr.step_count(), Some(1));
            assert_eq!(acc_ptr.default_plain_value(), 0.0);
        }
        assert_eq!(
            params.accidental_style.value(),
            AccidentalStyleParam::Sharps
        );

        let sync_ptr = map
            .get("sync_transport")
            .expect("missing param id sync_transport");
        unsafe {
            assert_eq!(sync_ptr.name(), "Sync Transport");
            assert_eq!(sync_ptr.default_plain_value(), 0.0);
        }
        assert!(!params.sync_transport.value());
    }

    #[test]
    fn accidental_enum_roundtrip() {
        for style in [AccidentalStyle::Sharps, AccidentalStyle::Flats] {
            let param: AccidentalStyleParam = style.into();
            let back: AccidentalStyle = param.into();
            assert_eq!(back, style);
        }
    }

    #[test]
    fn params_state_roundtrip() {
        let src = NotefyParams {
            editor_state: EguiState::from_size(1200, 700),
            ..Default::default()
        };

        // Persistent fields (`editor-state`) round-trip through serialize_fields / deserialize_fields.
        let serialized = src.serialize_fields();
        let dst = NotefyParams::default();
        assert_eq!(dst.editor_state.size(), (900, 520));
        dst.deserialize_fields(&serialized);
        assert_eq!(dst.editor_state.size(), (1200, 700));

        // Parameter values round-trip cleanly through ParamPtr normalized & string APIs.
        let map: HashMap<String, ParamPtr> = dst
            .param_map()
            .into_iter()
            .map(|(id, ptr, _)| (id, ptr))
            .collect();
        let target_values = [
            ("noise_gate", -35.0f32),
            ("min_confidence", 0.75),
            ("a4_hz", 432.0),
            ("min_note_ms", 100.0),
            ("window_sec", 20.0),
            ("accidental", 1.0),     // Flats
            ("sync_transport", 1.0), // On
        ];
        for (id, plain) in target_values {
            let ptr = map[id];
            unsafe {
                let norm = ptr.preview_normalized(plain);
                let restored = ptr.preview_plain(norm);
                assert!(
                    (restored - plain).abs() < 1e-4,
                    "ParamPtr normalized round-trip failed for {id}: {plain} -> {norm} -> {restored}"
                );
                let text = ptr.normalized_value_to_string(norm, true);
                let parsed_norm = ptr
                    .string_to_normalized_value(&text)
                    .unwrap_or_else(|| panic!("string parse failed for {id}: '{text}'"));
                let parsed_plain = ptr.preview_plain(parsed_norm);
                assert!(
                    (parsed_plain - plain).abs() < 1e-4,
                    "ParamPtr string round-trip failed for {id}: '{text}' -> {parsed_plain}"
                );
            }
        }
    }
}
