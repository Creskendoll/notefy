//! egui visualizer widgets for Notefy.
//!
//! This crate must not depend on `nih_plug` (see `openspec/CONTRACTS.md` §1).

use notefy_dsp::{AccidentalStyle, NoteEvent, NoteInfo, PitchEstimate};
use std::time::Instant;

pub mod hud;
pub mod theme;
pub mod timeline;

/// Everything the visualizer needs for one frame.
pub struct VisualizerSnapshot<'a> {
    /// Latest frame, `Some` only if `is_voiced`.
    pub current_pitch: Option<PitchEstimate>,
    pub active_note: Option<NoteInfo>,
    /// Chronological; includes the active event as the last element.
    pub events: &'a [NoteEvent],
    /// Audio time of the playhead (right edge of the timeline).
    pub now_sec: f64,
    pub sample_rate: f32,
    /// Labels use this.
    pub accidental_style: AccidentalStyle,
    /// Visible time span; p3a turns this into a parameter.
    pub window_sec: f32,
}

/// An audio file dropped onto the window (`p5c` decodes it; this crate never touches bytes).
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
    pub open_audio: bool,
    pub dropped_audio: Option<DroppedAudio>,
    /// Note block clicked on the timeline (`p6a`); the host auditions it.
    pub audition_note: Option<NoteEvent>,
}

pub(crate) struct NotefyViewState {
    pub(crate) frozen: bool,
    pub(crate) frozen_now_sec: f64,
    pub(crate) view: (f32, f32),
    pub(crate) manual_view: bool,
    // P4B timeline navigation
    pub(crate) view_start_sec: f64,
    pub(crate) view_span_sec: f32,
    pub(crate) follow_live: bool,
    pub(crate) last_param_window_sec: f32,
    // P6A note click: last clicked event id + wall-clock time (200 ms highlight)
    pub(crate) last_clicked: Option<(u64, Instant)>,
    /// Canvas geometry painted last frame (tests can address note blocks precisely).
    #[cfg(test)]
    pub(crate) last_canvas_rect: egui::Rect,
}

impl NotefyViewState {
    fn new() -> Self {
        Self {
            frozen: false,
            frozen_now_sec: 0.0,
            view: theme::DEFAULT_VIEW_RANGE,
            manual_view: false,
            view_start_sec: 0.0,
            view_span_sec: theme::DEFAULT_WINDOW_SEC,
            follow_live: true,
            last_param_window_sec: theme::DEFAULT_WINDOW_SEC,
            last_clicked: None,
            #[cfg(test)]
            last_canvas_rect: egui::Rect::NOTHING,
        }
    }

    pub(crate) fn effective_now(&self, live_now: f64) -> f64 {
        if self.frozen {
            self.frozen_now_sec
        } else {
            live_now
        }
    }
}

/// UI-local view state. Freeze never leaves this struct.
pub struct NotefyUi {
    state: NotefyViewState,
    #[cfg(test)]
    last_hud_rects: hud::HudButtonRects,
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
            last_render_now: 0.0,
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, snapshot: &VisualizerSnapshot<'_>) -> UiActions {
        let dt = ui.input(|i| i.unstable_dt).clamp(0.0, 0.25);

