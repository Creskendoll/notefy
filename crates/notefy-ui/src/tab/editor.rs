use egui::RichText;
use notefy_dsp::tab::{
    InstrumentEntry, InstrumentError, InstrumentProfile, MAX_INSTRUMENT_NAME_LEN, MAX_STRINGS,
    MAX_STRING_MIDI, MIN_STRINGS, MIN_STRING_MIDI,
};
use notefy_dsp::AccidentalStyle;

use crate::{theme, InstrumentAction, NotefyViewState, UiActions, VisualizerSnapshot};

#[derive(Debug, Clone, Default)]
pub(crate) struct StringEditorState {
    pub(crate) prompt: NamePrompt,
    pub(crate) error: Option<String>,
}

fn primary_button(text: &str) -> egui::Button<'_> {
    egui::Button::new(text).fill(theme::BTN_PRIMARY_BG)
}

fn destructive_button(text: &str) -> egui::Button<'_> {
    egui::Button::new(text).fill(theme::BTN_DESTRUCTIVE_BG)
}

fn with_hand_cursor(ui: &egui::Ui, resp: egui::Response) -> egui::Response {
    if resp.enabled() && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

#[derive(Debug, Clone, Default)]
pub(crate) enum NamePrompt {
    #[default]
    None,
    SaveAs(String),
    Rename(String),
}

pub(crate) fn show(
    ctx: &egui::Context,
    header_rect: egui::Rect,
    snapshot: &VisualizerSnapshot<'_>,
    state: &mut NotefyViewState,
    actions: &mut UiActions,
) {
    let mut open = state.instrument_editor_open;
    egui::Window::new(RichText::new(state.tab_cache.profile().name.to_owned()).size(14.0))
        .id(egui::Id::new("tab_instrument_editor"))
        .collapsible(false)
        .resizable(false)
        .default_width(260.0)
        .default_pos(header_rect.left_bottom() + egui::vec2(8.0, 2.0))
        .open(&mut open)
        .show(ctx, |ui| {
            let profile = state.tab_cache.profile().clone();
            let strings_changed = draw_strings(ui, &profile, snapshot.accidental_style);
            if let Some(strings) = strings_changed {
                apply_strings(state, actions, &profile, strings);
            }

            let profile = state.tab_cache.profile().clone();
            let add = ui.add_enabled(
                profile.strings.len() < MAX_STRINGS,
                egui::Button::new("+ Add String"),
            );
            let add = with_hand_cursor(ui, add);
            if add.clicked() {
                if let Some(updated) = add_string(&profile) {
                    apply_profile(state, actions, updated);
                }
            }

            ui.separator();
            draw_actions(ui, state, actions);
        });
    state.instrument_editor_open = open;
}

fn draw_strings(
    ui: &mut egui::Ui,
    profile: &InstrumentProfile,
    accidental_style: AccidentalStyle,
) -> Option<Vec<u8>> {
    let mut strings = profile.strings.clone();
    let mut changed = false;
    egui::ScrollArea::vertical()
        .max_height(200.0)
        .show(ui, |ui| {
            let mut remove = None;
            for (index, midi) in profile.strings.iter().copied().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(InstrumentProfile::default_string_label(
                            midi,
                            accidental_style,
                        ))
                        .monospace()
                        .strong(),
                    );
                    let dec = ui.add_enabled(midi > MIN_STRING_MIDI, egui::Button::new("-"));
                    let dec = with_hand_cursor(ui, dec);
                    if dec.clicked() {
                        strings[index] = midi - 1;
                        changed = true;
                    }
                    let inc = ui.add_enabled(midi < MAX_STRING_MIDI, egui::Button::new("+"));
                    let inc = with_hand_cursor(ui, inc);
                    if inc.clicked() {
                        strings[index] = midi + 1;
                        changed = true;
                    }
                    let del = ui
                        .add_enabled(profile.strings.len() > MIN_STRINGS, destructive_button("×"));
                    let del = with_hand_cursor(ui, del);
                    if del.clicked() {
                        remove = Some(index);
                    }
                });
            }
            if let Some(index) = remove {
                strings.remove(index);
                changed = true;
            }
        });
    changed.then_some(strings)
}

