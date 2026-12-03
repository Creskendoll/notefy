use super::*;
use std::time::Instant;

pub(crate) fn run_frame(
    ctx: &egui::Context,
    ui_state: &mut NotefyUi,
    snapshot: &VisualizerSnapshot<'_>,
    screen_rect: egui::Rect,
    events: Vec<egui::Event>,
) -> UiActions {
    run_frame_at(ctx, ui_state, snapshot, screen_rect, events, None)
}

pub(crate) fn run_frame_at(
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

pub(crate) fn click_at(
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
pub(crate) fn run_frame_at_mods(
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
pub(crate) fn run_frame_with_files(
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

/// `pub fn output<R>` is not readable after `run`; take the cursor the backend would see.
fn hover_cursor(
    ctx: &egui::Context,
    ui_state: &mut NotefyUi,
    snapshot: &VisualizerSnapshot<'_>,
    screen_rect: egui::Rect,
    pos: egui::Pos2,
) -> egui::CursorIcon {
    let mut cursor = egui::CursorIcon::Default;
    for events in [vec![egui::Event::PointerMoved(pos)], Vec::new()] {
        let raw = egui::RawInput {
            screen_rect: Some(screen_rect),
            events,
            ..Default::default()
        };
        let out = ctx.run(raw, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    let _ = ui_state.show(ui, snapshot);
                });
        });
        cursor = out.platform_output.cursor_icon;
    }
    cursor
}

/// Flattened paint shapes of one frame, so tests can assert fill/stroke colours.
fn frame_shapes(
    ctx: &egui::Context,
    ui_state: &mut NotefyUi,
    snapshot: &VisualizerSnapshot<'_>,
    screen_rect: egui::Rect,
) -> Vec<egui::Shape> {
    fn flatten(shape: egui::Shape, out: &mut Vec<egui::Shape>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.into_iter().for_each(|s| flatten(s, out)),
            other => out.push(other),
        }
    }
    let raw = egui::RawInput {
        screen_rect: Some(screen_rect),
        ..Default::default()
    };
    let out = ctx.run(raw, |ctx| {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let _ = ui_state.show(ui, snapshot);
            });
    });
    let mut shapes = Vec::new();
    for clipped in out.shapes {
        flatten(clipped.shape, &mut shapes);
    }
    shapes
}

fn base_snapshot<'a>(now_sec: f64) -> VisualizerSnapshot<'a> {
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
        accidental_style: AccidentalStyle::Sharps,
        record_armed: true,
        loading: None,
        is_playing: false,
        reanalysis_pending_confirm: false,
        external_file_hovering: false,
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
        accidental_style: AccidentalStyle::Sharps,
        record_armed: true,
        loading: None,
        is_playing: false,
        reanalysis_pending_confirm: false,
        external_file_hovering: false,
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
        accidental_style: AccidentalStyle::Sharps,
        record_armed: true,
        loading: None,
        is_playing: false,
        reanalysis_pending_confirm: false,
        external_file_hovering: false,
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
fn record_button_emits_one_frame_toggle_pulse() {
    let ctx = egui::Context::default();
    apply_theme(&ctx);
    let mut ui_state = NotefyUi::new();
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
    let snap = base_snapshot(5.0);

    let _ = run_frame(&ctx, &mut ui_state, &snap, rect, vec![]);
    let record = ui_state.last_menu_rects.record;
    assert!(record.width() > 0.0, "Record button must exist");

    // The old top-bar Play/Stop text button is gone: nothing sits between Record and Auto-Focus.
    let gap = ui_state.last_menu_rects.auto_focus.left() - record.right();
    assert!(
        gap > 0.0 && gap < 20.0,
        "no Play/Stop text button between Record and Auto-Focus (gap {gap})"
    );
    let between = egui::pos2(record.right() + gap * 0.5, record.center().y);
    let act = click_at(&ctx, &mut ui_state, &snap, rect, between);
    assert!(
        !act.toggle_playback,
        "gap between Record and Auto-Focus must not hold a playback button"
    );

    let act = click_at(&ctx, &mut ui_state, &snap, rect, record.center());
    assert!(act.toggle_record);

    let next = run_frame(&ctx, &mut ui_state, &snap, rect, vec![]);
    assert!(!next.toggle_record, "toggle is a one-frame pulse");

    // Space toggles playback even while Record is armed.
    let events = note_events();
    let mut snap = note_snapshot(&events);
    snap.record_armed = true;
    let space = run_frame(
        &ctx,
        &mut ui_state,
        &snap,
        rect,
        vec![key_event(egui::Key::Space, egui::Modifiers::NONE)],
    );
    assert!(
        space.toggle_playback,
        "Space must play while Record is armed"
    );
}

#[test]
fn standalone_hides_record_button() {
    let ctx = egui::Context::default();
    apply_theme(&ctx);
    let mut ui_state = NotefyUi::new();
    ui_state.set_standalone(true);
    assert!(ui_state.is_standalone());
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
    let actions = run_frame(&ctx, &mut ui_state, &base_snapshot(5.0), rect, vec![]);

    assert_eq!(ui_state.last_menu_rects.record, egui::Rect::NOTHING);
    assert!(!actions.toggle_record);
}

#[test]
fn daw_mode_shows_follow_host_button() {
    let ctx = egui::Context::default();
    apply_theme(&ctx);
    let mut ui_state = NotefyUi::new();
    assert!(!ui_state.is_standalone());
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));

    let _ = run_frame(&ctx, &mut ui_state, &base_snapshot(5.0), rect, vec![]);

    assert!(ui_state.last_menu_rects.record.width() > 0.0);
}

