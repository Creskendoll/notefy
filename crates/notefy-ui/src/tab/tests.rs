use super::*;
use crate::NotefyUi;
use notefy_dsp::tab::{TabArrangement, TabNote, TabVariant};

fn event(id: u64, midi: u8, start_sec: f64, end_sec: f64, is_active: bool) -> NoteEvent {
    NoteEvent {
        id,
        midi,
        start_sec,
        end_sec,
        avg_cents: 0.0,
        confidence: 0.9,
        is_active,
    }
}

fn solver(events: &[NoteEvent], profile: &InstrumentProfile) -> TabArrangement {
    let notes = events
        .iter()
        .filter_map(|event| {
            let (string_idx, fret) = *profile.positions_for_midi(event.midi).first()?;
            Some(TabNote {
                event_id: event.id,
                midi: event.midi,
                string_idx,
                fret,
                start_sec: event.start_sec,
            })
        })
        .collect();
    TabArrangement {
        variants: vec![TabVariant {
            notes,
            mean_fret: 0.0,
            median_fret: 0.0,
        }],
        omitted_count: 0,
    }
}

fn snapshot(events: &[NoteEvent], now_sec: f64) -> VisualizerSnapshot<'_> {
    VisualizerSnapshot {
        current_pitch: None,
        active_note: None,
        active_notes: &[],
        events,
        now_sec,
        accidental_style: notefy_dsp::AccidentalStyle::Sharps,
        follow_host: true,
        loading: None,
    }
}

fn ui() -> NotefyUi {
    let mut ui = NotefyUi::new();
    ui.state.tab_cache = TabCache::with_solver(solver);
    ui
}

fn frame(
    ctx: &egui::Context,
    ui_state: &mut NotefyUi,
    snapshot: &VisualizerSnapshot<'_>,
    screen_rect: Rect,
    events: Vec<egui::Event>,
    modifiers: egui::Modifiers,
) -> egui::FullOutput {
    ctx.run(
        egui::RawInput {
            screen_rect: Some(screen_rect),
            events,
            modifiers,
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    let mut actions = UiActions::default();
                    show(ui, snapshot, &mut ui_state.state, &mut actions);
                });
        },
    )
}

fn screen_rect() -> Rect {
    Rect::from_min_size(Pos2::ZERO, egui::vec2(900.0, 520.0))
}

fn canvas_rect(ui: &NotefyUi) -> Rect {
    Rect::from_min_max(
        Pos2::new(
            ui.state.last_tab_rect.left() + theme::GUTTER_WIDTH,
            ui.state.last_tab_rect.top() + 1.0 + theme::TAB_HEADER_HEIGHT,
        ),
        ui.state.last_tab_rect.max,
    )
}

fn pointer_button(
    pos: Pos2,
    button: egui::PointerButton,
    pressed: bool,
    modifiers: egui::Modifiers,
) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers,
    }
}

#[test]
fn variant_tooltip_omits_avg() {
    let tooltip = variant_tooltip(3, 7);
    assert_eq!(tooltip, "Frets 3–7");
    assert!(!tooltip.contains("avg"));
    assert_eq!(variant_tooltip(0, 0), "Frets 0–0");
}

#[test]
fn badge_tooltip_omits_timestamp() {
    let note = TabNote {
        event_id: 1,
        midi: 64,
        string_idx: 2,
        fret: 5,
        start_sec: 1.25,
    };
    let profile = InstrumentProfile::guitar_6_standard();
    let tooltip = badge_tooltip_text(&note, &profile, notefy_dsp::AccidentalStyle::Sharps);
    assert_eq!(tooltip, "E4 · String 3 (G) · Fret 5");
}

#[test]
fn hovering_variant_button_sets_pointing_hand() {
    let ctx = egui::Context::default();
    let mut ui = ui();
    let event = event(1, 64, 1.0, 3.0, false);
    let events = [event];
    let snapshot = snapshot(&events, 10.0);
    let _ = frame(
        &ctx,
        &mut ui,
        &snapshot,
        screen_rect(),
        Vec::new(),
        egui::Modifiers::NONE,
    );
    let button = ui.state.last_tab_variant_rects[0].center();

    let output = frame(
        &ctx,
        &mut ui,
        &snapshot,
        screen_rect(),
        vec![egui::Event::PointerMoved(button)],
        egui::Modifiers::NONE,
    );
    assert_eq!(
        output.platform_output.cursor_icon,
        egui::CursorIcon::PointingHand
    );
}

#[test]
fn badge_extends_to_note_duration() {
    let ctx = egui::Context::default();
    let mut ui = ui();
    let event = event(1, 64, 1.0, 3.0, false);
    let events = [event];
    let snapshot = snapshot(&events, 10.0);
    let _ = frame(
        &ctx,
        &mut ui,
        &snapshot,
        screen_rect(),
        Vec::new(),
        egui::Modifiers::NONE,
    );
    let canvas = canvas_rect(&ui);
    let badge = ui.state.last_tab_badge_rects[0].1;
    let expected_start = timeline::time_to_x(1.0, 10.0, 10.0, canvas);
    let expected_width = canvas.width() * 2.0 / 10.0;
    assert!((badge.left() - expected_start).abs() <= 1.0);
    assert!((badge.width() - expected_width).abs() <= 1.0);
}