fn draw_actions(ui: &mut egui::Ui, state: &mut NotefyViewState, actions: &mut UiActions) {
    let active_entry = state
        .instrument_entries
        .iter()
        .find(|entry| entry.id == state.active_instrument_id)
        .cloned();
    let profile = state.tab_cache.profile().clone();
    let dirty = active_entry.as_ref().is_some_and(|entry| {
        entry.profile.strings != profile.strings || entry.profile.max_fret != profile.max_fret
    });

    ui.horizontal_wrapped(|ui| match active_entry {
        Some(entry) if entry.is_builtin => {
            let save_as = ui.add(primary_button("Save As..."));
            let save_as = with_hand_cursor(ui, save_as);
            if save_as.clicked() {
                state.instrument_editor.prompt =
                    NamePrompt::SaveAs(format!("{} Custom", entry.profile.name));
                state.instrument_editor.error = None;
            }
            let reset = ui.add_visible(dirty, destructive_button("Reset"));
            let reset = with_hand_cursor(ui, reset);
            if reset.clicked() {
                select_entry(&entry, state, actions);
            }
        }
        Some(entry) => {
            let save = ui.add_enabled(dirty, primary_button("Save"));
            let save = with_hand_cursor(ui, save);
            if save.clicked() {
                if let Some(action) = save_custom_action(&entry, &profile, dirty) {
                    actions.instrument_action = Some(action);
                }
            }
            let save_as = ui.add(primary_button("Save As..."));
            let save_as = with_hand_cursor(ui, save_as);
            if save_as.clicked() {
                state.instrument_editor.prompt =
                    NamePrompt::SaveAs(format!("{} Copy", entry.profile.name));
                state.instrument_editor.error = None;
            }
            let rename = ui.button("Rename");
            let rename = with_hand_cursor(ui, rename);
            if rename.clicked() {
                state.instrument_editor.prompt = NamePrompt::Rename(entry.profile.name.clone());
                state.instrument_editor.error = None;
            }
            let delete = ui.add(destructive_button("Delete"));
            let delete = with_hand_cursor(ui, delete);
            if delete.clicked() {
                actions.instrument_action = Some(delete_custom_action(&entry));
            }
        }
        None => {}
    });

    draw_name_prompt(ui, state, actions);
}

fn draw_name_prompt(ui: &mut egui::Ui, state: &mut NotefyViewState, actions: &mut UiActions) {
    let name = match &mut state.instrument_editor.prompt {
        NamePrompt::None => return,
        NamePrompt::SaveAs(name) | NamePrompt::Rename(name) => name,
    };
    let response = ui.add(
        egui::TextEdit::singleline(name)
            .id(egui::Id::new("tab_instrument_name"))
            .desired_width(f32::INFINITY)
            .char_limit(MAX_INSTRUMENT_NAME_LEN),
    );
    let (mut confirm_clicked, mut cancel_clicked) = (false, false);
    ui.horizontal(|ui| {
        let cancel = ui.button("Cancel");
        let cancel = with_hand_cursor(ui, cancel);
        cancel_clicked = cancel.clicked();
        let confirm = ui.add(primary_button("Confirm"));
        let confirm = with_hand_cursor(ui, confirm);
        confirm_clicked = confirm.clicked();
    });
    let enter = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let escape = response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape));
    if cancel_clicked || escape {
        state.instrument_editor.prompt = NamePrompt::None;
        state.instrument_editor.error = None;
    } else if confirm_clicked || enter {
        if let Some(action) = confirm_name_prompt(
            &mut state.instrument_editor,
            &state.instrument_entries,
            &state.active_instrument_id,
            &state.tab_cache.profile,
        ) {
            actions.instrument_action = Some(action);
        }
    }
    if let Some(error) = &state.instrument_editor.error {
        ui.colored_label(theme::TUNE_RED, error);
    }
}

fn apply_strings(
    state: &mut NotefyViewState,
    actions: &mut UiActions,
    current: &InstrumentProfile,
    strings: Vec<u8>,
) {
    apply_profile(
        state,
        actions,
        InstrumentProfile::from_strings(current.name.clone(), strings, current.max_fret),
    );
}

fn apply_profile(state: &mut NotefyViewState, actions: &mut UiActions, profile: InstrumentProfile) {
    let strings = profile.strings.clone();
    let max_fret = profile.max_fret;
    state.tab_cache.set_profile(profile);
    actions.instrument_action = Some(InstrumentAction::EditWorking { strings, max_fret });
}