#[test]
fn loading_indicator_renders_determinate_bar_and_clamps_hostile_values() {
    let ctx = egui::Context::default();
    apply_theme(&ctx);
    let mut ui_state = NotefyUi::new();
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
    let menu_bar = egui::Rect::from_min_size(rect.min, egui::vec2(900.0, theme::MENU_BAR_HEIGHT));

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
fn file_menu_open_midi_emits_action() {
    let ctx = egui::Context::default();
    apply_theme(&ctx);
    let mut ui_state = NotefyUi::new();
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
    let snap = base_snapshot(5.0);

    let menu = open_file_menu(&ctx, &mut ui_state, &snap, rect);
    assert!(menu.open_midi.width() > 0.0, "Open MIDI... item must exist");
    assert!(menu.open_midi.top() >= menu.open.bottom());

    let actions = click_at(&ctx, &mut ui_state, &snap, rect, menu.open_midi.center());
    assert!(actions.open_midi);
    assert!(!actions.open_audio);

    let next = run_frame(&ctx, &mut ui_state, &snap, rect, vec![]);
    assert!(!next.open_midi, "open_midi is a one-frame pulse");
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
    let menu_bar = egui::Rect::from_min_size(rect.min, egui::vec2(900.0, theme::MENU_BAR_HEIGHT));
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
fn menu_bar_has_dividers_between_all_buttons() {
    let ctx = egui::Context::default();
    apply_theme(&ctx);
    let mut ui_state = NotefyUi::new();
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(480.0, 300.0));
    let snap = base_snapshot(5.0);
    let _ = run_frame(&ctx, &mut ui_state, &snap, rect, vec![]);
    let r = ui_state.last_menu_rects;
    let buttons = [
        ("File", r.file),
        ("Record", r.record),
        ("Auto-Focus", r.auto_focus),
        ("Clear", r.clear),
        ("#/b", r.accidental),
    ];
    let menu_bar = egui::Rect::from_min_size(rect.min, egui::vec2(480.0, theme::MENU_BAR_HEIGHT));
    for &(name, b) in &buttons {
        assert!(b.width() > 0.0, "{name} button must be allocated");
        assert!(
            menu_bar.contains_rect(b),
            "{name} {b:?} must sit inside {menu_bar:?}"
        );
    }
    for pair in buttons.windows(2) {
        let (left, right) = (pair[0], pair[1]);
        let gap = right.1.left() - left.1.right();
        assert!(
            gap > 1.0,
            "{} and {} need a separator gap: {:?} then {:?}",
            left.0,
            right.0,
            left.1,
            right.1
        );
    }
}

#[test]
fn hovering_top_bar_buttons_sets_pointing_hand() {
    let ctx = egui::Context::default();
    apply_theme(&ctx);
    let mut ui_state = NotefyUi::new();
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
    let snap = base_snapshot(5.0);
    let _ = run_frame(&ctx, &mut ui_state, &snap, rect, vec![]);
    let r = ui_state.last_menu_rects;
    let buttons = [
        ("File", r.file),
        ("Record", r.record),
        ("Auto-Focus", r.auto_focus),
        ("Clear", r.clear),
        ("#/b", r.accidental),
    ];
    for &(name, b) in &buttons {
        assert_eq!(
            hover_cursor(&ctx, &mut ui_state, &snap, rect, b.center()),
            egui::CursorIcon::PointingHand,
            "{name} must show a pointing hand on hover"
        );
    }

    // Disabled File submenu items must not show the hand cursor.
    let menu = open_file_menu(&ctx, &mut ui_state, &snap, rect);
    assert_ne!(
        hover_cursor(&ctx, &mut ui_state, &snap, rect, menu.export.center()),
        egui::CursorIcon::PointingHand,
        "disabled Export MIDI... must not show a hand cursor"
    );

    // Enabled submenu item does show it.
    let events = note_events();
    let with_events = note_snapshot(&events);
    let menu = open_file_menu(&ctx, &mut ui_state, &with_events, rect);
    assert_eq!(
        hover_cursor(
            &ctx,
            &mut ui_state,
            &with_events,
            rect,
            menu.copy_midi.center()
        ),
        egui::CursorIcon::PointingHand,
        "enabled Copy MIDI must show a pointing hand"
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
        accidental_style: AccidentalStyle::Sharps,
        record_armed: true,
        loading: None,
        is_playing: false,
        reanalysis_pending_confirm: false,
        external_file_hovering: false,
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
fn clicking_empty_canvas_creates_note_and_auditions() {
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
    match act.note_edit {
        Some(NoteEditAction::Create {
            midi,
            start_sec,
            end_sec,
        }) => {
            assert_eq!(midi, 69);
            assert!((start_sec - 1.0).abs() < 0.05, "start={start_sec}");
            assert!((end_sec - 1.25).abs() < 0.05, "end={end_sec}");
        }
        other => panic!("expected Create, got {other:?}"),
    }
    assert_eq!(act.audition_note.map(|e| e.midi), Some(69));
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
        accidental_style: AccidentalStyle::Sharps,
        record_armed: true,
        loading: None,
        is_playing: false,
        reanalysis_pending_confirm: false,
        external_file_hovering: false,
    };
    let _ = run_frame(&ctx, &mut ui, &empty, zero_rect, vec![]);
    let _ = run_frame(&ctx, &mut ui, &empty, normal_rect, vec![]);

    // 2. NaN / inf / end < start / out-of-range MIDI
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
        accidental_style: AccidentalStyle::Flats,
        record_armed: true,
        loading: None,
        is_playing: false,
        reanalysis_pending_confirm: false,
        external_file_hovering: false,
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
        accidental_style: AccidentalStyle::Sharps,
        record_armed: true,
        loading: None,
        is_playing: false,
        reanalysis_pending_confirm: false,
        external_file_hovering: false,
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
fn offscreen_below_left_and_right_badges_click_to_jump() {
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));

    // Below: C2 outside a C3..C5 pitch view -> clicking pulls the range down.
    let ctx = egui::Context::default();
    let mut ui = NotefyUi::new();
    let low = [NoteInfo {
        midi: 30,
        name: "F#",
        octave: 1,
        cents: 0.0,
    }];
    let snap = VisualizerSnapshot {
        active_note: Some(low[0]),
        active_notes: &low,
        ..note_snapshot(&[])
    };
    let _ = run_frame(&ctx, &mut ui, &snap, screen, vec![]);
    ui.state.auto_focus = false;
    ui.state.follow_live = false;
    ui.state.manual_view = true;
    ui.state.view = (48.0, 72.0);
    ui.state.view_span_sec = 10.0;
    ui.state.view_start_sec = 0.0;
    let _ = run_frame_at(&ctx, &mut ui, &snap, screen, vec![], Some(0.1));
    let below = ui.state.last_offscreen_rects.below;
    assert!(below.width() > 0.0, "low note deserves a badge: {below:?}");
    let act = click_at(&ctx, &mut ui, &snap, screen, below.center());
    assert!(act.audition_note.is_none(), "badge click must not audition");
    assert!(
        ui.state.view.0 <= 30.0 && ui.state.view.1 >= 30.0,
        "click must reveal C2: {:?}",
        ui.state.view
    );

    // Left: playhead behind a panned view -> clicking re-engages follow.
    let ctx = egui::Context::default();
    let mut ui = NotefyUi::new();
    let long = [NoteEvent {
        id: 1,
        midi: 60,
        start_sec: 0.0,
        end_sec: 100.0,
        avg_cents: 0.0,
        confidence: 0.9,
        is_active: false,
    }];
    let snap = note_snapshot(&long);
    let _ = run_frame(&ctx, &mut ui, &snap, screen, vec![]);
    ui.state.auto_focus = false;
    ui.state.follow_live = false;
    ui.state.view_span_sec = 10.0;
    ui.state.view_start_sec = 50.0;
    let _ = run_frame_at(&ctx, &mut ui, &snap, screen, vec![], Some(0.1));
    let moving_snap = VisualizerSnapshot {
        now_sec: 10.01,
        ..note_snapshot(&long)
    };
    let _ = run_frame_at(&ctx, &mut ui, &moving_snap, screen, vec![], Some(0.2));
    let left = ui.state.last_offscreen_rects.left;
    assert!(left.width() > 0.0, "playhead behind view: {left:?}");
    let act = click_at(&ctx, &mut ui, &snap, screen, left.center());
    assert!(act.audition_note.is_none());
    assert!(ui.state.follow_live);
    assert!(
        ui.state.view_start_sec <= 10.0
            && 10.0 <= ui.state.view_start_sec + ui.state.view_span_sec as f64,
        "click must reveal the playhead: {} + {}",
        ui.state.view_start_sec,
        ui.state.view_span_sec
    );

    // Right: playhead past the view's right edge -> clicking snaps to live.
    let ctx = egui::Context::default();
    let mut ui = NotefyUi::new();
    let snap = VisualizerSnapshot {
        now_sec: 20.0,
        ..note_snapshot(&[])
    };
    let _ = run_frame(&ctx, &mut ui, &snap, screen, vec![]);
    ui.state.auto_focus = false;
    ui.state.follow_live = false;
    ui.state.view_span_sec = 10.0;
    ui.state.view_start_sec = 0.0;
    let _ = run_frame_at(&ctx, &mut ui, &snap, screen, vec![], Some(0.1));
    let moving_snap = VisualizerSnapshot {
        now_sec: 20.01,
        ..snap
    };
    let _ = run_frame_at(&ctx, &mut ui, &moving_snap, screen, vec![], Some(0.2));
    let right = ui.state.last_offscreen_rects.right;
    assert!(right.width() > 0.0, "playhead ahead of view: {right:?}");
    let act = click_at(&ctx, &mut ui, &moving_snap, screen, right.center());
    assert!(act.audition_note.is_none());
    assert!(ui.state.follow_live);
    assert!(
        ui.state.view_start_sec <= 20.0
            && 20.0 <= ui.state.view_start_sec + ui.state.view_span_sec as f64,
        "click must reveal the playhead: {} + {}",
        ui.state.view_start_sec,
        ui.state.view_span_sec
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

// ---- guitar tab panel (fixture solver; zero dependency on the real solver) ----

fn fixture_solver(
    events: &[NoteEvent],
    profile: &notefy_dsp::tab::InstrumentProfile,
) -> notefy_dsp::tab::TabArrangement {
    use notefy_dsp::tab::{TabArrangement, TabNote, TabVariant};
    fn variant(notes: Vec<TabNote>) -> TabVariant {
        let mut frets: Vec<f32> = notes.iter().map(|n| n.fret as f32).collect();
        let mean = if frets.is_empty() {
            0.0
        } else {
            frets.iter().sum::<f32>() / frets.len() as f32
        };
        frets.sort_by(|a, b| a.total_cmp(b));
        let median = match frets.len() {
            0 => 0.0,
            n if n % 2 == 1 => frets[n / 2],
            n => (frets[n / 2 - 1] + frets[n / 2]) / 2.0,
        };
        TabVariant {
            notes,
            mean_fret: mean,
            median_fret: median,
        }
    }
    let mut omitted = 0;
    let mut low = Vec::new();
    let mut high = Vec::new();
    for ev in events {
        if !ev.start_sec.is_finite() {
            continue;
        }
        let positions = profile.positions_for_midi(ev.midi);
        let Some(&(s0, f0)) = positions.first() else {
            omitted += 1;
            continue;
        };
        low.push(TabNote {
            event_id: ev.id,
            midi: ev.midi,
            string_idx: s0,
            fret: f0,
            start_sec: ev.start_sec,
        });
        if let Some(&(s1, f1)) = positions.last() {
            if (s1, f1) != (s0, f0) {
                high.push(TabNote {
                    event_id: ev.id,
                    midi: ev.midi,
                    string_idx: s1,
                    fret: f1,
                    start_sec: ev.start_sec,
                });
            }
        }
    }
    let mut variants = Vec::new();
    if !low.is_empty() {
        variants.push(variant(low));
    }
    if !high.is_empty() {
        variants.push(variant(high));
    }
    variants.sort_by(|a, b| a.mean_fret.total_cmp(&b.mean_fret));
    TabArrangement {
        variants,
        omitted_count: omitted,
    }
}

fn tab_ui() -> NotefyUi {
    let mut ui = NotefyUi::new();
    ui.state.tab_cache = tab::TabCache::with_solver(fixture_solver);
    ui.set_show_tab(true);
    ui
}

fn pin_view(ui: &mut NotefyUi) {
    ui.state.auto_focus = false;
    ui.state.follow_live = false;
    ui.state.manual_view = true;
    ui.state.view = (48.0, 72.0);
    ui.state.view_span_sec = 10.0;
    ui.state.view_start_sec = 0.0;
}

fn tab_snapshot(events: &[NoteEvent]) -> VisualizerSnapshot<'_> {
    VisualizerSnapshot {
        current_pitch: None,
        active_note: None,
        active_notes: &[],
        events,
        now_sec: 10.0,
        accidental_style: AccidentalStyle::Sharps,
        record_armed: true,
        loading: None,
        is_playing: false,
        reanalysis_pending_confirm: false,
        external_file_hovering: false,
    }
}

#[test]
fn tab_panel_header_toggles_expanded_state() {
    let ctx = egui::Context::default();
    apply_theme(&ctx);
    let mut ui = NotefyUi::new();
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
    let snap = tab_snapshot(&[]);
    assert!(!ui.show_tab());
    let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);

    // Collapsed: header bar only, no staff, no variant buttons; the scrollbar keeps the bottom
    // strip so the header stops above it.
    let collapsed = egui::Rect::from_min_size(
        egui::Pos2::new(
            0.0,
            rect.bottom() - theme::SCROLLBAR_HEIGHT - theme::TAB_HEADER_HEIGHT - 1.0,
        ),
        egui::vec2(900.0, theme::TAB_HEADER_HEIGHT + 1.0),
    );
    assert!(
        (ui.state.last_tab_rect.height() - collapsed.height()).abs() < 0.5,
        "collapsed panel must be the header bar: {:?}",
        ui.state.last_tab_rect
    );
    assert!(
        (ui.state.last_tab_rect.bottom() - (rect.bottom() - theme::SCROLLBAR_HEIGHT)).abs() < 0.5,
        "collapsed header bar must sit on the bottom scrollbar"
    );
    assert!(ui.state.last_tab_variant_rects.is_empty());
    assert!(ui.state.last_tab_badge_rects.is_empty());
    let toggle = ui.state.last_tab_toggle_rect;
    assert!(
        toggle.width() > 0.0 && toggle.height() > 0.0,
        "collapsing header must exist: {toggle:?}"
    );
    // Same `CollapsingHeader` row as Settings: content-sized, standard row height.
    assert!(
        toggle.width() < ui.state.last_tab_rect.width() * 0.5,
        "header must keep the content-sized CollapsingHeader row: {toggle:?}"
    );
    assert!(
        toggle.height() >= 18.0 && toggle.height() <= collapsed.height(),
        "header row height {} must match the CollapsingHeader style",
        toggle.height()
    );
    assert_eq!(
        hover_cursor(&ctx, &mut ui, &snap, rect, toggle.center()),
        egui::CursorIcon::PointingHand,
        "collapsing header hover must show a pointing hand"
    );

    // Splitter is inert while collapsed.
    let bar_center = ui.state.last_tab_rect.center();
    assert_ne!(
        hover_cursor(&ctx, &mut ui, &snap, rect, bar_center),
        egui::CursorIcon::ResizeVertical,
        "collapsed panel must not offer the resize cursor"
    );

    // Arrow click emits the one-frame toggle pulse; the host owns `show_tab`.
    let act = click_at(&ctx, &mut ui, &snap, rect, toggle.center());
    assert!(act.toggle_tab);
    assert!(!ui.show_tab(), "host owns show_tab; click must not flip it");
    let next = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
    assert!(!next.toggle_tab, "toggle is a one-frame pulse");

    // Host expands: staff and variant buttons appear below the same header.
    ui.set_show_tab(true);
    let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
    let tab_rect = ui.state.last_tab_rect;
    assert!(
        tab_rect.height() >= theme::TAB_MIN_PANEL_HEIGHT,
        "expanded panel must grow past the header: {tab_rect:?}"
    );
    assert!(
        tab_rect.contains_rect(ui.state.last_tab_toggle_rect),
        "header arrow stays at the top when expanded"
    );
}

#[test]
fn tab_panel_clamps_height_at_minimum_window_size_480x300() {
    assert_eq!(clamped_tab_height(theme::TAB_PANEL_HEIGHT, 10.0), 0.0);
    assert_eq!(clamped_tab_height(theme::TAB_PANEL_HEIGHT, 0.0), 0.0);
    assert_eq!(clamped_tab_height(theme::TAB_PANEL_HEIGHT, f32::NAN), 0.0);
    assert_eq!(
        clamped_tab_height(10_000.0, 600.0),
        600.0 * theme::TAB_MAX_HEIGHT_FRAC
    );
    assert_eq!(clamped_tab_height(1.0, 600.0), theme::TAB_MIN_PANEL_HEIGHT);
    let ctx = egui::Context::default();
    apply_theme(&ctx);
    let mut ui = tab_ui();
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(480.0, 300.0));
    let snap = tab_snapshot(&[]);
    let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
    // Post-HUD height: timeline starts at the ruler top and fills to the screen bottom.
    let post_hud = rect.height() - ui.state.last_ruler_rect.top();
    assert!(post_hud > 0.0, "post-HUD {post_hud}");
    let tab_rect = ui.state.last_tab_rect;
    assert!(
        tab_rect.height() > 0.0,
        "tab panel must render: {tab_rect:?}"
    );
    assert!(
        tab_rect.height() <= post_hud * theme::TAB_MAX_HEIGHT_FRAC + 1.0,
        "tab {} exceeds {:.0}% of post-HUD {post_hud}",
        tab_rect.height(),
        theme::TAB_MAX_HEIGHT_FRAC * 100.0
    );
    assert!(tab_rect.height() >= theme::TAB_MIN_PANEL_HEIGHT - 1.0);
    assert!(
        ui.state.last_canvas_rect.height() > 0.0,
        "piano roll must keep positive height"
    );
}

