use super::*;
use crate::NotefyUi;
use notefy_dsp::tab::{
    InstrumentLibrary, TabArrangement, TabNote, TabVariant, BUILTIN_BASS_4_ID, BUILTIN_GUITAR_6_ID,
    MAX_STRINGS, MAX_STRING_MIDI, MIN_STRING_MIDI,
};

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
        is_playing: false,
        reanalysis_pending_confirm: false,
        external_file_hovering: false,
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

#[test]
fn tab_cache_recomputes_on_profile_change() {
    let mut cache = TabCache::with_solver(solver);
    let events = [event(1, 28, 1.0, 2.0, false)];
    cache.update(&events);
    let before = cache.recompute_count();

    cache.set_profile(InstrumentProfile::bass_4_standard());
    cache.update(&events);

    assert_eq!(cache.recompute_count(), before + 1);
    assert_eq!(cache.arrangement.variants[0].notes[0].string_idx, 3);
    assert_eq!(cache.arrangement.variants[0].notes[0].fret, 0);
}

#[test]
fn selecting_instrument_updates_profile_and_recomputes_tabs() {
    let mut ui = ui();
    let events = [event(1, 28, 1.0, 2.0, false)];
    ui.state.tab_cache.update(&events);
    let before = ui.state.tab_cache.recompute_count();
    let entry = InstrumentLibrary::builtin_entries()
        .into_iter()
        .find(|entry| entry.id == BUILTIN_BASS_4_ID)
        .unwrap();
    let mut actions = UiActions::default();

    select_instrument(&entry, &mut ui.state, &mut actions);
    ui.state.tab_cache.update(&events);

    assert_eq!(ui.state.tab_cache.profile().strings, [43, 38, 33, 28]);
    assert_eq!(ui.state.tab_cache.recompute_count(), before + 1);
    assert_eq!(
        actions.instrument_action,
        Some(crate::InstrumentAction::Select {
            id: BUILTIN_BASS_4_ID.to_owned()
        })
    );
    assert_eq!(ui.state.active_instrument_id, BUILTIN_BASS_4_ID);
    assert_eq!(
        ui.state.tab_cache.arrangement.variants[0].notes[0].string_idx,
        3
    );
}

#[test]
fn string_editor_add_remove_and_pitch_bounds() {
    let guitar = InstrumentProfile::guitar_6_standard();
    let seven = editor::add_string(&guitar).unwrap();
    assert_eq!(seven.strings.len(), 7);
    assert_eq!(seven.strings[6], 35);
    assert!(editor::add_string(&InstrumentProfile::from_strings(
        "Many".to_owned(),
        vec![40; MAX_STRINGS],
        24
    ))
    .is_none());

    let lowered = editor::set_string_midi(&guitar, 5, MIN_STRING_MIDI).unwrap();
    assert!(editor::set_string_midi(&lowered, 5, MIN_STRING_MIDI - 1).is_none());
    let raised = editor::set_string_midi(&guitar, 5, MAX_STRING_MIDI).unwrap();
    assert!(editor::set_string_midi(&raised, 5, MAX_STRING_MIDI + 1).is_none());

    let six = editor::remove_string(&seven, 6).unwrap();
    assert_eq!(six.strings, guitar.strings);
    assert!(editor::remove_string(
        &InstrumentProfile::from_strings("One".to_owned(), vec![40], 24),
        0
    )
    .is_none());
}

#[test]
fn string_editor_save_as_rename_delete_actions() {
    let entries = InstrumentLibrary::new().all_entries();
    let profile = InstrumentProfile::guitar_6_standard();
    let mut prompt = editor::StringEditorState {
        prompt: editor::NamePrompt::SaveAs("Drop D".to_owned()),
        error: None,
    };
    assert_eq!(
        editor::confirm_name_prompt(&mut prompt, &entries, BUILTIN_GUITAR_6_ID, &profile),
        Some(crate::InstrumentAction::SaveAsNew {
            name: "Drop D".to_owned(),
            strings: profile.strings.clone(),
            max_fret: profile.max_fret,
        })
    );
    let custom = InstrumentLibrary::new()
        .save_new("Drop D", profile.strings.clone(), profile.max_fret)
        .unwrap();
    let mut rename = editor::StringEditorState {
        prompt: editor::NamePrompt::Rename("Drop D Heavy".to_owned()),
        error: None,
    };
    assert_eq!(
        editor::confirm_name_prompt(
            &mut rename,
            &[entries[0].clone(), custom.clone()],
            &custom.id,
            &profile
        ),
        Some(crate::InstrumentAction::RenameCustom {
            id: custom.id.clone(),
            new_name: "Drop D Heavy".to_owned(),
        })
    );
    assert_eq!(
        editor::update_custom_action(&custom, &profile),
        crate::InstrumentAction::UpdateCustom {
            id: custom.id.clone(),
            strings: profile.strings.clone(),
            max_fret: profile.max_fret,
        }
    );
    assert_eq!(editor::save_custom_action(&custom, &profile, false), None);
    assert_eq!(
        editor::save_custom_action(&custom, &profile, true),
        Some(crate::InstrumentAction::UpdateCustom {
            id: custom.id.clone(),
            strings: profile.strings.clone(),
            max_fret: profile.max_fret,
        })
    );
    assert_eq!(
        editor::delete_custom_action(&custom),
        crate::InstrumentAction::DeleteCustom { id: custom.id }
    );
}

#[test]
fn string_editor_rejects_empty_and_duplicate_names() {
    let entries = InstrumentLibrary::new().all_entries();
    let profile = InstrumentProfile::guitar_6_standard();
    for name in ["  ", "bass (4-string standard)"] {
        let mut prompt = editor::StringEditorState {
            prompt: editor::NamePrompt::SaveAs(name.to_owned()),
            error: None,
        };
        assert!(
            editor::confirm_name_prompt(&mut prompt, &entries, BUILTIN_GUITAR_6_ID, &profile)
                .is_none()
        );
        assert!(prompt.error.is_some());
        assert!(matches!(prompt.prompt, editor::NamePrompt::SaveAs(_)));
    }
}
