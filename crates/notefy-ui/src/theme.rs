//! Dark theme, palette, and layout constants for Notefy UI.

use egui::{Color32, CornerRadius, Stroke, Visuals};

// Palette
pub const BG: Color32 = Color32::from_rgb(0x14, 0x16, 0x1A);
pub const PANEL_BG: Color32 = Color32::from_rgb(0x1B, 0x1E, 0x24);
pub const BLACK_KEY_ROW: Color32 = Color32::from_rgb(0x0F, 0x11, 0x15);
pub const GRID: Color32 = Color32::from_rgb(0x26, 0x2A, 0x31);
pub const OCTAVE_LINE: Color32 = Color32::from_rgb(0x3A, 0x40, 0x4A);
pub const TEXT: Color32 = Color32::from_rgb(0xE6, 0xE8, 0xEB);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x8E, 0x95, 0xA2);
pub const BLOCK_LABEL_TEXT: Color32 = Color32::from_rgb(0x10, 0x12, 0x16);
pub const ACCENT: Color32 = Color32::from_rgb(0x4F, 0xC3, 0xF7);
pub const ACTIVE_NOTE: Color32 = Color32::from_rgb(0xFF, 0xB7, 0x4D);

pub const TUNE_GREEN: Color32 = Color32::from_rgb(0x4C, 0xCF, 0x70);
pub const TUNE_AMBER: Color32 = Color32::from_rgb(0xFF, 0xB7, 0x4D);
pub const TUNE_RED: Color32 = Color32::from_rgb(0xEF, 0x53, 0x50);
/// Button fills: `ACCENT` / `TUNE_RED` blended (35%) into the inactive button bg.
pub const BTN_PRIMARY_BG: Color32 = Color32::from_rgb(0x32, 0x5E, 0x76);
pub const BTN_DESTRUCTIVE_BG: Color32 = Color32::from_rgb(0x6A, 0x36, 0x3B);
/// Dark amber tint behind the pending re-analysis warning banner.
pub const WARNING_BANNER_BG: Color32 = Color32::from_rgb(0x3B, 0x2F, 0x17);
/// Translucent drop-zone overlay tint (premultiplied accent @ 16% alpha).
pub const DROP_OVERLAY: Color32 = Color32::from_rgba_premultiplied(0x0C, 0x1E, 0x27, 0x28);

// Layout & geometry constants
pub const MENU_BAR_HEIGHT: f32 = 24.0;
pub const RULER_HEIGHT: f32 = 22.0;
pub const HUD_HEIGHT: f32 = 120.0;
pub const GUTTER_WIDTH: f32 = 56.0;
pub const PIANO_HEADER_HEIGHT: f32 = 24.0;
pub const BLOCK_ROUNDING: u8 = 3;
pub const BLOCK_HEIGHT_FRAC: f32 = 0.8;
pub const MIN_BLOCK_WIDTH: f32 = 2.0;
pub const MIN_LABEL_WIDTH: f32 = 28.0;

// Pitch / time defaults
pub const DEFAULT_WINDOW_SEC: f32 = 10.0;
// FL Studio-style navigation
pub const MIN_WINDOW_SEC: f32 = 0.5;
pub const MAX_WINDOW_SEC: f32 = 3600.0;
pub const AUTO_FRAME_MIN_SEMITONES: f32 = 24.0; // auto-frame min span (MIN_VISIBLE_SEMITONES=8 for manual zoom)
pub const H_ZOOM_IN_FACTOR: f32 = 0.85;
pub const H_ZOOM_OUT_FACTOR: f32 = 1.18;
pub const H_SCROLL_FRACTION: f64 = 0.10;
pub const SCROLLBAR_HEIGHT: f32 = 12.0;
pub const TAB_PANEL_HEIGHT: f32 = 148.0;
pub const TAB_MIN_PANEL_HEIGHT: f32 = 48.0;
pub const TAB_HEADER_HEIGHT: f32 = 24.0;
pub const TAB_MAX_HEIGHT_FRAC: f32 = 0.60;
pub const TAB_SPLITTER_HIT_HEIGHT: f32 = 6.0;
pub const TAB_BADGE_MIN_WIDTH: f32 = 18.0;
pub const TAB_BADGE_HEIGHT: f32 = 15.0;
pub const MIDI_MIN: f32 = 21.0; // A0
pub const MIDI_MAX: f32 = 108.0; // C8
pub const MIN_VISIBLE_SEMITONES: f32 = 8.0; // lowered for vertical zoom
pub const MAX_VISIBLE_SEMITONES: f32 = MIDI_MAX - MIDI_MIN; // 87.0
pub const DEFAULT_VIEW_RANGE: (f32, f32) = (48.0, 72.0); // C3..=C5
pub const AUTO_FRAME_PAD: f32 = 2.0;
pub const AUTO_FRAME_TAU: f32 = 0.15;
pub const SCROLL_PX_PER_SEMITONE: f32 = 40.0;

/// 12-colour pitch-class wheel (saturation 55%, value 85%, alpha 85%).
pub(crate) fn pitch_class_color(midi: u8) -> Color32 {
    let hue = (midi % 12) as f32 / 12.0;
    egui::ecolor::Hsva::new(hue, 0.55, 0.85, 0.85).into()
}

/// Full-brightness, opaque pitch-class colour for notes actively being recorded.
pub(crate) fn active_pitch_class_color(midi: u8) -> Color32 {
    let hue = (midi % 12) as f32 / 12.0;
    egui::ecolor::Hsva::new(hue, 0.55, 1.0, 1.0).into()
}

/// Apply Notefy's high-contrast dark theme (suitable for FL Studio).
pub fn apply_theme(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = BG;
    visuals.extreme_bg_color = BLACK_KEY_ROW;
    visuals.faint_bg_color = PANEL_BG;
    visuals.override_text_color = Some(TEXT);
    visuals.selection.bg_fill = ACCENT.gamma_multiply(0.35);
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.window_stroke = Stroke::new(1.0_f32, GRID);
    visuals.window_corner_radius = CornerRadius::same(4);

    let rounding = CornerRadius::same(4);
    visuals.widgets.noninteractive.bg_fill = PANEL_BG;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, GRID);
    visuals.widgets.noninteractive.corner_radius = rounding;

    visuals.widgets.inactive.bg_fill = Color32::from_rgb(0x23, 0x27, 0x30);
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(0x23, 0x27, 0x30);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, GRID);
    visuals.widgets.inactive.corner_radius = rounding;

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(0x2D, 0x33, 0x40);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x2D, 0x33, 0x40);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.hovered.corner_radius = rounding;

    visuals.widgets.active.bg_fill = ACCENT.gamma_multiply(0.4);
    visuals.widgets.active.weak_bg_fill = ACCENT.gamma_multiply(0.4);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.active.corner_radius = rounding;

    ctx.set_visuals(visuals);

    ctx.style_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(8.0, 4.0);
    });
}