        let mut actions = UiActions::default();
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);

        ui.vertical(|ui| {
            #[cfg(not(test))]
            {
                actions = hud::show(
                    ui,
                    snapshot,
                    &mut self.state.frozen,
                    &mut self.state.frozen_now_sec,
                    &mut self.state.follow_live,
                );
            }
            #[cfg(test)]
            {
                let out = hud::show_with_rects(
                    ui,
                    snapshot,
                    &mut self.state.frozen,
                    &mut self.state.frozen_now_sec,
                    &mut self.state.follow_live,
                );
                actions = out.actions;
                self.last_hud_rects = out.rects;
            }

            // 1 px separator between HUD and timeline
            let avail_w = ui.available_width();
            if avail_w > 0.0 && ui.available_height() > 1.0 {
                let (sep_rect, _) =
                    ui.allocate_exact_size(egui::vec2(avail_w, 1.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(sep_rect, egui::CornerRadius::ZERO, theme::GRID);
            }

            let render_now = self.state.effective_now(snapshot.now_sec);
            #[cfg(test)]
            {
                self.last_render_now = render_now;
            }
            actions.audition_note = timeline::show(ui, snapshot, &mut self.state, render_now, dt);
        });

        if let Some(file) = ui.ctx().input(|i| i.raw.dropped_files.first().cloned()) {
            actions.dropped_audio = Some(DroppedAudio::from_file(file));
        }

        actions
    }

    pub fn is_frozen(&self) -> bool {
        self.state.frozen
    }

    /// Externally lock/unlock the rendered time (`render_now`) without mutating `VisualizerSnapshot`.
    /// Freezing captures `now_sec` (non-finite -> 0.0); `render_now` stays there until `set_frozen(false, _)`.
    pub fn set_frozen(&mut self, frozen: bool, now_sec: f64) {
        self.state.frozen = frozen;
        if frozen {
            self.state.frozen_now_sec = if now_sec.is_finite() { now_sec } else { 0.0 };
        }
    }

    /// Enable/disable live-edge tracking (`follow_live`); re-enabling snaps back to `render_now - view_span_sec`.
    pub fn set_follow_live(&mut self, follow: bool) {
        self.state.follow_live = follow;
    }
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
            events: &[],
            now_sec,
            sample_rate: 48_000.0,
            accidental_style: AccidentalStyle::Sharps,
            window_sec: 10.0,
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
            events: &events,
            now_sec: 10.0,
            sample_rate: 48_000.0,
            accidental_style: AccidentalStyle::Sharps,
            window_sec: 10.0,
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

    #[test]
    fn freeze_uses_frozen_now() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui = NotefyUi::new();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));

        // Initial frame at now = 12.0 to populate button rects
        let snap12 = base_snapshot(12.0);
        let act = run_frame(&ctx, &mut ui, &snap12, rect, vec![]);
        assert_eq!(act, UiActions::default());
        assert!(!ui.is_frozen());
        assert_eq!(ui.last_render_now, 12.0);

        // Click Freeze ON at now = 12.0
        let freeze_pos = ui.last_hud_rects.freeze.center();
        let act = click_at(&ctx, &mut ui, &snap12, rect, freeze_pos);
        assert_eq!(
            act,
            UiActions::default(),
            "freeze must never emit UiActions"
        );
        assert!(ui.is_frozen());

        // Subsequent frame at now = 15.0 still renders timeline at frozen_now = 12.0
        let snap15 = base_snapshot(15.0);
        let _ = run_frame(&ctx, &mut ui, &snap15, rect, vec![]);
        assert!(ui.is_frozen());
        assert_eq!(ui.last_render_now, 12.0);
    }

    #[test]
    fn external_set_frozen_locks_render_now() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui = NotefyUi::new();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));

        // live at 12.5
        let snap12 = base_snapshot(12.5);
        let _ = run_frame(&ctx, &mut ui, &snap12, rect, vec![]);
        assert!(!ui.is_frozen());
        assert_eq!(ui.last_render_now, 12.5);

        // external freeze locks render_now at 12.5 even as snapshot advances to 20.0
        ui.set_frozen(true, 12.5);
        assert!(ui.is_frozen());
        let snap20 = base_snapshot(20.0);
        let _ = run_frame(&ctx, &mut ui, &snap20, rect, vec![]);
        assert!(ui.is_frozen());
        assert_eq!(ui.last_render_now, 12.5);

        // ...and stays locked across further live frames
        let snap25 = base_snapshot(25.0);
        let _ = run_frame(&ctx, &mut ui, &snap25, rect, vec![]);
        assert_eq!(ui.last_render_now, 12.5);

        // external unfreeze resumes live at the supplied now
        ui.set_frozen(false, 20.0);
        assert!(!ui.is_frozen());
        let _ = run_frame(&ctx, &mut ui, &snap20, rect, vec![]);
        assert_eq!(ui.last_render_now, 20.0);

        // NaN now_sec on freeze is sanitized
        ui.set_frozen(true, f64::NAN);
        let _ = run_frame(&ctx, &mut ui, &snap20, rect, vec![]);
        assert_eq!(ui.last_render_now, 0.0);
    }

    #[test]
    fn external_set_follow_live_toggles_tracking() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui = NotefyUi::new();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
        let snap = base_snapshot(10.0);
        let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);

        ui.set_follow_live(false);
        let snap = base_snapshot(50.0);
        let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
        let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
        // not snapped to live edge; view stays clamped to retained range
        // (re-enable -> snap back to live)
        ui.set_follow_live(true);
        let snap = base_snapshot(60.0);
        let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
        assert_eq!(ui.last_render_now, 60.0);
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
            events: &events,
            now_sec: 100.0,
            sample_rate: 48_000.0,
            accidental_style: AccidentalStyle::Sharps,
            window_sec: 10.0,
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

        // Vertical scale and the persisted timeline parameter are untouched by horizontal zoom.
        assert_eq!(ui.state.view, (48.0, 72.0));
        assert_eq!(ui.state.last_param_window_sec, 10.0);
    }

    #[test]
    fn unfreeze_resumes_live() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui = NotefyUi::new();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));

        let snap12 = base_snapshot(12.0);
        let _ = run_frame(&ctx, &mut ui, &snap12, rect, vec![]);
        let freeze_pos = ui.last_hud_rects.freeze.center();
        let _ = click_at(&ctx, &mut ui, &snap12, rect, freeze_pos);
        assert!(ui.is_frozen());

        // Click Freeze OFF at now = 15.0 -> resumes live 15.0
        let snap15 = base_snapshot(15.0);
        let _ = click_at(&ctx, &mut ui, &snap15, rect, freeze_pos);
        assert!(!ui.is_frozen());
        assert_eq!(ui.last_render_now, 15.0);
    }

    #[test]
    fn actions_are_one_frame_pulses() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui = NotefyUi::new();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
        let snap = base_snapshot(5.0);

        let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);

        // Click Clear
        let clear_pos = ui.last_hud_rects.clear.center();
        let act = click_at(&ctx, &mut ui, &snap, rect, clear_pos);
        assert!(act.clear_history);
        assert!(!act.toggle_accidental_style);

        // Next frame without click must reset
        let next = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
        assert_eq!(next, UiActions::default());

        // Click #/b
        let acc_pos = ui.last_hud_rects.accidental.center();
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
    fn midi_button_disabled_when_empty_and_enabled_with_events() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui_state = NotefyUi::new();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));

        // Empty history: clicking the button rect must not emit `export_midi`.
        let empty = base_snapshot(5.0);
        let _ = run_frame(&ctx, &mut ui_state, &empty, rect, vec![]);
        let pos = ui_state.last_hud_rects.midi.center();
        let act = click_at(&ctx, &mut ui_state, &empty, rect, pos);
        assert!(!act.export_midi);

        // One event: the same click emits `export_midi`.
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
        let _ = run_frame(&ctx, &mut ui_state, &with_events, rect, vec![]);
        let pos = ui_state.last_hud_rects.midi.center();
        let act = click_at(&ctx, &mut ui_state, &with_events, rect, pos);
        assert!(act.export_midi);
        assert!(!act.open_audio);
        assert!(!act.clear_history);
    }

    #[test]
    fn open_button_emits_open_audio_action() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui_state = NotefyUi::new();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
        let snap = base_snapshot(5.0);

        let _ = run_frame(&ctx, &mut ui_state, &snap, rect, vec![]);
        let pos = ui_state.last_hud_rects.open.center();
        let act = click_at(&ctx, &mut ui_state, &snap, rect, pos);
        assert!(act.open_audio);
        assert!(!act.export_midi);
        assert!(!act.clear_history);
        assert!(!act.toggle_accidental_style);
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
            events,
            now_sec: 10.0,
            sample_rate: 48_000.0,
            accidental_style: AccidentalStyle::Sharps,
            window_sec: 10.0,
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
    fn hud_fits_at_480px_min_width() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut ui_state = NotefyUi::new();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(480.0, 300.0));
        let snap = base_snapshot(5.0);

        let _ = run_frame(&ctx, &mut ui_state, &snap, rect, vec![]);
        let hud = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(480.0, theme::HUD_HEIGHT));
        let r = ui_state.last_hud_rects;
        for (name, btn) in [
            ("open", r.open),
            ("midi", r.midi),
            ("freeze", r.freeze),
            ("clear", r.clear),
            ("accidental", r.accidental),
            ("live", r.live),
        ] {
            assert!(
                btn.width() > 0.0 && btn.height() > 0.0,
                "{name} button has no size: {btn:?}"
            );
            assert!(
                hud.contains_rect(btn),
                "{name} button {btn:?} overflows the {hud:?} HUD band"
            );
        }
        // Right-to-left row must not overlap itself.
        assert!(r.open.right() <= r.midi.left() + 0.5);
        assert!(r.midi.right() <= r.freeze.left() + 0.5);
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
            events: &[],
            now_sec: 0.0,
            sample_rate: 0.0,
            accidental_style: AccidentalStyle::Sharps,
            window_sec: 0.0,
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
            events: &hostile_events,
            now_sec: f64::NAN,
            sample_rate: -48_000.0,
            accidental_style: AccidentalStyle::Flats,
            window_sec: -10.0,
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
            events: &huge,
            now_sec: 25_000.0,
            sample_rate: 48_000.0,
            accidental_style: AccidentalStyle::Sharps,
            window_sec: 10.0,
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
}