#[test]
fn tab_panel_splitter_resizes_and_clamps() {
    let ctx = egui::Context::default();
    apply_theme(&ctx);
    let mut ui = tab_ui();
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 600.0));
    let snap = tab_snapshot(&[]);
    let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
    let tab_rect = ui.state.last_tab_rect;
    assert!(
        tab_rect.height() > 0.0,
        "tab panel must render: {tab_rect:?}"
    );
    assert_eq!(ui.state.tab_height, theme::TAB_PANEL_HEIGHT);

    let splitter = egui::pos2(tab_rect.center().x, tab_rect.top());
    assert_eq!(
        hover_cursor(&ctx, &mut ui, &snap, rect, splitter),
        egui::CursorIcon::ResizeVertical,
        "splitter hover must show the vertical-resize cursor"
    );

    let primary = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![primary(splitter, true)]);
    let up = splitter - egui::vec2(0.0, 40.0);
    let _ = run_frame(
        &ctx,
        &mut ui,
        &snap,
        rect,
        vec![egui::Event::PointerMoved(up)],
    );
    let expected = theme::TAB_PANEL_HEIGHT + 40.0;
    assert!(
        (ui.state.tab_height - expected).abs() < 1e-3,
        "drag up must grow the panel: {} vs {expected}",
        ui.state.tab_height
    );
    // The rect uses the height stored on the previous frame.
    let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
    assert!((ui.state.last_tab_rect.height() - expected).abs() < 1e-3);
    assert!(
        (ui.state.last_canvas_rect.bottom() - ui.state.last_tab_rect.top()).abs() < 1e-3,
        "timeline must shrink by the same amount"
    );

    // Drag far down: clamps to the minimum.
    let down = splitter + egui::vec2(0.0, 10_000.0);
    let _ = run_frame(
        &ctx,
        &mut ui,
        &snap,
        rect,
        vec![egui::Event::PointerMoved(down)],
    );
    assert_eq!(ui.state.tab_height, theme::TAB_MIN_PANEL_HEIGHT);
    let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![primary(down, false)]);
    let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);

    // Drag far up: clamps to the maximum.
    let splitter = egui::pos2(
        ui.state.last_tab_rect.center().x,
        ui.state.last_tab_rect.top(),
    );
    let _ = run_frame(
        &ctx,
        &mut ui,
        &snap,
        rect,
        vec![egui::Event::PointerMoved(splitter)],
    );
    let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![primary(splitter, true)]);
    let top = splitter - egui::vec2(0.0, 10_000.0);
    let _ = run_frame(
        &ctx,
        &mut ui,
        &snap,
        rect,
        vec![egui::Event::PointerMoved(top)],
    );
    let max_h = rect.height() * theme::TAB_MAX_HEIGHT_FRAC;
    assert!(
        ui.state.tab_height > theme::TAB_MIN_PANEL_HEIGHT && ui.state.tab_height <= max_h + 1e-3,
        "drag up must clamp to [{}, {max_h}]: {}",
        theme::TAB_MIN_PANEL_HEIGHT,
        ui.state.tab_height
    );
    let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
    assert!((ui.state.last_tab_rect.height() - ui.state.tab_height).abs() < 1e-3);
    let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![primary(top, false)]);
}