fn select_entry(entry: &InstrumentEntry, state: &mut NotefyViewState, actions: &mut UiActions) {
    state.active_instrument_id.clone_from(&entry.id);
    state.tab_cache.set_profile(entry.profile.clone());
    actions.instrument_action = Some(InstrumentAction::Select {
        id: entry.id.clone(),
    });
}

pub(super) fn add_string(profile: &InstrumentProfile) -> Option<InstrumentProfile> {
    if profile.strings.len() >= MAX_STRINGS {
        return None;
    }
    let mut strings = profile.strings.clone();
    strings.push(InstrumentProfile::suggested_next_string_midi(&strings));
    Some(InstrumentProfile::from_strings(
        profile.name.clone(),
        strings,
        profile.max_fret,
    ))
}

#[cfg(test)]
pub(crate) fn remove_string(
    profile: &InstrumentProfile,
    index: usize,
) -> Option<InstrumentProfile> {
    if profile.strings.len() <= MIN_STRINGS || index >= profile.strings.len() {
        return None;
    }
    let mut strings = profile.strings.clone();
    strings.remove(index);
    Some(InstrumentProfile::from_strings(
        profile.name.clone(),
        strings,
        profile.max_fret,
    ))
}

#[cfg(test)]
pub(crate) fn set_string_midi(
    profile: &InstrumentProfile,
    index: usize,
    midi: u8,
) -> Option<InstrumentProfile> {
    if index >= profile.strings.len() || !(MIN_STRING_MIDI..=MAX_STRING_MIDI).contains(&midi) {
        return None;
    }
    let mut strings = profile.strings.clone();
    strings[index] = midi;
    Some(InstrumentProfile::from_strings(
        profile.name.clone(),
        strings,
        profile.max_fret,
    ))
}

pub(crate) fn confirm_name_prompt(
    editor: &mut StringEditorState,
    entries: &[InstrumentEntry],
    active_id: &str,
    profile: &InstrumentProfile,
) -> Option<InstrumentAction> {
    let (name, is_rename) = match &editor.prompt {
        NamePrompt::None => return None,
        NamePrompt::SaveAs(name) => (name.trim(), false),
        NamePrompt::Rename(name) => (name.trim(), true),
    };
    if let Err(error) = validate_name(name, entries, is_rename.then_some(active_id)) {
        editor.error = Some(error.to_string());
        return None;
    }
    let action = if is_rename {
        InstrumentAction::RenameCustom {
            id: active_id.to_owned(),
            new_name: name.to_owned(),
        }
    } else {
        InstrumentAction::SaveAsNew {
            name: name.to_owned(),
            strings: profile.strings.clone(),
            max_fret: profile.max_fret,
        }
    };
    editor.prompt = NamePrompt::None;
    editor.error = None;
    Some(action)
}

fn validate_name(
    name: &str,
    entries: &[InstrumentEntry],
    excluding_id: Option<&str>,
) -> Result<(), InstrumentError> {
    let length = name.chars().count();
    if length == 0 {
        return Err(InstrumentError::EmptyName);
    }
    if length > MAX_INSTRUMENT_NAME_LEN {
        return Err(InstrumentError::NameTooLong {
            max: MAX_INSTRUMENT_NAME_LEN,
        });
    }
    let normalized = name.to_lowercase();
    if entries.iter().any(|entry| {
        Some(entry.id.as_str()) != excluding_id
            && entry.profile.name.trim().to_lowercase() == normalized
    }) {
        return Err(InstrumentError::DuplicateName(name.to_owned()));
    }
    Ok(())
}

pub(super) fn save_custom_action(
    entry: &InstrumentEntry,
    profile: &InstrumentProfile,
    dirty: bool,
) -> Option<InstrumentAction> {
    dirty.then(|| update_custom_action(entry, profile))
}

pub(super) fn update_custom_action(
    entry: &InstrumentEntry,
    profile: &InstrumentProfile,
) -> InstrumentAction {
    InstrumentAction::UpdateCustom {
        id: entry.id.clone(),
        strings: profile.strings.clone(),
        max_fret: profile.max_fret,
    }
}

pub(super) fn delete_custom_action(entry: &InstrumentEntry) -> InstrumentAction {
    InstrumentAction::DeleteCustom {
        id: entry.id.clone(),
    }
}