#[test]
fn short_note_uses_min_badge_width() {
    let ctx = egui::Context::default();
    let mut ui = ui();
    let event = event(1, 64, 1.0, 1.05, false);
    let events = [event];
    let snapshot = snapshot(&events, 10.0);
    let _ = frame(
        &ctx,
        &mut ui,
        &snapshot,
        screen_rect(),
        Vec::new(),
        egui::Modifiers::NONE,
    );
    let badge = ui.state.last_tab_badge_rects[0].1;
    assert_eq!(badge.width(), theme::TAB_BADGE_MIN_WIDTH);
}

#[test]
fn tab_canvas_ctrl_wheel_zooms_and_middle_drag_pans() {
    let ctx = egui::Context::default();
    let mut ui = ui();
    ui.state.view_start_sec = 10.0;
    ui.state.view_span_sec = 10.0;
    ui.state.follow_live = false;
    ui.state.auto_focus = false;
    let event = event(1, 64, 20.0, 40.0, false);
    let events = [event];
    let snapshot = snapshot(&events, 100.0);
    let _ = frame(
        &ctx,
        &mut ui,
        &snapshot,
        screen_rect(),
        Vec::new(),
        egui::Modifiers::NONE,
    );
    let canvas = canvas_rect(&ui);
    let pointer = Pos2::new(canvas.center().x, canvas.bottom() - 5.0);
    let initial_span = ui.state.view_span_sec;
    let _ = frame(
        &ctx,
        &mut ui,
        &snapshot,
        screen_rect(),
        vec![
            egui::Event::PointerMoved(pointer),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, 1.0),
                modifiers: egui::Modifiers::CTRL,
            },
        ],
        egui::Modifiers::CTRL,
    );
    assert!(ui.state.view_span_sec < initial_span);

    let start_before_plain_wheel = ui.state.view_start_sec;
    let _ = frame(
        &ctx,
        &mut ui,
        &snapshot,
        screen_rect(),
        vec![
            egui::Event::PointerMoved(pointer),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, 1.0),
                modifiers: egui::Modifiers::NONE,
            },
        ],
        egui::Modifiers::NONE,
    );
    assert!(ui.state.view_start_sec < start_before_plain_wheel);

    let start_before_shift_wheel = ui.state.view_start_sec;
    let _ = frame(
        &ctx,
        &mut ui,
        &snapshot,
        screen_rect(),
        vec![
            egui::Event::PointerMoved(pointer),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(-1.0, 0.0),
                modifiers: egui::Modifiers::SHIFT,
            },
        ],
        egui::Modifiers::SHIFT,
    );
    assert!(ui.state.view_start_sec > start_before_shift_wheel);

    let start_before_drag = ui.state.view_start_sec;
    let end = pointer + egui::vec2(60.0, 0.0);
    let _ = frame(
        &ctx,
        &mut ui,
        &snapshot,
        screen_rect(),
        vec![
            egui::Event::PointerMoved(pointer),
            pointer_button(
                pointer,
                egui::PointerButton::Middle,
                true,
                egui::Modifiers::NONE,
            ),
        ],
        egui::Modifiers::NONE,
    );
    let _ = frame(
        &ctx,
        &mut ui,
        &snapshot,
        screen_rect(),
        vec![egui::Event::PointerMoved(end)],
        egui::Modifiers::NONE,
    );
    assert!(ui.state.view_start_sec < start_before_drag);
    assert_eq!(ui.state.view.0, 48.0, "tab drag must not pan pitch");
    assert!(!ui.state.auto_focus);
}

#[test]
fn tab_canvas_ctrl_right_click_zooms_to_fit() {
    let ctx = egui::Context::default();
    let mut ui = ui();
    ui.state.view_start_sec = 10.0;
    ui.state.view_span_sec = 10.0;
    ui.state.follow_live = false;
    ui.state.auto_focus = false;
    let events = [
        event(1, 60, 2.0, 5.0, false),
        event(2, 67, 8.0, 10.0, false),
    ];
    let snapshot = snapshot(&events, 100.0);
    let _ = frame(
        &ctx,
        &mut ui,
        &snapshot,
        screen_rect(),
        Vec::new(),
        egui::Modifiers::NONE,
    );
    let canvas = canvas_rect(&ui);
    let pos = Pos2::new(canvas.center().x, canvas.bottom() - 5.0);
    let _ = frame(
        &ctx,
        &mut ui,
        &snapshot,
        screen_rect(),
        vec![
            egui::Event::PointerMoved(pos),
            pointer_button(
                pos,
                egui::PointerButton::Secondary,
                true,
                egui::Modifiers::CTRL,
            ),
        ],
        egui::Modifiers::CTRL,
    );
    let _ = frame(
        &ctx,
        &mut ui,
        &snapshot,
        screen_rect(),
        vec![pointer_button(
            pos,
            egui::PointerButton::Secondary,
            false,
            egui::Modifiers::CTRL,
        )],
        egui::Modifiers::CTRL,
    );
    assert!(ui.state.view_span_sec < 10.0);
    assert!(ui.state.view_start_sec < 2.0);
    assert!(ui.state.view.0 < 60.0);
    assert!(!ui.state.follow_live);
}