#[test]
fn tab_panel_sits_above_the_bottom_scrollbar() {
    let ctx = egui::Context::default();
    apply_theme(&ctx);
    let mut ui = NotefyUi::new();
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
    let snap = tab_snapshot(&[]);
    let scrollbar_top = rect.bottom() - theme::SCROLLBAR_HEIGHT;

    // Collapsed: the header bar rests on the bottom scrollbar strip (no margin above Settings).
    let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
    let collapsed = ui.state.last_tab_rect;
    assert!(
        (collapsed.bottom() - scrollbar_top).abs() < 0.5,
        "collapsed header {} must end at the scrollbar {scrollbar_top}",
        collapsed.bottom()
    );
    assert!(
        (ui.state.last_canvas_rect.bottom() - collapsed.top()).abs() < 0.5,
        "timeline must end where the tab panel starts"
    );
    let scrollbar = ui.state.last_scrollbar_rect;
    assert!(
        scrollbar.top() >= collapsed.bottom() - 0.5,
        "horizontal scrollbar must sit BELOW the tab panel: scrollbar {scrollbar:?} vs tab \
         {collapsed:?}"
    );
    assert!(
        (scrollbar.bottom() - rect.bottom()).abs() < 0.5,
        "scrollbar must be the bottom strip, not between piano roll and tab: {scrollbar:?}"
    );

    // Expanded: same bottom scrollbar strip below the tab staff.
    ui.set_show_tab(true);
    let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
    let tab_rect = ui.state.last_tab_rect;
    assert!(
        (tab_rect.bottom() - scrollbar_top).abs() < 0.5,
        "expanded tab bottom {} must end at the scrollbar {scrollbar_top}",
        tab_rect.bottom()
    );
    assert!(
        (ui.state.last_canvas_rect.bottom() - tab_rect.top()).abs() < 0.5,
        "timeline must end where the tab panel starts"
    );
    let scrollbar = ui.state.last_scrollbar_rect;
    assert!(
        scrollbar.top() >= tab_rect.bottom() - 0.5,
        "horizontal scrollbar must sit BELOW the tab panel: scrollbar {scrollbar:?} vs tab \
         {tab_rect:?}"
    );
    assert!(
        (scrollbar.bottom() - rect.bottom()).abs() < 0.5,
        "scrollbar must be the bottom strip, not between piano roll and tab: {scrollbar:?}"
    );
}

