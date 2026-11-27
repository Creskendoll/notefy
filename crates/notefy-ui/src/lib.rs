//! egui visualizer widgets for Notefy.
//!
//! This crate must not depend on `nih_plug`.

use notefy_dsp::{AccidentalStyle, NoteEvent, NoteInfo, PitchEstimate};
use std::time::Instant;

pub mod hud;
pub mod theme;
pub mod timeline;

/// Progress of an audio file being decoded/analyzed in the background.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadingProgress {
    /// Display name of the file (e.g. `"piano.wav"`).
    pub label: String,
    /// `None` while decoding; `Some(0.0..=1.0)` during note analysis.
    pub progress: Option<f32>,
}

/// Everything the visualizer needs for one frame.
pub struct VisualizerSnapshot<'a> {
    /// Latest frame, `Some` only if `is_voiced`.
    pub current_pitch: Option<PitchEstimate>,
    pub active_note: Option<NoteInfo>,
    /// All currently sounding notes, sorted ascending by `midi`. Empty when silent.
    pub active_notes: &'a [NoteInfo],
    /// Chronological; may include several concurrent active events.
    pub events: &'a [NoteEvent],
    /// Audio time of the playhead.
    pub now_sec: f64,
    pub sample_rate: f32,
    /// Labels use this.
    pub accidental_style: AccidentalStyle,
    /// Visible time span.
    pub window_sec: f32,
    /// Host transport sync (`sync_transport` parameter).
    pub follow_host: bool,
    /// Present while an opened or dragged-in audio file is being processed.
    pub loading: Option<LoadingProgress>,
}

/// An audio file dropped onto the window; the host decodes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DroppedAudio {
    pub name: String,
    pub path: Option<std::path::PathBuf>,
    pub bytes: Option<std::sync::Arc<[u8]>>,
}

impl DroppedAudio {
    fn from_file(file: egui::DroppedFile) -> Self {
        let name = if file.name.is_empty() {
            match file.path.as_deref().and_then(|p| p.file_name()) {
                Some(name) => name.to_string_lossy().into_owned(),
                None => "dropped_audio".to_owned(),
            }
        } else {
            file.name
        };
        Self {
            name,
            path: file.path,
            bytes: file.bytes,
        }
    }
}

/// Requests the host of the UI (plugin / preview) must apply.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UiActions {
    pub clear_history: bool,
    pub toggle_accidental_style: bool,
    pub export_midi: bool,
    /// Copy the board's notes to the clipboard as MIDI (host writes a temp `.mid`).
    pub copy_midi: bool,
    pub open_audio: bool,
    pub dropped_audio: Option<DroppedAudio>,
    /// Note block clicked on the timeline; the host auditions it.
    pub audition_note: Option<NoteEvent>,
    /// User clicked/dragged the playlist seek bar; the host seeks playback.
    pub seek_to_sec: Option<f64>,
    /// User right-clicked a completed note; the host removes it from its history.
    pub delete_note_id: Option<u64>,
    /// User clicked the top-bar `Follow Host` toggle; the host flips `sync_transport`.
    pub toggle_follow_host: bool,
}

pub(crate) struct NotefyViewState {
    pub(crate) view: (f32, f32),
    pub(crate) manual_view: bool,
    /// Opt-in compact confidence bar under the cents tuning bar.
    pub(crate) show_confidence_meter: bool,
    // Timeline navigation
    pub(crate) view_start_sec: f64,
    pub(crate) view_span_sec: f32,
    /// Follow the playhead (left-anchored until it passes the visible right edge).
    pub(crate) follow_live: bool,
    /// True while a primary drag started inside `ruler_canvas` is active.
    pub(crate) dragging_ruler: bool,
    /// Top-bar Auto-Focus camera toggle (default `true`).
    pub(crate) auto_focus: bool,
    // Last clicked event id + wall-clock time (200 ms highlight)
    pub(crate) last_clicked: Option<(u64, Instant)>,
    /// Canvas geometry painted last frame (tests can address note blocks precisely).
    #[cfg(test)]
    pub(crate) last_canvas_rect: egui::Rect,
    #[cfg(test)]
    pub(crate) last_ruler_rect: egui::Rect,
    #[cfg(test)]
    pub(crate) last_reset_seek_rect: egui::Rect,
    #[cfg(test)]
    pub(crate) last_offscreen_rects: timeline::OffscreenIndicatorRects,
}

impl NotefyViewState {
    fn new() -> Self {
        Self {
            view: theme::DEFAULT_VIEW_RANGE,
            manual_view: false,
            show_confidence_meter: false,
            view_start_sec: 0.0,
            view_span_sec: theme::DEFAULT_WINDOW_SEC,
            follow_live: true,
            dragging_ruler: false,
            auto_focus: true,
            last_clicked: None,
            #[cfg(test)]
            last_canvas_rect: egui::Rect::NOTHING,
            #[cfg(test)]
            last_ruler_rect: egui::Rect::NOTHING,
            #[cfg(test)]
            last_reset_seek_rect: egui::Rect::NOTHING,
            #[cfg(test)]
            last_offscreen_rects: timeline::OffscreenIndicatorRects::default(),
        }
    }
}

/// Rects of the top menu bar; empty unless the submenu is open.
#[derive(Clone, Copy)]
struct MenuRects {
    file: egui::Rect,
    open: egui::Rect,
    export: egui::Rect,
    copy_midi: egui::Rect,
    auto_focus: egui::Rect,
    follow_host: egui::Rect,
    clear: egui::Rect,
    accidental: egui::Rect,
    loading_bar: egui::Rect,
    loading_fill: egui::Rect,
}

impl MenuRects {
    const EMPTY: Self = Self {
        file: egui::Rect::NOTHING,
        open: egui::Rect::NOTHING,
        export: egui::Rect::NOTHING,
        copy_midi: egui::Rect::NOTHING,
        auto_focus: egui::Rect::NOTHING,
        follow_host: egui::Rect::NOTHING,
        clear: egui::Rect::NOTHING,
        accidental: egui::Rect::NOTHING,
        loading_bar: egui::Rect::NOTHING,
        loading_fill: egui::Rect::NOTHING,
    };
}

/// UI-local view state.
pub struct NotefyUi {
    state: NotefyViewState,
    #[cfg(test)]
    last_hud_rects: hud::HudButtonRects,
    #[cfg(test)]
    last_menu_rects: MenuRects,
    #[cfg(test)]
    last_render_now: f64,
}