#[test]
fn tab_wheel_and_drag_over_panel_do_not_scroll_or_zoom() {
    let ctx = egui::Context::default();
    apply_theme(&ctx);
    let mut ui = tab_ui();
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
    let events = [NoteEvent {
        id: 42,
        midi: 64,
        start_sec: 2.5,
        end_sec: 5.0,
        avg_cents: 0.0,
        confidence: 0.9,
        is_active: false,
    }];
    let snap = tab_snapshot(&events);
    let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
    pin_view(&mut ui);
    let _ = run_frame_at(&ctx, &mut ui, &snap, rect, vec![], Some(0.1));
    let tab_center = ui.state.last_tab_rect.center();
    assert!(ui.state.last_tab_rect.height() > 0.0);
    let (start, span, follow) = (
        ui.state.view_start_sec,
        ui.state.view_span_sec,
        ui.state.follow_live,
    );

    // Plain, Ctrl and Shift wheel over the tab panel.
    for (mods, delta) in [
        (egui::Modifiers::NONE, egui::vec2(0.0, -3.0)),
        (egui::Modifiers::CTRL, egui::vec2(0.0, -1.0)),
        (egui::Modifiers::SHIFT, egui::vec2(-3.0, 0.0)),
    ] {
        let act = run_frame_at_mods(
            &ctx,
            &mut ui,
            &snap,
            rect,
            vec![
                egui::Event::PointerMoved(tab_center),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta,
                    modifiers: mods,
                },
            ],
            Some(0.2),
            mods,
        );
        assert!(act.seek_to_sec.is_none());
        assert_eq!(
            ui.state.view_start_sec, start,
            "wheel over tab must not pan"
        );
        assert_eq!(ui.state.view_span_sec, span, "wheel over tab must not zoom");
        assert_eq!(ui.state.follow_live, follow);
    }

    // Middle drag over the tab panel.
    let middle = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Middle,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let end = tab_center + egui::vec2(60.0, 0.0);
    let _ = run_frame(
        &ctx,
        &mut ui,
        &snap,
        rect,
        vec![
            egui::Event::PointerMoved(tab_center),
            middle(tab_center, true),
        ],
    );
    let act = run_frame(
        &ctx,
        &mut ui,
        &snap,
        rect,
        vec![egui::Event::PointerMoved(end), middle(end, false)],
    );
    assert!(act.seek_to_sec.is_none());
    assert_eq!(ui.state.view_start_sec, start);
    assert_eq!(ui.state.view_span_sec, span);
    assert_eq!(ui.state.follow_live, follow);
}

#[test]
fn tab_panel_aligns_horizontally_with_timeline_canvas_and_note_x() {
    let ctx = egui::Context::default();
    apply_theme(&ctx);
    let mut ui = tab_ui();
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
    let events = [NoteEvent {
        id: 42,
        midi: 64,
        start_sec: 2.5,
        end_sec: 5.0,
        avg_cents: 0.0,
        confidence: 0.9,
        is_active: false,
    }];
    let snap = tab_snapshot(&events);
    let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
    pin_view(&mut ui);
    let _ = run_frame_at(&ctx, &mut ui, &snap, rect, vec![], Some(0.1));

    let canvas = ui.state.last_canvas_rect;
    let tab_rect = ui.state.last_tab_rect;
    assert!(tab_rect.height() > 0.0);
    let tab_canvas_left = tab_rect.left() + theme::GUTTER_WIDTH;
    assert!(
        (tab_canvas_left - canvas.left()).abs() <= 1.0,
        "tab canvas left {tab_canvas_left} vs timeline {canvas:?}"
    );
    assert!(
        (tab_rect.right() - canvas.right()).abs() <= 1.0,
        "tab canvas right {} vs timeline {}",
        tab_rect.right(),
        canvas.right()
    );
    let badge = ui
        .state
        .last_tab_badge_rects
        .iter()
        .find(|(id, _)| *id == 42)
        .map(|(_, r)| *r)
        .expect("badge for event 42");
    let expected = timeline::time_to_x(2.5, 10.0, 10.0, canvas);
    assert!(
        (badge.left() - expected).abs() <= 1.0,
        "badge left {} vs time_to_x {expected}",
        badge.left()
    );
}

#[test]
fn tab_variant_selector_emits_select_action_and_clamps_out_of_bounds() {
    let ctx = egui::Context::default();
    apply_theme(&ctx);
    let mut ui = tab_ui();
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
    let events = [NoteEvent {
        id: 42,
        midi: 64,
        start_sec: 2.5,
        end_sec: 5.0,
        avg_cents: 0.0,
        confidence: 0.9,
        is_active: false,
    }];
    let snap = tab_snapshot(&events);
    let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
    pin_view(&mut ui);
    let _ = run_frame_at(&ctx, &mut ui, &snap, rect, vec![], Some(0.1));
    assert_eq!(
        ui.state.last_tab_variant_rects.len(),
        2,
        "fixture gives 2 variants"
    );

    let variant_btn = ui.state.last_tab_variant_rects[1].center();
    let act = click_at(&ctx, &mut ui, &snap, rect, variant_btn);
    assert_eq!(act.select_tab_variant, Some(1));

    // set_tab_variant clamps to 0..MAX_TAB_VARIANTS
    ui.set_tab_variant(99);
    assert_eq!(ui.tab_variant(), notefy_dsp::tab::MAX_TAB_VARIANTS - 1);

    // Out-of-bounds stored index falls back to variant 0 without mutating state.
    ui.state.tab_variant = 2;
    let _ = run_frame_at(&ctx, &mut ui, &snap, rect, vec![], Some(0.2));
    assert_eq!(ui.tab_variant(), 2, "fallback must not overwrite choice");
    let badge = ui
        .state
        .last_tab_badge_rects
        .iter()
        .find(|(id, _)| *id == 42)
        .map(|(_, r)| *r)
        .expect("badge for event 42");
    let tab_rect = ui.state.last_tab_rect;
    let staff = egui::Rect::from_min_max(
        egui::Pos2::new(
            tab_rect.left(),
            tab_rect.top() + 1.0 + theme::TAB_HEADER_HEIGHT,
        ),
        tab_rect.max,
    );
    let expected_y = tab::string_y(0, 6, staff);
    assert!(
        (badge.center().y - expected_y).abs() <= 1.0,
        "OOB must render variant 0 (string 0): badge y {} vs {expected_y}",
        badge.center().y
    );
}

#[test]
fn tab_omitted_badge_shown_only_when_omitted_nonzero() {
    let ctx = egui::Context::default();
    apply_theme(&ctx);
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));

    let mut ui = tab_ui();
    let events = [
        NoteEvent {
            id: 1,
            midi: 36,
            start_sec: 1.0,
            end_sec: 2.0,
            avg_cents: 0.0,
            confidence: 0.9,
            is_active: false,
        },
        NoteEvent {
            id: 2,
            midi: 64,
            start_sec: 2.5,
            end_sec: 5.0,
            avg_cents: 0.0,
            confidence: 0.9,
            is_active: false,
        },
    ];
    let snap = tab_snapshot(&events);
    let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
    assert_eq!(
        ui.state.tab_cache.update(&events).omitted_count,
        1,
        "midi 36 is unplayable"
    );
    let omitted = ui.state.last_tab_omitted_rect;
    assert!(
        omitted.width() > 0.0,
        "omitted badge must render: {omitted:?}"
    );

    // Variant buttons share one baseline (and the collapsing header's centre line), with a
    // clear gap before the omitted label.
    let variants = ui.state.last_tab_variant_rects.clone();
    assert_eq!(variants.len(), 2, "fixture gives 2 variants");
    for pair in variants.windows(2) {
        assert!(
            (pair[0].center().y - pair[1].center().y).abs() < 1e-3,
            "variant buttons must share a vertical centre: {:?} vs {:?}",
            pair[0],
            pair[1]
        );
        assert!(
            (pair[0].top() - pair[1].top()).abs() < 1e-3,
            "variant buttons must share a top edge: {:?} vs {:?}",
            pair[0],
            pair[1]
        );
    }
    assert!(
        (variants[0].center().y - ui.state.last_tab_toggle_rect.center().y).abs() < 1e-3,
        "variant buttons must align with the collapsing header: {:?} vs {:?}",
        variants[0],
        ui.state.last_tab_toggle_rect
    );
    assert!(
        omitted.left() - variants.last().expect("variants").right() >= 8.0,
        "omitted label must keep >= 8 px from the variants: {omitted:?} vs {:?}",
        variants.last()
    );

    let mut ui = tab_ui();
    let playable = [events[1]];
    let snap = tab_snapshot(&playable);
    let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
    assert_eq!(ui.state.tab_cache.update(&playable).omitted_count, 0);
    assert_eq!(ui.state.last_tab_omitted_rect, egui::Rect::NOTHING);
}

#[test]
fn tab_empty_and_hostile_10k_events_render_without_panic() {
    let ctx = egui::Context::default();
    apply_theme(&ctx);
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));

    let mut ui = tab_ui();
    let snap = tab_snapshot(&[]);
    let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
    assert!(ui.state.last_tab_rect.height() > 0.0);
    assert!(ui.state.last_tab_badge_rects.is_empty());
    assert!(ui.state.last_tab_variant_rects.is_empty());

    let mut huge: Vec<NoteEvent> = Vec::with_capacity(10_000);
    for i in 0..10_000u64 {
        let start = if i % 97 == 0 {
            f64::NAN
        } else {
            i as f64 * 0.25
        };
        huge.push(NoteEvent {
            id: i + 1,
            midi: (40 + (i % 49)) as u8,
            start_sec: start,
            end_sec: start + 0.2,
            avg_cents: 0.0,
            confidence: 0.9,
            is_active: i == 9_999,
        });
    }
    let snap = tab_snapshot(&huge);
    let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
    assert!(ui.state.last_tab_rect.height() > 0.0);
    // Off-screen badges are culled; only the visible window is drawn.
    assert!(ui.state.last_tab_badge_rects.len() <= 100);
}

#[test]
fn tab_fret_badge_click_emits_audition_note() {
    let ctx = egui::Context::default();
    apply_theme(&ctx);
    let mut ui = tab_ui();
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
    let events = [NoteEvent {
        id: 42,
        midi: 64,
        start_sec: 2.5,
        end_sec: 5.0,
        avg_cents: 0.0,
        confidence: 0.9,
        is_active: false,
    }];
    let snap = tab_snapshot(&events);
    let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
    pin_view(&mut ui);
    let _ = run_frame_at(&ctx, &mut ui, &snap, rect, vec![], Some(0.1));
    let badge = ui
        .state
        .last_tab_badge_rects
        .iter()
        .find(|(id, _)| *id == 42)
        .map(|(_, r)| *r)
        .expect("badge for event 42");
    let act = click_at(&ctx, &mut ui, &snap, rect, badge.center());
    assert_eq!(act.audition_note.map(|e| e.id), Some(42));
    assert!(ui.state.last_clicked.is_some_and(|(id, _)| id == 42));
    let next = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
    assert!(next.audition_note.is_none(), "one-frame pulse");
}

#[test]
fn tab_badge_click_auditions_with_unsorted_event_ids() {
    let ctx = egui::Context::default();
    apply_theme(&ctx);
    let mut ui = tab_ui();
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
    // Ids descending: binary search alone would miss event 42.
    let events = [
        NoteEvent {
            id: 42,
            midi: 64,
            start_sec: 2.5,
            end_sec: 5.0,
            avg_cents: 0.0,
            confidence: 0.9,
            is_active: false,
        },
        NoteEvent {
            id: 7,
            midi: 60,
            start_sec: 1.0,
            end_sec: 2.0,
            avg_cents: 0.0,
            confidence: 0.9,
            is_active: false,
        },
    ];
    let snap = tab_snapshot(&events);
    let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
    pin_view(&mut ui);
    let _ = run_frame_at(&ctx, &mut ui, &snap, rect, vec![], Some(0.1));
    let badge = ui
        .state
        .last_tab_badge_rects
        .iter()
        .find(|(id, _)| *id == 42)
        .map(|(_, r)| *r)
        .expect("badge for event 42");
    let act = click_at(&ctx, &mut ui, &snap, rect, badge.center());
    assert_eq!(act.audition_note.map(|e| e.id), Some(42));
}