impl NotefyUi {
    pub fn new() -> Self {
        Self {
            state: NotefyViewState::new(),
            #[cfg(test)]
            last_hud_rects: hud::HudButtonRects::default(),
            #[cfg(test)]
            last_menu_rects: MenuRects::EMPTY,
            #[cfg(test)]
            last_render_now: 0.0,
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, snapshot: &VisualizerSnapshot<'_>) -> UiActions {
        let dt = ui.input(|i| i.unstable_dt).clamp(0.0, 0.25);

        let mut actions = UiActions::default();
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);

        ui.vertical(|ui| {
            let menu_rects = draw_menu_bar(ui, snapshot, &mut self.state, &mut actions);
            #[cfg(test)]
            {
                self.last_menu_rects = menu_rects;
            }
            #[cfg(not(test))]
            let _ = menu_rects;

            #[cfg(not(test))]
            hud::show(ui, snapshot, self.state.show_confidence_meter);
            #[cfg(test)]
            {
                self.last_hud_rects =
                    hud::show_with_rects(ui, snapshot, self.state.show_confidence_meter);
            }

            // 1 px separator between HUD and timeline
            let avail_w = ui.available_width();
            if avail_w > 0.0 && ui.available_height() > 1.0 {
                let (sep_rect, _) =
                    ui.allocate_exact_size(egui::vec2(avail_w, 1.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(sep_rect, egui::CornerRadius::ZERO, theme::GRID);
            }

            let render_now = snapshot.now_sec;
            #[cfg(test)]
            {
                self.last_render_now = render_now;
            }
            timeline::show(ui, snapshot, &mut self.state, render_now, dt, &mut actions);
        });

        if let Some(file) = ui.ctx().input(|i| i.raw.dropped_files.first().cloned()) {
            actions.dropped_audio = Some(DroppedAudio::from_file(file));
        }

        actions
    }

    pub fn set_show_confidence_meter(&mut self, show: bool) {
        self.state.show_confidence_meter = show;
    }

    pub fn show_confidence_meter(&self) -> bool {
        self.state.show_confidence_meter
    }

    /// Whether the Auto-Focus camera follows the playhead and new notes.
    pub fn auto_focus(&self) -> bool {
        self.state.auto_focus
    }

    /// Enable/disable Auto-Focus; enabling also re-engages live follow and auto-framing.
    pub fn set_auto_focus(&mut self, enabled: bool) {
        self.state.auto_focus = enabled;
        if enabled {
            self.state.manual_view = false;
            self.state.follow_live = true;
        }
    }
}

/// Slim top menu bar with the `File` submenu (`Open Audio...`, `Export MIDI...`), the
/// `Follow Host` transport toggle and the `Auto-Focus` camera toggle.
fn draw_menu_bar(
    ui: &mut egui::Ui,
    snapshot: &VisualizerSnapshot<'_>,
    state: &mut NotefyViewState,
    actions: &mut UiActions,
) -> MenuRects {
    let mut rects = MenuRects::EMPTY;
    let width = ui.available_width();
    if width <= 0.0 || ui.available_height() <= 0.0 {
        return rects;
    }

    let (bar_rect, _) = ui.allocate_exact_size(
        egui::vec2(width, theme::MENU_BAR_HEIGHT),
        egui::Sense::hover(),
    );
    ui.painter()
        .rect_filled(bar_rect, egui::CornerRadius::ZERO, theme::PANEL_BG);

    ui.scope_builder(
        egui::UiBuilder::new().max_rect(bar_rect.shrink2(egui::vec2(10.0, 0.0))),
        |ui| {
            egui::menu::bar(ui, |ui| {
                // `menu::bar` zeroes button padding; restore a roomier top-bar look.
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 0.0);
                ui.spacing_mut().button_padding = egui::vec2(8.0, 2.0);

                let file = ui.menu_button("File", |ui| {
                    let open = ui.button("Open Audio...");
                    rects.open = open.rect;
                    if open.clicked() {
                        actions.open_audio = true;
                        ui.close_menu();
                    }
                    let export = ui.add_enabled(
                        !snapshot.events.is_empty(),
                        egui::Button::new("Export MIDI..."),
                    );
                    rects.export = export.rect;
                    if export.clicked() {
                        actions.export_midi = true;
                        ui.close_menu();
                    }
                    let copy = ui.add_enabled(
                        !snapshot.events.is_empty(),
                        egui::Button::new("Copy MIDI"),
                    );
                    rects.copy_midi = copy.rect;
                    if copy.clicked() {
                        actions.copy_midi = true;
                        ui.close_menu();
                    }
                });
                rects.file = file.response.rect;

                let fh = ui
                    .selectable_label(snapshot.follow_host, "Follow Host")
                    .on_hover_text(
                        "Sync recording with DAW transport; when off, auto-records on note input and stops after the configured silence timeout",
                    );
                rects.follow_host = fh.rect;
                if fh.clicked() {
                    actions.toggle_follow_host = true;
                }

                ui.separator();
                let auto_focus = ui
                    .selectable_label(state.auto_focus, "Auto-Focus")
                    .on_hover_text(
                        "Automatically pan and zoom camera to follow the seek bar and new notes",
                    );
                rects.auto_focus = auto_focus.rect;
                if auto_focus.clicked() {
                    state.auto_focus = !state.auto_focus;
                    if state.auto_focus {
                        state.manual_view = false;
                        state.follow_live = true;
                    }
                }

                let clear = ui
                    .button("Clear")
                    .on_hover_text("Erase all detected notes and unload the current clip");
                rects.clear = clear.rect;
                if clear.clicked() {
                    actions.clear_history = true;
                }

                let acc_label = match snapshot.accidental_style {
                    AccidentalStyle::Sharps => "#",
                    AccidentalStyle::Flats => "b",
                };
                let acc = ui
                    .button(egui::RichText::new(acc_label).strong())
                    .on_hover_text("Toggle sharps / flats");
                rects.accidental = acc.rect;
                if acc.clicked() {
                    actions.toggle_accidental_style = true;
                }

                let Some(loading) = &snapshot.loading else {
                    return;
                };
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let p = loading.progress.map_or(0.0, |raw| {
                        if raw.is_finite() {
                            raw.clamp(0.0, 1.0)
                        } else {
                            0.0
                        }
                    });
                    if loading.progress.is_some() {
                        let (bar_rect, _) =
                            ui.allocate_exact_size(egui::vec2(64.0, 6.0), egui::Sense::hover());
                        let fill_rect = egui::Rect::from_min_size(
                            bar_rect.min,
                            egui::vec2(bar_rect.width() * p, bar_rect.height()),
                        );
                        let painter = ui.painter();
                        painter.rect_filled(bar_rect, egui::CornerRadius::same(2), theme::BG);
                        if p > 0.0 {
                            painter.rect_filled(fill_rect, egui::CornerRadius::same(2), theme::ACCENT);
                        }
                        painter.rect_stroke(
                            bar_rect,
                            egui::CornerRadius::same(2),
                            egui::Stroke::new(1.0_f32, theme::GRID),
                            egui::StrokeKind::Inside,
                        );
                        rects.loading_bar = bar_rect;
                        rects.loading_fill = fill_rect;
                        ui.label(
                            egui::RichText::new(format!(
                                "{} {:.0}%",
                                loading.label,
                                p * 100.0
                            ))
                            .monospace()
                            .size(11.0)
                            .color(theme::TEXT_MUTED),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new(format!("Loading {}...", loading.label))
                                .monospace()
                                .size(11.0)
                                .color(theme::TEXT_MUTED),
                        );
                    }
                    ui.add(egui::Spinner::new().size(12.0));
                });
            });
        },
    );

    ui.painter().line_segment(
        [
            egui::Pos2::new(bar_rect.left(), bar_rect.bottom() - 0.5),
            egui::Pos2::new(bar_rect.right(), bar_rect.bottom() - 0.5),
        ],
        egui::Stroke::new(1.0_f32, theme::GRID),
    );

    rects
}