#[test]
fn tab_cache_skips_recompute_when_unchanged_or_live_note_sustains() {
    let events = [NoteEvent {
        id: 1,
        midi: 64,
        start_sec: 1.0,
        end_sec: 2.0,
        avg_cents: 0.0,
        confidence: 0.9,
        is_active: false,
    }];
    let mut cache = tab::TabCache::with_solver(fixture_solver);
    let _ = cache.update(&events);
    assert_eq!(cache.recompute_count(), 1);
    let _ = cache.update(&events);
    assert_eq!(cache.recompute_count(), 1, "unchanged events reuse cache");

    // Sustaining live note: end_sec/confidence drift must not recompute.
    let live = [NoteEvent {
        is_active: true,
        end_sec: 10.0,
        confidence: 0.5,
        ..events[0]
    }];
    let _ = cache.update(&live);
    assert_eq!(
        cache.recompute_count(),
        2,
        "going live changes fingerprint once"
    );
    let live2 = [NoteEvent {
        end_sec: 11.0,
        confidence: 0.99,
        ..live[0]
    }];
    let _ = cache.update(&live2);
    assert_eq!(
        cache.recompute_count(),
        2,
        "sustaining live note must not recompute"
    );

    // Finished note: end_sec/confidence are fingerprinted again.
    let done = [NoteEvent {
        is_active: false,
        end_sec: 12.0,
        confidence: 0.8,
        ..live2[0]
    }];
    let _ = cache.update(&done);
    assert_eq!(cache.recompute_count(), 3);

    // UI level: two frames with identical events reuse the cached arrangement.
    let ctx = egui::Context::default();
    apply_theme(&ctx);
    let mut ui = tab_ui();
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
    let snap = tab_snapshot(&events);
    let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
    let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
    assert_eq!(ui.state.tab_cache.recompute_count(), 1);
}

fn key_event(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers,
    }
}

#[test]
fn shortcuts_ctrl_s_and_ctrl_o_and_space_work_and_respect_focus() {
    let ctx = egui::Context::default();
    apply_theme(&ctx);
    let mut ui = NotefyUi::new();
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
    let event = NoteEvent {
        id: 1,
        midi: 69,
        start_sec: 0.0,
        end_sec: 1.0,
        avg_cents: 0.0,
        confidence: 1.0,
        is_active: false,
    };
    let mut snapshot = base_snapshot(0.0);
    snapshot.events = std::slice::from_ref(&event);
    snapshot.record_armed = false;

    let space = run_frame(
        &ctx,
        &mut ui,
        &snapshot,
        rect,
        vec![key_event(egui::Key::Space, egui::Modifiers::NONE)],
    );
    assert!(space.toggle_playback);

    let mut ctrl = egui::Modifiers::NONE;
    ctrl.ctrl = true;
    ctrl.command = true;
    let save = run_frame_at_mods(
        &ctx,
        &mut ui,
        &snapshot,
        rect,
        vec![key_event(egui::Key::S, ctrl)],
        None,
        ctrl,
    );
    assert!(save.export_midi);
    let open = run_frame_at_mods(
        &ctx,
        &mut ui,
        &snapshot,
        rect,
        vec![key_event(egui::Key::O, ctrl)],
        None,
        ctrl,
    );
    assert!(open.open_audio);

    // A focused text field owns Space; global playback must not steal it.
    let mut text = String::new();
    let mut notefy = NotefyUi::new();
    let mut actions = UiActions::default();
    let _ = ctx.run(
        egui::RawInput {
            screen_rect: Some(rect),
            events: vec![
                egui::Event::PointerMoved(egui::pos2(20.0, 20.0)),
                egui::Event::PointerButton {
                    pos: egui::pos2(20.0, 20.0),
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::PointerButton {
                    pos: egui::pos2(20.0, 20.0),
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.add(egui::TextEdit::singleline(&mut text));
            });
        },
    );
    let _ = ctx.run(
        egui::RawInput {
            screen_rect: Some(rect),
            events: vec![
                egui::Event::PointerMoved(egui::pos2(20.0, 20.0)),
                egui::Event::PointerButton {
                    pos: egui::pos2(20.0, 20.0),
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::PointerButton {
                    pos: egui::pos2(20.0, 20.0),
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
                key_event(egui::Key::Space, egui::Modifiers::NONE),
            ],
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    ui.add(egui::TextEdit::singleline(&mut text));
                    actions = notefy.show(ui, &snapshot);
                });
        },
    );
    assert!(!actions.toggle_playback);
}

#[test]
fn reanalysis_banner_emits_confirm_and_dismiss() {
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
    let mut snapshot = base_snapshot(0.0);
    snapshot.reanalysis_pending_confirm = true;

    let ctx = egui::Context::default();
    apply_theme(&ctx);
    let mut ui = NotefyUi::new();
    let _ = run_frame(&ctx, &mut ui, &snapshot, rect, vec![]);
    let confirm = ui.last_reanalysis_buttons.0;
    assert!(click_at(&ctx, &mut ui, &snapshot, rect, confirm.center()).confirm_reanalysis);

    let ctx = egui::Context::default();
    apply_theme(&ctx);
    let mut ui = NotefyUi::new();
    let _ = run_frame(&ctx, &mut ui, &snapshot, rect, vec![]);
    let dismiss = ui.last_reanalysis_buttons.1;
    assert!(click_at(&ctx, &mut ui, &snapshot, rect, dismiss.center()).dismiss_reanalysis);
}

#[test]
fn reanalysis_warning_banner_uses_amber_styling_spacing_and_hand_cursor() {
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
    let mut snapshot = base_snapshot(0.0);
    snapshot.reanalysis_pending_confirm = true;

    let ctx = egui::Context::default();
    apply_theme(&ctx);
    let mut ui = NotefyUi::new();
    let shapes = frame_shapes(&ctx, &mut ui, &snapshot, rect);

    let filled = |fill: egui::Color32| -> Vec<egui::Rect> {
        shapes
            .iter()
            .filter_map(|s| match s {
                egui::Shape::Rect(r) if r.fill == fill => Some(r.rect),
                _ => None,
            })
            .collect()
    };

    // Banner fill and its 1 px amber bottom border.
    let banner_fill = filled(theme::WARNING_BANNER_BG);
    assert!(
        banner_fill
            .iter()
            .any(|r| r.width() > 800.0 && r.height() > 20.0),
        "warning banner must use WARNING_BANNER_BG across the bar: {banner_fill:?}"
    );
    let banner_rect = *banner_fill
        .iter()
        .find(|r| r.width() > 800.0 && r.height() > 20.0)
        .expect("banner rect");
    assert!(
        shapes.iter().any(|s| match s {
            egui::Shape::LineSegment { points, stroke } => {
                stroke.color == theme::TUNE_AMBER
                    && stroke.width == 1.0
                    && (points[0].y - (banner_rect.bottom() - 0.5)).abs() < 0.5
            }
            _ => false,
        }),
        "banner must paint a 1 px TUNE_AMBER bottom border"
    );
    assert!(
        filled(theme::TUNE_AMBER).is_empty(),
        "text must not fill rects"
    );

    // Amber warning text.
    assert!(
        shapes.iter().any(|s| match s {
            egui::Shape::Text(t) =>
                t.galley.text().contains("Settings changed")
                    && t.galley
                        .job
                        .sections
                        .iter()
                        .any(|sec| sec.format.color == theme::TUNE_AMBER),
            _ => false,
        }),
        "warning text must render in TUNE_AMBER"
    );

    // Destructive / primary button fills.
    assert!(
        !filled(theme::BTN_DESTRUCTIVE_BG).is_empty(),
        "Re-analyze button must use the destructive fill"
    );
    assert!(
        !filled(theme::BTN_PRIMARY_BG).is_empty(),
        "Keep edits button must use the primary fill"
    );

    // Spacing and hover cursors.
    let (confirm, dismiss) = ui.last_reanalysis_buttons;
    assert!(
        dismiss.left() - confirm.right() >= 6.0,
        "buttons need >= 6 px horizontal gap: {confirm:?} {dismiss:?}"
    );
    for pos in [confirm.center(), dismiss.center()] {
        assert_eq!(
            hover_cursor(&ctx, &mut ui, &snapshot, rect, pos),
            egui::CursorIcon::PointingHand,
            "hovering a banner button must show a pointing hand"
        );
    }

    // Narrow viewport wraps without NaN or zero-sized buttons.
    let ctx = egui::Context::default();
    apply_theme(&ctx);
    let mut ui = NotefyUi::new();
    let narrow = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(480.0, 300.0));
    let _ = run_frame(&ctx, &mut ui, &snapshot, narrow, vec![]);
    for r in [ui.last_reanalysis_buttons.0, ui.last_reanalysis_buttons.1] {
        assert!(
            r.width() > 0.0 && r.height() > 0.0 && r.min.x.is_finite() && r.min.y.is_finite(),
            "narrow banner button must stay clickable: {r:?}"
        );
    }
}

#[test]
fn piano_roll_header_toggles_and_expanded_tab_fills_freed_height() {
    let ctx = egui::Context::default();
    apply_theme(&ctx);
    let mut ui = tab_ui(); // Guitar Tab expanded.
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 520.0));
    let snap = tab_snapshot(&[]);

    let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
    let header = ui.state.last_piano_toggle_rect;
    assert!(
        header.width() > 0.0 && header.height() > 0.0,
        "Piano Roll header must render: {header:?}"
    );
    assert!(ui.show_piano(), "Piano Roll defaults to expanded");
    assert!(
        header.height() <= theme::PIANO_HEADER_HEIGHT,
        "header must fit the 24 px bar: {header:?}"
    );
    assert!(
        ui.state.last_ruler_rect.bottom() <= header.top(),
        "time ruler must sit above the Piano Roll header: {:?} {header:?}",
        ui.state.last_ruler_rect
    );
    assert_eq!(
        hover_cursor(&ctx, &mut ui, &snap, rect, header.center()),
        egui::CursorIcon::PointingHand,
        "Piano Roll header hover must show a pointing hand"
    );
    let post_hud = rect.height() - ui.state.last_ruler_rect.top();
    assert!(
        ui.state.last_tab_rect.height() <= post_hud * theme::TAB_MAX_HEIGHT_FRAC + 1.0,
        "expanded Piano Roll keeps the clamped Tab height"
    );

    // Click emits a one-frame pulse; the host owns the flip.
    let act = click_at(&ctx, &mut ui, &snap, rect, header.center());
    assert!(act.toggle_piano);
    assert!(ui.show_piano(), "click must not flip show_piano locally");
    let next = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
    assert!(!next.toggle_piano, "toggle is a one-frame pulse");

    // Host collapses: Guitar Tab reclaims the freed height (no 60% cap, no splitter).
    ui.set_show_piano(false);
    let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
    let post_hud = rect.height() - ui.state.last_ruler_rect.top();
    let tab_rect = ui.state.last_tab_rect;
    assert!(
        ui.state.last_ruler_rect.bottom() <= ui.state.last_piano_toggle_rect.top(),
        "ruler stays above the collapsed Piano Roll header"
    );
    assert!(
        (ui.state.last_piano_toggle_rect.bottom() - ui.state.last_ruler_rect.bottom()).abs()
            <= theme::PIANO_HEADER_HEIGHT + 1.0,
        "collapsed header keeps its 24 px row: {:?}",
        ui.state.last_piano_toggle_rect
    );
    assert!(
        tab_rect.height() > post_hud * theme::TAB_MAX_HEIGHT_FRAC,
        "collapsed Piano Roll must let Tab exceed 60% of post-HUD {post_hud}: {tab_rect:?}"
    );
    assert!(
        (tab_rect.height() - (rect.bottom() - theme::SCROLLBAR_HEIGHT - tab_rect.top())).abs()
            <= 1.0,
        "Tab must fill the remaining height above the bottom scrollbar: {tab_rect:?}"
    );
    let scrollbar = ui.state.last_scrollbar_rect;
    assert!(
        scrollbar.top() >= tab_rect.bottom() - 0.5,
        "scrollbar sits BELOW the collapsed Piano Roll's Guitar Tab: {scrollbar:?} {tab_rect:?}"
    );
    assert!(
        (scrollbar.bottom() - rect.bottom()).abs() < 0.5,
        "scrollbar is the bottom strip: {scrollbar:?}"
    );
    assert_ne!(
        hover_cursor(
            &ctx,
            &mut ui,
            &snap,
            rect,
            egui::pos2(tab_rect.center().x, tab_rect.top())
        ),
        egui::CursorIcon::ResizeVertical,
        "splitter must be inert while Piano Roll is collapsed"
    );

    // Both panels collapsed: headers, ruler and scrollbar stack without overlap.
    ui.set_show_tab(false);
    let _ = run_frame(&ctx, &mut ui, &snap, rect, vec![]);
    let piano_header = ui.state.last_piano_toggle_rect;
    let ruler = ui.state.last_ruler_rect;
    let tab_header = ui.state.last_tab_toggle_rect;
    let tab_panel = ui.state.last_tab_rect;
    assert!(piano_header.width() > 0.0 && ruler.height() > 0.0);
    assert!(tab_header.width() > 0.0 && tab_panel.height() > 0.0);
    assert!(
        (tab_panel.height() - (theme::TAB_HEADER_HEIGHT + 1.0)).abs() < 0.5,
        "collapsed Tab is only its header: {tab_panel:?}"
    );
    assert!(
        ruler.bottom() <= piano_header.top() && piano_header.bottom() <= tab_panel.top(),
        "ruler, Piano Roll header and Tab must not overlap: {ruler:?} {piano_header:?} {tab_panel:?}"
    );
    assert!(
        ui.state.last_scrollbar_rect.width() > 0.0,
        "scrollbar stays visible when both panels are collapsed"
    );
}