impl Default for NotefyUi {
    fn default() -> Self {
        Self::new()
    }
}

/// Dark theme; called once from the plugin `build` closure and from `preview.rs`.
pub fn apply_theme(ctx: &egui::Context) {
    theme::apply_theme(ctx);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn run_frame(
        ctx: &egui::Context,
        ui_state: &mut NotefyUi,
        snapshot: &VisualizerSnapshot<'_>,
        screen_rect: egui::Rect,
        events: Vec<egui::Event>,
    ) -> UiActions {
        run_frame_at(ctx, ui_state, snapshot, screen_rect, events, None)
    }

    fn run_frame_at(
        ctx: &egui::Context,
        ui_state: &mut NotefyUi,
        snapshot: &VisualizerSnapshot<'_>,
        screen_rect: egui::Rect,
        events: Vec<egui::Event>,
        time: Option<f64>,
    ) -> UiActions {
        let mut actions = UiActions::default();
        let raw = egui::RawInput {
            screen_rect: Some(screen_rect),
            time,
            events,
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    actions = ui_state.show(ui, snapshot);
                });
        });
        actions
    }

    fn click_at(
        ctx: &egui::Context,
        ui_state: &mut NotefyUi,
        snapshot: &VisualizerSnapshot<'_>,
        screen_rect: egui::Rect,
        pos: egui::Pos2,
    ) -> UiActions {
        // Move + press on frame A, release on frame B so egui registers a click.
        let _ = run_frame(
            ctx,
            ui_state,
            snapshot,
            screen_rect,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        run_frame(
            ctx,
            ui_state,
            snapshot,
            screen_rect,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        )
    }

    /// Like `run_frame_at` but also sets `RawInput::modifiers` (what real backends do alongside
    /// per-event modifiers), so Ctrl+wheel reaches egui's zoom channel and `i.modifiers`.
    fn run_frame_at_mods(
        ctx: &egui::Context,
        ui_state: &mut NotefyUi,
        snapshot: &VisualizerSnapshot<'_>,
        screen_rect: egui::Rect,
        events: Vec<egui::Event>,
        time: Option<f64>,
        modifiers: egui::Modifiers,
    ) -> UiActions {
        let mut actions = UiActions::default();
        let raw = egui::RawInput {
            screen_rect: Some(screen_rect),
            time,
            events,
            modifiers,
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    actions = ui_state.show(ui, snapshot);
                });
        });
        actions
    }

    /// Frame with drag-and-drop payloads (what `egui-winit` fills in on a real drop).
    fn run_frame_with_files(
        ctx: &egui::Context,
        ui_state: &mut NotefyUi,
        snapshot: &VisualizerSnapshot<'_>,
        screen_rect: egui::Rect,
        hovered: Vec<egui::HoveredFile>,
        dropped: Vec<egui::DroppedFile>,
    ) -> UiActions {
        let mut actions = UiActions::default();
        let raw = egui::RawInput {
            screen_rect: Some(screen_rect),
            hovered_files: hovered,
            dropped_files: dropped,
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    actions = ui_state.show(ui, snapshot);
                });
        });
        actions
    }

    fn base_snapshot(now_sec: f64) -> VisualizerSnapshot<'static> {
        VisualizerSnapshot {
            current_pitch: Some(PitchEstimate {
                frequency_hz: 440.76,
                confidence: 0.92,
                rms_db: -18.0,
                is_voiced: true,
                timestamp_samples: (now_sec * 48_000.0) as u64,
            }),
            active_note: Some(NoteInfo {
                midi: 69,
                name: "A",
                octave: 4,
                cents: 3.0,
            }),
            active_notes: &[],
            events: &[],
            now_sec,
            sample_rate: 48_000.0,
            accidental_style: AccidentalStyle::Sharps,
            window_sec: 10.0,
            follow_host: true,
            loading: None,
        }
    }

    #[test]
    fn double_click_restores_auto_framing() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui = NotefyUi::new();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
        let events = [NoteEvent {
            id: 1,
            midi: 60,
            start_sec: 8.0,
            end_sec: 10.0,
            avg_cents: 0.0,
            confidence: 0.9,
            is_active: true,
        }];
        let snapshot = VisualizerSnapshot {
            current_pitch: None,
            active_note: None,
            active_notes: &[],
            events: &events,
            now_sec: 10.0,
            sample_rate: 48_000.0,
            accidental_style: AccidentalStyle::Sharps,
            window_sec: 10.0,
            follow_host: true,
            loading: None,
        };

        let _ = run_frame(&ctx, &mut ui, &snapshot, rect, vec![]);
        ui.state.manual_view = true;
        ui.state.view = (21.0, 45.0);

        let pos = egui::pos2(500.0, 300.0);
        for (time, pressed) in [(1.0, true), (1.1, false), (1.2, true), (1.3, false)] {
            let _ = run_frame_at(
                &ctx,
                &mut ui,
                &snapshot,
                rect,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                Some(time),
            );
        }
        assert!(
            !ui.state.manual_view,
            "double-click must restore auto-framing"
        );

        for i in 0..60 {
            let _ = run_frame_at(
                &ctx,
                &mut ui,
                &snapshot,
                rect,
                vec![],
                Some(1.3 + (i + 1) as f64 / 60.0),
            );
        }

        let target = timeline::auto_frame((21.0, 45.0), &events, 10.0, 10.0, 1.0);
        assert!(
            (ui.state.view.0 - target.0).abs() < 0.5,
            "lo={} target={}",
            ui.state.view.0,
            target.0
        );
        assert!(
            (ui.state.view.1 - target.1).abs() < 0.5,
            "hi={} target={}",
            ui.state.view.1,
            target.1
        );
        assert!(ui.state.view.1 - ui.state.view.0 >= theme::MIN_VISIBLE_SEMITONES);
    }

    // Regression: real egui 0.31 Ctrl+wheel goes through the zoom channel (`zoom_delta`), not
    // `smooth_scroll_delta`. Drive actual MouseWheel events through the widget in both directions.
    #[test]
    fn ctrl_wheel_compresses_and_zooms_horizontal_timeline() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui = NotefyUi::new();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
        // Near the canvas right edge -> cursor-anchoring keeps the live edge ~fixed.
        let pos = egui::pos2(890.0, 300.0);
        let events = [NoteEvent {
            id: 1,
            midi: 60,
            start_sec: 85.0,
            end_sec: 95.0,
            avg_cents: 0.0,
            confidence: 0.9,
            is_active: true,
        }];
        let snapshot = VisualizerSnapshot {
            current_pitch: None,
            active_note: None,
            active_notes: &[],
            events: &events,
            now_sec: 100.0,
            sample_rate: 48_000.0,
            accidental_style: AccidentalStyle::Sharps,
            window_sec: 10.0,
            follow_host: true,
            loading: None,
        };

        let wheel = |delta_y: f32| {
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: egui::vec2(0.0, delta_y),
                    modifiers: egui::Modifiers::CTRL,
                },
            ]
        };
        let hover = || vec![egui::Event::PointerMoved(pos)];

        // Warm up: pointer over canvas, live view at [90, 100], span 10.
        let _ = run_frame_at_mods(
            &ctx,
            &mut ui,
            &snapshot,
            rect,
            hover(),
            Some(0.0),
            egui::Modifiers::NONE,
        );
        assert!((ui.state.view_span_sec - 10.0).abs() < 1e-3);
        assert!(ui.state.follow_live);
        let span0 = ui.state.view_span_sec;
        let end0 = ui.state.view_start_sec + span0 as f64;

        // Ctrl+wheel DOWN -> compress: span grows (more seconds, narrower blocks).
        let _ = run_frame_at_mods(
            &ctx,
            &mut ui,
            &snapshot,
            rect,
            wheel(-1.0),
            Some(0.05),
            egui::Modifiers::CTRL,
        );
        for i in 0..40 {
            let _ = run_frame_at_mods(
                &ctx,
                &mut ui,
                &snapshot,
                rect,
                hover(),
                Some(0.05 + (i + 1) as f64 / 60.0),
                egui::Modifiers::CTRL,
            );
        }
        let span1 = ui.state.view_span_sec;
        let end1 = ui.state.view_start_sec + span1 as f64;
        assert!(
            span1 > span0 + 0.2,
            "Ctrl+wheel down must compress (span grew): {span0} -> {span1}"
        );
        assert!(
            (end1 - end0).abs() < 0.15,
            "cursor anchoring keeps the live edge: {end0} -> {end1}"
        );
        assert!(!ui.state.follow_live, "manual zoom drops live-follow");

        // Ctrl+wheel UP -> zoom back in: span shrinks.
        let _ = run_frame_at_mods(
            &ctx,
            &mut ui,
            &snapshot,
            rect,
            wheel(1.0),
            Some(1.0),
            egui::Modifiers::CTRL,
        );
        for i in 0..40 {
            let _ = run_frame_at_mods(
                &ctx,
                &mut ui,
                &snapshot,
                rect,
                hover(),
                Some(1.0 + (i + 1) as f64 / 60.0),
                egui::Modifiers::CTRL,
            );
        }
        let span2 = ui.state.view_span_sec;
        let end2 = ui.state.view_start_sec + span2 as f64;
        assert!(
            span2 < span1 - 0.2,
            "Ctrl+wheel up must zoom in (span shrank): {span1} -> {span2}"
        );
        assert!(
            (end2 - end1).abs() < 0.2,
            "cursor anchoring keeps the live edge: {end1} -> {end2}"
        );

        // Vertical scale is untouched by horizontal zoom.
        assert_eq!(ui.state.view, (48.0, 72.0));
    }

    #[test]
    fn actions_are_one_frame_pulses() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui = NotefyUi::new();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
        let snap = base_snapshot(5.0);

        let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);

        // Click Clear (top bar)
        let clear_pos = ui.last_menu_rects.clear.center();
        let act = click_at(&ctx, &mut ui, &snap, rect, clear_pos);
        assert!(act.clear_history);
        assert!(!act.toggle_accidental_style);

        // Next frame without click must reset
        let next = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
        assert_eq!(next, UiActions::default());

        // Click #/b (top bar)
        let acc_pos = ui.last_menu_rects.accidental.center();
        let act = click_at(&ctx, &mut ui, &snap, rect, acc_pos);
        assert!(!act.clear_history);
        assert!(act.toggle_accidental_style);

        // Next frame without click must reset
        let next = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
        assert_eq!(next, UiActions::default());
    }

    #[test]
    fn dropped_file_populates_ui_actions() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui_state = NotefyUi::new();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
        let snap = base_snapshot(5.0);

        // Hovering only paints the overlay; nothing is emitted.
        let act = run_frame_with_files(
            &ctx,
            &mut ui_state,
            &snap,
            rect,
            vec![egui::HoveredFile::default()],
            vec![],
        );
        assert_eq!(act.dropped_audio, None);

        // Dropping forwards the file metadata; the name falls back to the path filename.
        let act = run_frame_with_files(
            &ctx,
            &mut ui_state,
            &snap,
            rect,
            vec![],
            vec![egui::DroppedFile {
                path: Some(std::path::PathBuf::from("test.wav")),
                ..Default::default()
            }],
        );
        let dropped = act.dropped_audio.expect("dropped_audio");
        assert_eq!(dropped.path, Some(std::path::PathBuf::from("test.wav")));
        assert_eq!(dropped.name, "test.wav");
        assert_eq!(dropped.bytes, None);

        // One-frame pulse: the next normal frame clears it.
        let act = run_frame(&ctx, &mut ui_state, &snap, rect, vec![]);
        assert_eq!(act.dropped_audio, None);
    }

    #[test]
    fn follow_host_button_emits_one_frame_toggle_pulse() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui_state = NotefyUi::new();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
        let snap = base_snapshot(5.0);

        let _ = run_frame(&ctx, &mut ui_state, &snap, rect, vec![]);
        let follow_host = ui_state.last_menu_rects.follow_host;
        assert!(follow_host.width() > 0.0, "Follow Host button must exist");

        let act = click_at(&ctx, &mut ui_state, &snap, rect, follow_host.center());
        assert!(act.toggle_follow_host);

        let next = run_frame(&ctx, &mut ui_state, &snap, rect, vec![]);
        assert!(!next.toggle_follow_host, "toggle is a one-frame pulse");
    }

    #[test]
    fn loading_indicator_renders_determinate_bar_and_clamps_hostile_values() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui_state = NotefyUi::new();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
        let menu_bar =
            egui::Rect::from_min_size(rect.min, egui::vec2(900.0, theme::MENU_BAR_HEIGHT));

        let frame = |ui_state: &mut NotefyUi, label: &str, progress: Option<f32>| {
            let snap = VisualizerSnapshot {
                loading: Some(LoadingProgress {
                    label: label.to_owned(),
                    progress,
                }),
                ..base_snapshot(5.0)
            };
            let _ = run_frame(&ctx, ui_state, &snap, rect, vec![]);
            ui_state.last_menu_rects
        };

        let rects = frame(&mut ui_state, "piano.wav", Some(0.5));
        let bar = rects.loading_bar;
        assert!(bar.width() >= 48.0, "bar too narrow: {}", bar.width());
        assert!(bar.height() >= 4.0, "bar too thin: {}", bar.height());
        assert!(
            bar.top() >= menu_bar.top()
                && bar.bottom() <= menu_bar.bottom()
                && bar.left() >= menu_bar.left()
                && bar.right() <= menu_bar.right(),
            "bar {bar:?} must sit inside the menu bar {menu_bar:?}"
        );
        assert!(
            (rects.loading_fill.width() - bar.width() * 0.5).abs() <= 1.0,
            "fill {} must be half of {}",
            rects.loading_fill.width(),
            bar.width()
        );

        for (progress, expected) in [(f32::NAN, 0.0), (-0.5, 0.0), (2.5, 1.0)] {
            let rects = frame(&mut ui_state, "hostile.wav", Some(progress));
            assert!(
                (rects.loading_fill.width() - rects.loading_bar.width() * expected).abs() <= 1.0,
                "progress {progress} must clamp fill to {expected} of the bar"
            );
        }

        // Indeterminate decoding: spinner and label only.
        assert_eq!(
            frame(&mut ui_state, "song.mp3", None).loading_bar,
            egui::Rect::NOTHING
        );

        // No loading: nothing painted.
        let snap = base_snapshot(5.0);
        let _ = run_frame(&ctx, &mut ui_state, &snap, rect, vec![]);
        assert_eq!(ui_state.last_menu_rects.loading_bar, egui::Rect::NOTHING);
    }

    /// Click the `File` button and return the open submenu's item rects.
    fn open_file_menu(
        ctx: &egui::Context,
        ui_state: &mut NotefyUi,
        snapshot: &VisualizerSnapshot<'_>,
        screen_rect: egui::Rect,
    ) -> MenuRects {
        let _ = run_frame(ctx, ui_state, snapshot, screen_rect, vec![]);
        // A previous disabled-item click can leave the menu open; close it first.
        if ui_state.last_menu_rects.open.width() > 0.0 {
            let file = ui_state.last_menu_rects.file;
            let _ = click_at(ctx, ui_state, snapshot, screen_rect, file.center());
            let _ = run_frame(ctx, ui_state, snapshot, screen_rect, vec![]);
        }
        let file = ui_state.last_menu_rects.file;
        assert!(file.width() > 0.0, "File button must be allocated");
        let _ = click_at(ctx, ui_state, snapshot, screen_rect, file.center());
        let _ = run_frame(ctx, ui_state, snapshot, screen_rect, vec![]);
        ui_state.last_menu_rects
    }

    #[test]
    fn file_menu_open_audio_emits_action() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui_state = NotefyUi::new();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
        let snap = base_snapshot(5.0);

        let menu = open_file_menu(&ctx, &mut ui_state, &snap, rect);
        assert!(menu.open.width() > 0.0, "Open Audio... item must exist");

        let act = click_at(&ctx, &mut ui_state, &snap, rect, menu.open.center());
        assert!(act.open_audio);
        assert!(!act.export_midi);

        // One-frame pulse.
        let next = run_frame(&ctx, &mut ui_state, &snap, rect, vec![]);
        assert!(!next.open_audio);
    }

    #[test]
    fn file_menu_export_midi_disabled_when_empty_and_enabled_with_events() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui_state = NotefyUi::new();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));

        // Empty history: the item renders but clicking it emits nothing.
        let empty = base_snapshot(5.0);
        let menu = open_file_menu(&ctx, &mut ui_state, &empty, rect);
        assert!(menu.export.width() > 0.0, "Export MIDI... item must exist");
        assert!(menu.copy_midi.width() > 0.0, "Copy MIDI item must exist");
        let act = click_at(&ctx, &mut ui_state, &empty, rect, menu.export.center());
        assert!(!act.export_midi);
        let menu = open_file_menu(&ctx, &mut ui_state, &empty, rect);
        let act = click_at(&ctx, &mut ui_state, &empty, rect, menu.copy_midi.center());
        assert!(!act.copy_midi, "Copy MIDI is disabled with no notes");

        // One event: the same item emits `export_midi`.
        let events = [NoteEvent {
            id: 1,
            midi: 60,
            start_sec: 4.0,
            end_sec: 5.0,
            avg_cents: 0.0,
            confidence: 0.9,
            is_active: false,
        }];
        let with_events = VisualizerSnapshot {
            events: &events,
            ..empty
        };
        let menu = open_file_menu(&ctx, &mut ui_state, &with_events, rect);
        let act = click_at(
            &ctx,
            &mut ui_state,
            &with_events,
            rect,
            menu.export.center(),
        );
        assert!(act.export_midi);
        assert!(!act.open_audio);

        // Copy MIDI becomes clickable too.
        let menu = open_file_menu(&ctx, &mut ui_state, &with_events, rect);
        let act = click_at(
            &ctx,
            &mut ui_state,
            &with_events,
            rect,
            menu.copy_midi.center(),
        );
        assert!(act.copy_midi);
        assert!(!act.export_midi);
        assert!(!act.open_audio);

        // One-frame pulse.
        let next = run_frame(&ctx, &mut ui_state, &with_events, rect, vec![]);
        assert!(!next.export_midi);
        assert!(!next.copy_midi);
    }

    #[test]
    fn clear_and_accidental_buttons_live_in_top_bar() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui_state = NotefyUi::new();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
        let snap = base_snapshot(5.0);

        let _ = run_frame(&ctx, &mut ui_state, &snap, rect, vec![]);
        let menu_bar =
            egui::Rect::from_min_size(rect.min, egui::vec2(900.0, theme::MENU_BAR_HEIGHT));
        let rects = ui_state.last_menu_rects;
        assert!(rects.clear.width() > 0.0, "Clear button must exist");
        assert!(rects.accidental.width() > 0.0, "#/b button must exist");
        assert!(menu_bar.contains_rect(rects.clear));
        assert!(menu_bar.contains_rect(rects.accidental));
        assert!(
            rects.clear.left() >= rects.auto_focus.right(),
            "top buttons must not overlap"
        );
        assert!(
            rects.accidental.left() >= rects.clear.right(),
            "top buttons must not overlap"
        );
    }

    #[test]
    fn confidence_meter_hidden_by_default_and_toggles_cleanly() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui = NotefyUi::new();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
        let snap = base_snapshot(5.0); // confidence 0.92

        assert!(!ui.show_confidence_meter());
        let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
        assert_eq!(ui.last_hud_rects.conf_bar, egui::Rect::NOTHING);
        assert_eq!(ui.last_hud_rects.conf_fill, egui::Rect::NOTHING);

        ui.set_show_confidence_meter(true);
        assert!(ui.show_confidence_meter());
        let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
        let bar = ui.last_hud_rects.conf_bar;
        let fill = ui.last_hud_rects.conf_fill;
        assert!(bar.width() > 0.0 && bar.height() > 0.0);
        assert!(
            (fill.width() - bar.width() * 0.92).abs() <= 1.0,
            "fill {} != 92% of {}",
            fill.width(),
            bar.width()
        );

        // Non-finite confidence must not panic and clamps to an empty fill.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut hostile = base_snapshot(5.0);
            if let Some(p) = hostile.current_pitch.as_mut() {
                p.confidence = bad;
            }
            let _ = run_frame(&ctx, &mut ui, &hostile, rect, vec![]);
            assert_eq!(ui.last_hud_rects.conf_fill.width(), 0.0);
        }
    }

    #[test]
    fn confidence_meter_fits_inside_hud_band_when_enabled() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui = NotefyUi::new();
        ui.set_show_confidence_meter(true);

        for (w, h) in [(900.0, 520.0), (480.0, 300.0)] {
            let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, h));
            let _ = run_frame(&ctx, &mut ui, &base_snapshot(5.0), rect, vec![]);
            let hud = egui::Rect::from_min_size(
                egui::Pos2::new(0.0, theme::MENU_BAR_HEIGHT),
                egui::vec2(w, theme::HUD_HEIGHT),
            );
            let r = ui.last_hud_rects;
            assert!(
                r.conf_bar.height() >= 4.0,
                "track too thin: {:?}",
                r.conf_bar
            );
            assert!(
                hud.contains_rect(r.conf_bar),
                "meter {:?} clipped by HUD {hud:?}",
                r.conf_bar
            );
            assert!(
                r.conf_bar.top() > hud.center().y,
                "meter must sit below the tuning track"
            );
            assert_eq!(r.conf_fill.min, r.conf_bar.min);
            assert!((r.conf_fill.height() - r.conf_bar.height()).abs() < 1e-4);
            assert!(
                (r.conf_fill.width() - r.conf_bar.width() * 0.92).abs() <= 1.0,
                "fill {} != 92% of {}",
                r.conf_fill.width(),
                r.conf_bar.width()
            );
        }

        // 0% confidence still shows the track (it gets a border); only the fill is empty.
        let mut quiet = base_snapshot(5.0);
        if let Some(p) = quiet.current_pitch.as_mut() {
            p.confidence = 0.0;
        }
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
        let _ = run_frame(&ctx, &mut ui, &quiet, rect, vec![]);
        let r = ui.last_hud_rects;
        assert!(r.conf_bar.width() > 0.0 && r.conf_bar.height() > 0.0);
        assert_eq!(r.conf_fill.width(), 0.0);
    }

    /// One note block (id 7, A4) at 4..6 s.
    fn note_events() -> [NoteEvent; 1] {
        [NoteEvent {
            id: 7,
            midi: 69,
            start_sec: 4.0,
            end_sec: 6.0,
            avg_cents: 0.0,
            confidence: 0.9,
            is_active: false,
        }]
    }

    /// Snapshot at `now = 10 s` with a 10 s window (view [0,10] s).
    fn note_snapshot(events: &[NoteEvent]) -> VisualizerSnapshot<'_> {
        VisualizerSnapshot {
            current_pitch: None,
            active_note: None,
            active_notes: &[],
            events,
            now_sec: 10.0,
            sample_rate: 48_000.0,
            accidental_style: AccidentalStyle::Sharps,
            window_sec: 10.0,
            follow_host: true,
            loading: None,
        }
    }

    #[test]
    fn clicking_note_block_emits_audition_note() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui = NotefyUi::new();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
        let events = note_events();
        let snapshot = note_snapshot(&events);

        // Warm up, then pin the viewport so block geometry is deterministic.
        let _ = run_frame(&ctx, &mut ui, &snapshot, rect, vec![]);
        let canvas = ui.state.last_canvas_rect;
        assert!(canvas.width() > 0.0 && canvas.height() > 0.0);
        ui.state.auto_focus = false;
        ui.state.follow_live = false;
        ui.state.manual_view = true;
        ui.state.view = (48.0, 72.0);
        ui.state.view_span_sec = 10.0;
        ui.state.view_start_sec = 0.0;

        let pos = egui::pos2(
            timeline::time_to_x(5.0, 10.0, 10.0, canvas),
            timeline::midi_to_y(69.0, 48.0, 72.0, canvas),
        );
        assert_eq!(
            timeline::hit_test(&events, pos, 10.0, 10.0, 48.0, 72.0, canvas),
            Some(0),
            "test point must be inside the drawn block"
        );

        let act = click_at(&ctx, &mut ui, &snapshot, rect, pos);
        let clicked = act.audition_note.expect("audition_note must be emitted");
        assert_eq!(clicked.id, 7);
        assert_eq!(clicked.midi, 69);
        assert!(
            ui.state.last_clicked.is_some_and(|(id, _)| id == 7),
            "clicked note must be recorded for the highlight"
        );

        // One-frame pulse.
        let next = run_frame(&ctx, &mut ui, &snapshot, rect, vec![]);
        assert!(next.audition_note.is_none());
    }

    #[test]
    fn clicking_empty_canvas_emits_none() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui = NotefyUi::new();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
        let events = note_events();
        let snapshot = note_snapshot(&events);

        let _ = run_frame(&ctx, &mut ui, &snapshot, rect, vec![]);
        let canvas = ui.state.last_canvas_rect;
        ui.state.auto_focus = false;
        ui.state.follow_live = false;
        ui.state.manual_view = true;
        ui.state.view = (48.0, 72.0);
        ui.state.view_span_sec = 10.0;
        ui.state.view_start_sec = 0.0;

        let pos = egui::pos2(
            timeline::time_to_x(1.0, 10.0, 10.0, canvas),
            timeline::midi_to_y(69.0, 48.0, 72.0, canvas),
        );
        assert_eq!(
            timeline::hit_test(&events, pos, 10.0, 10.0, 48.0, 72.0, canvas),
            None,
            "test point must be empty canvas"
        );

        let act = click_at(&ctx, &mut ui, &snapshot, rect, pos);
        assert!(act.audition_note.is_none());
        assert!(ui.state.last_clicked.is_none());
    }

    #[test]
    fn middle_drag_over_note_does_not_emit_audition_note() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui = NotefyUi::new();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
        let events = note_events();
        let snapshot = note_snapshot(&events);
        let _ = run_frame(&ctx, &mut ui, &snapshot, rect, vec![]);
        let canvas = ui.state.last_canvas_rect;

        let start = egui::pos2(
            timeline::time_to_x(5.0, 10.0, 10.0, canvas),
            timeline::midi_to_y(69.0, 48.0, 72.0, canvas),
        );
        let end = start + egui::vec2(40.0, 0.0);
        let middle = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Middle,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let _ = run_frame(
            &ctx,
            &mut ui,
            &snapshot,
            rect,
            vec![egui::Event::PointerMoved(start), middle(start, true)],
        );
        let act = run_frame(
            &ctx,
            &mut ui,
            &snapshot,
            rect,
            vec![egui::Event::PointerMoved(end), middle(end, false)],
        );
        assert!(act.audition_note.is_none());
    }

    #[test]
    fn right_click_and_right_drag_delete_notes_while_ctrl_right_click_zooms() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui = NotefyUi::new();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
        let events = note_events();
        let snapshot = note_snapshot(&events);

        let _ = run_frame(&ctx, &mut ui, &snapshot, rect, vec![]);
        let canvas = ui.state.last_canvas_rect;
        ui.state.auto_focus = false;
        ui.state.follow_live = false;
        ui.state.manual_view = true;
        ui.state.view = (48.0, 72.0);
        ui.state.view_span_sec = 10.0;
        ui.state.view_start_sec = 0.0;

        let on_note = egui::pos2(
            timeline::time_to_x(5.0, 10.0, 10.0, canvas),
            timeline::midi_to_y(69.0, 48.0, 72.0, canvas),
        );
        let empty = egui::pos2(
            timeline::time_to_x(1.0, 10.0, 10.0, canvas),
            timeline::midi_to_y(69.0, 48.0, 72.0, canvas),
        );
        let secondary = |pos, pressed, modifiers| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers,
        };

        // Plain right-click deletes the completed note under the pointer.
        let press = run_frame(
            &ctx,
            &mut ui,
            &snapshot,
            rect,
            vec![
                egui::Event::PointerMoved(on_note),
                secondary(on_note, true, egui::Modifiers::NONE),
            ],
        );
        assert_eq!(press.delete_note_id, Some(7));
        let release = run_frame(
            &ctx,
            &mut ui,
            &snapshot,
            rect,
            vec![secondary(on_note, false, egui::Modifiers::NONE)],
        );
        assert!(release.delete_note_id.is_none(), "one-frame pulse");

        // Right-drag from empty space onto the note also deletes it.
        let _ = run_frame(
            &ctx,
            &mut ui,
            &snapshot,
            rect,
            vec![
                egui::Event::PointerMoved(empty),
                secondary(empty, true, egui::Modifiers::NONE),
            ],
        );
        let drag = run_frame(
            &ctx,
            &mut ui,
            &snapshot,
            rect,
            vec![egui::Event::PointerMoved(on_note)],
        );
        assert_eq!(drag.delete_note_id, Some(7));
        let _ = run_frame(
            &ctx,
            &mut ui,
            &snapshot,
            rect,
            vec![secondary(on_note, false, egui::Modifiers::NONE)],
        );

        // Ctrl + Right-Click still zooms to fit and never deletes.
        let _ = run_frame_at_mods(
            &ctx,
            &mut ui,
            &snapshot,
            rect,
            vec![
                egui::Event::PointerMoved(on_note),
                secondary(on_note, true, egui::Modifiers::CTRL),
            ],
            Some(1.0),
            egui::Modifiers::CTRL,
        );
        let zoomed = run_frame_at_mods(
            &ctx,
            &mut ui,
            &snapshot,
            rect,
            vec![secondary(on_note, false, egui::Modifiers::CTRL)],
            Some(1.1),
            egui::Modifiers::CTRL,
        );
        assert!(
            zoomed.delete_note_id.is_none(),
            "Ctrl+right-click must zoom"
        );
        assert!(!ui.state.follow_live);
        assert!(
            (ui.state.view_span_sec - 2.2).abs() < 0.01,
            "span {}",
            ui.state.view_span_sec
        );
        assert!(
            (ui.state.view.0 - 65.0).abs() < 0.01,
            "view {:?}",
            ui.state.view
        );
    }

    const CHORD: [NoteInfo; 3] = [
        NoteInfo {
            midi: 60,
            name: "C",
            octave: 4,
            cents: -2.0,
        },
        NoteInfo {
            midi: 64,
            name: "E",
            octave: 4,
            cents: 3.0,
        },
        NoteInfo {
            midi: 67,
            name: "G",
            octave: 4,
            cents: -4.0,
        },
    ];

    #[test]
    fn hud_renders_multiple_active_notes_without_panic() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui = NotefyUi::new();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
        let snap = VisualizerSnapshot {
            active_note: Some(CHORD[0]),
            active_notes: &CHORD,
            ..base_snapshot(5.0)
        };

        let act = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
        assert_eq!(act, UiActions::default(), "pills are display-only");
        let hud = egui::Rect::from_min_size(
            egui::Pos2::new(0.0, theme::MENU_BAR_HEIGHT),
            egui::vec2(900.0, theme::HUD_HEIGHT),
        );
        let pills = ui.last_hud_rects.pills;
        assert!(
            pills.width() > 0.0 && pills.height() > 0.0,
            "chord badges must be painted: {pills:?}"
        );
        assert!(
            hud.contains_rect(pills),
            "pills {pills:?} clipped by {hud:?}"
        );
    }

    #[test]
    fn hud_single_note_fallback() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui = NotefyUi::new();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));

        // Primary note missing: the HUD falls back to `active_notes[0]` with no badge strip.
        let one = VisualizerSnapshot {
            active_note: None,
            active_notes: &CHORD[..1],
            ..base_snapshot(5.0)
        };
        let _ = run_frame(&ctx, &mut ui, &one, rect, vec![]);
        assert_eq!(ui.last_hud_rects.pills, egui::Rect::NOTHING);

        // Silent: unchanged monophonic layout.
        let none = VisualizerSnapshot {
            active_note: None,
            active_notes: &[],
            ..base_snapshot(5.0)
        };
        let _ = run_frame(&ctx, &mut ui, &none, rect, vec![]);
        assert_eq!(ui.last_hud_rects.pills, egui::Rect::NOTHING);
    }

    #[test]
    fn show_survives_hostile_snapshots() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui = NotefyUi::new();
        let normal_rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
        let zero_rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(0.0, 0.0));

        // 1. Empty snapshot + zero-size rect
        let empty = VisualizerSnapshot {
            current_pitch: None,
            active_note: None,
            active_notes: &[],
            events: &[],
            now_sec: 0.0,
            sample_rate: 0.0,
            accidental_style: AccidentalStyle::Sharps,
            window_sec: 0.0,
            follow_host: true,
            loading: None,
        };
        let _ = run_frame(&ctx, &mut ui, &empty, zero_rect, vec![]);
        let _ = run_frame(&ctx, &mut ui, &empty, normal_rect, vec![]);

        // 2. NaN / inf / end < start / out-of-range MIDI / negative window & sample_rate
        let hostile_events = [
            NoteEvent {
                id: 1,
                midi: 0,
                start_sec: f64::NAN,
                end_sec: f64::INFINITY,
                avg_cents: f32::NAN,
                confidence: f32::NEG_INFINITY,
                is_active: false,
            },
            NoteEvent {
                id: 2,
                midi: 200,
                start_sec: 8.0,
                end_sec: 3.0, // end < start
                avg_cents: f32::INFINITY,
                confidence: 2.5,
                is_active: false,
            },
            NoteEvent {
                id: 3,
                midi: 127,
                start_sec: f64::NEG_INFINITY,
                end_sec: 5.0,
                avg_cents: -999.0,
                confidence: -1.0,
                is_active: true,
            },
        ];
        let hostile = VisualizerSnapshot {
            current_pitch: Some(PitchEstimate {
                frequency_hz: f32::NAN,
                confidence: f32::INFINITY,
                rms_db: f32::NEG_INFINITY,
                is_voiced: true,
                timestamp_samples: u64::MAX,
            }),
            active_note: Some(NoteInfo {
                midi: 200,
                name: "C",
                octave: 9,
                cents: f32::NAN,
            }),
            active_notes: &[],
            events: &hostile_events,
            now_sec: f64::NAN,
            sample_rate: -48_000.0,
            accidental_style: AccidentalStyle::Flats,
            window_sec: -10.0,
            follow_host: true,
            loading: None,
        };
        let _ = run_frame(&ctx, &mut ui, &hostile, normal_rect, vec![]);

        // 3. 100,000 chronological events + NaN window/time resilience & budget
        let mut huge = Vec::with_capacity(100_000);
        for i in 0..100_000u64 {
            let start = i as f64 * 0.25;
            huge.push(NoteEvent {
                id: i + 1,
                midi: (21 + (i % 88)) as u8,
                start_sec: start,
                end_sec: start + 0.20,
                avg_cents: ((i % 21) as f32) - 10.0,
                confidence: 0.9,
                is_active: i == 99_999,
            });
        }
        let huge_snap = VisualizerSnapshot {
            current_pitch: None,
            active_note: None,
            active_notes: &[],
            events: &huge,
            now_sec: 25_000.0,
            sample_rate: 48_000.0,
            accidental_style: AccidentalStyle::Sharps,
            window_sec: 10.0,
            follow_host: true,
            loading: None,
        };
        let t0 = Instant::now();
        let _ = run_frame(&ctx, &mut ui, &huge_snap, normal_rect, vec![]);
        let elapsed = t0.elapsed();
        // Generous ceiling in debug builds; release budget (< 100 ms) is checked easily too.
        let budget_ms = if cfg!(debug_assertions) { 500 } else { 100 };
        assert!(
            elapsed.as_millis() < budget_ms,
            "100k-event frame took {elapsed:?} (budget {budget_ms} ms)"
        );
    }

    // ---- timeline UX: seek drag, reset button, off-screen badges, auto-focus ----

    #[test]
    fn ruler_drag_continues_outside_ruler_row_and_clamps() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui = NotefyUi::new();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
        let snap = note_snapshot(&[]);

        let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
        ui.state.auto_focus = false;
        ui.state.follow_live = false;
        ui.state.view_start_sec = 0.0;
        ui.state.view_span_sec = 10.0;
        let _ = run_frame_at(&ctx, &mut ui, &snap, rect, vec![], Some(0.1));
        let ruler = ui.state.last_ruler_rect;
        assert!(ruler.width() > 0.0);

        let primary = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let start = egui::pos2(ruler.left() + 0.25 * ruler.width(), ruler.center().y);
        let below = egui::pos2(ruler.left() + 0.75 * ruler.width(), ruler.bottom() + 120.0);
        let _ = run_frame_at(
            &ctx,
            &mut ui,
            &snap,
            rect,
            vec![egui::Event::PointerMoved(start), primary(start, true)],
            Some(1.0),
        );
        let act = run_frame_at(
            &ctx,
            &mut ui,
            &snap,
            rect,
            vec![egui::Event::PointerMoved(below)],
            Some(1.1),
        );
        let t = act
            .seek_to_sec
            .expect("drag below the ruler row must keep scrubbing");
        assert!((t - 7.5).abs() <= 0.05, "seek {t}");

        // Dragging past the left edge clamps to view_start (>= 0).
        let left = egui::pos2(ruler.left() - 40.0, ruler.bottom() + 80.0);
        let act = run_frame_at(
            &ctx,
            &mut ui,
            &snap,
            rect,
            vec![egui::Event::PointerMoved(left)],
            Some(1.2),
        );
        let t = act
            .seek_to_sec
            .expect("drag past the left edge must keep scrubbing");
        assert!(t.is_finite());
        assert!((t - ui.state.view_start_sec).abs() < 1e-6, "seek {t}");
        let _ = run_frame_at(
            &ctx,
            &mut ui,
            &snap,
            rect,
            vec![primary(left, false)],
            Some(1.3),
        );

        // A primary drag starting on the note canvas does not seek.
        let canvas = ui.state.last_canvas_rect;
        let c_start = egui::pos2(canvas.left() + 0.2 * canvas.width(), canvas.center().y);
        let c_end = egui::pos2(canvas.left() + 0.4 * canvas.width(), canvas.center().y);
        let _ = run_frame_at(
            &ctx,
            &mut ui,
            &snap,
            rect,
            vec![egui::Event::PointerMoved(c_start), primary(c_start, true)],
            Some(2.0),
        );
        let act = run_frame_at(
            &ctx,
            &mut ui,
            &snap,
            rect,
            vec![egui::Event::PointerMoved(c_end)],
            Some(2.1),
        );
        assert!(act.seek_to_sec.is_none(), "canvas drag must not seek");
    }

    #[test]
    fn reset_seek_button_emits_zero_and_scrolls_to_start() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui = NotefyUi::new();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
        let snap = VisualizerSnapshot {
            now_sec: 25.0,
            ..note_snapshot(&[])
        };

        let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
        ui.state.auto_focus = false;
        ui.state.follow_live = false;
        ui.state.view_start_sec = 15.0;
        ui.state.view_span_sec = 10.0;
        let _ = run_frame_at(&ctx, &mut ui, &snap, rect, vec![], Some(0.1));
        assert_eq!(ui.state.view_start_sec, 15.0);

        let reset = ui.state.last_reset_seek_rect;
        assert!(
            reset.width() > 0.0 && reset.height() > 0.0,
            "|< button must be drawn in the ruler gutter: {reset:?}"
        );
        let ruler = ui.state.last_ruler_rect;
        assert!(
            ruler.left() - reset.right() >= 1.0
                && reset.top() - ruler.top() >= 1.0
                && ruler.bottom() - reset.bottom() >= 1.0,
            "|< button must keep a margin inside the gutter corner: reset={reset:?} ruler={ruler:?}"
        );

        let act = click_at(&ctx, &mut ui, &snap, rect, reset.center());
        assert_eq!(act.seek_to_sec, Some(0.0));
        assert_eq!(ui.state.view_start_sec, 0.0);
    }

    #[test]
    fn offscreen_indicator_renders_and_click_jumps_to_note() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui = NotefyUi::new();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
        let notes = [NoteInfo {
            midi: 84,
            name: "C",
            octave: 6,
            cents: 0.0,
        }];
        let snap = VisualizerSnapshot {
            active_note: Some(notes[0]),
            active_notes: &notes,
            ..note_snapshot(&[])
        };

        let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
        ui.state.auto_focus = false;
        ui.state.follow_live = false;
        ui.state.manual_view = true;
        ui.state.view = (48.0, 72.0);
        ui.state.view_span_sec = 10.0;
        ui.state.view_start_sec = 0.0;
        let _ = run_frame_at(&ctx, &mut ui, &snap, rect, vec![], Some(0.1));

        let above = ui.state.last_offscreen_rects.above;
        assert!(
            above.width() > 0.0 && above.height() > 0.0,
            "C6 badge must render above the C3..C5 view: {above:?}"
        );
        assert!(ui.state.last_canvas_rect.contains_rect(above));
        assert!(84.0 > ui.state.view.1);

        let act = click_at(&ctx, &mut ui, &snap, rect, above.center());
        assert!(act.audition_note.is_none(), "badge click must not audition");
        assert!(
            ui.state.view.0 <= 84.0 && ui.state.view.1 >= 84.0,
            "click must reveal C6: {:?}",
            ui.state.view
        );
    }

    #[test]
    fn auto_focus_top_bar_button_toggles_and_manual_scroll_disables_it() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui = NotefyUi::new();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
        let snap = note_snapshot(&[]);

        let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
        assert!(ui.auto_focus());
        let af = ui.last_menu_rects.auto_focus;
        assert!(
            af.width() > 0.0 && af.height() > 0.0,
            "Auto-Focus toggle must be in the top bar: {af:?}"
        );

        // Plain wheel over the canvas is manual navigation -> Auto-Focus off.
        let pos = ui.state.last_canvas_rect.center();
        for i in 0..3 {
            let _ = run_frame_at_mods(
                &ctx,
                &mut ui,
                &snap,
                rect,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Line,
                        delta: egui::vec2(0.0, -1.0),
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                Some(0.1 + i as f64 / 60.0),
                egui::Modifiers::NONE,
            );
        }
        assert!(!ui.auto_focus(), "manual scroll must disable Auto-Focus");

        // Toggling it back on re-engages live follow and auto-framing.
        ui.state.manual_view = true;
        ui.state.follow_live = false;
        let act = click_at(&ctx, &mut ui, &snap, rect, af.center());
        assert_eq!(act, UiActions::default(), "toggle is UI-local");
        assert!(ui.auto_focus());
        assert!(!ui.state.manual_view);
        assert!(ui.state.follow_live);
    }
}
