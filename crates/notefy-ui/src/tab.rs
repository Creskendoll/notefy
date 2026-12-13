//! Guitar tablature panel rendered below the piano-roll scrollbar.

use std::collections::HashMap;
use std::time::Instant;

use egui::{Align2, CornerRadius, FontId, Id, Pos2, Rect, Sense, Stroke, StrokeKind};
use notefy_dsp::tab::{
    generate_tab_variants, InstrumentEntry, InstrumentProfile, TabArrangement, TabNote, TabVariant,
};
use notefy_dsp::{midi_to_label, NoteEvent};

use crate::{theme, timeline, NoteEditAction, NotefyViewState, UiActions, VisualizerSnapshot};

pub(crate) mod editor;

#[derive(Clone, Default)]
struct TabEditState {
    selected_note_id: Option<u64>,
    drag: Option<TabDragState>,
    pending_created: Option<(u8, f64, f64)>,
}

#[derive(Clone, Copy)]
struct TabDragState {
    kind: TabDragKind,
    current_string_idx: usize,
    current_start: f64,
    current_end: f64,
}

#[derive(Clone, Copy)]
enum TabDragKind {
    Move {
        id: u64,
        orig_fret: u8,
        orig_start: f64,
        orig_end: f64,
        grab_offset_sec: f64,
    },
    ResizeLeft {
        id: u64,
        string_idx: usize,
        midi: u8,
        orig_end: f64,
    },
    ResizeRight {
        id: u64,
        string_idx: usize,
        midi: u8,
        orig_start: f64,
    },
}

impl TabDragState {
    fn note_id(&self) -> u64 {
        match self.kind {
            TabDragKind::Move { id, .. }
            | TabDragKind::ResizeLeft { id, .. }
            | TabDragKind::ResizeRight { id, .. } => id,
        }
    }

    fn midi_and_string(&self, profile: &InstrumentProfile) -> Option<(u8, usize)> {
        let string_count = profile.strings.len();
        match self.kind {
            TabDragKind::Move { orig_fret, .. } => {
                let string_idx = self.current_string_idx;
                if string_idx >= string_count {
                    return None;
                }
                let midi =
                    (u16::from(profile.strings[string_idx]) + u16::from(orig_fret)).min(127) as u8;
                Some((midi, string_idx))
            }
            TabDragKind::ResizeLeft {
                string_idx, midi, ..
            }
            | TabDragKind::ResizeRight {
                string_idx, midi, ..
            } => (string_idx < string_count).then_some((midi, string_idx)),
        }
    }
}

pub(crate) type SolverFn = fn(&[NoteEvent], &InstrumentProfile) -> TabArrangement;

pub(crate) struct TabCache {
    profile: InstrumentProfile,
    solver: SolverFn,
    fingerprint: Option<u64>,
    arrangement: TabArrangement,
    event_index: HashMap<u64, usize>,
    variant_fret_bounds: Vec<Option<(u8, u8)>>,
    recomputes: usize,
}

impl TabCache {
    pub(crate) fn new() -> Self {
        Self::with_solver(generate_tab_variants)
    }

    pub(crate) fn with_solver(solver: SolverFn) -> Self {
        Self {
            profile: InstrumentProfile::guitar_6_standard(),
            solver,
            fingerprint: None,
            arrangement: TabArrangement::default(),
            event_index: HashMap::new(),
            variant_fret_bounds: Vec::new(),
            recomputes: 0,
        }
    }

    pub(crate) fn profile(&self) -> &InstrumentProfile {
        &self.profile
    }

    pub(crate) fn set_profile(&mut self, profile: InstrumentProfile) {
        if self.profile != profile {
            self.profile = profile;
        }
    }

    pub(crate) fn update(&mut self, events: &[NoteEvent]) -> &TabArrangement {
        let fp = fingerprint(events, &self.profile);
        if self.fingerprint != Some(fp) {
            self.arrangement = (self.solver)(events, &self.profile);
            self.event_index.clear();
            for (index, event) in events.iter().enumerate() {
                self.event_index.entry(event.id).or_insert(index);
            }
            self.variant_fret_bounds = self
                .arrangement
                .variants
                .iter()
                .map(|variant| {
                    let min = variant.notes.iter().map(|note| note.fret).min()?;
                    let max = variant.notes.iter().map(|note| note.fret).max()?;
                    Some((min, max))
                })
                .collect();
            self.fingerprint = Some(fp);
            self.recomputes += 1;
        }
        &self.arrangement
    }

    fn event<'a>(&self, events: &'a [NoteEvent], id: u64) -> Option<&'a NoteEvent> {
        self.event_index
            .get(&id)
            .and_then(|&index| events.get(index))
            .filter(|event| event.id == id)
    }

    #[cfg(test)]
    pub(crate) fn recompute_count(&self) -> usize {
        self.recomputes
    }
}

fn fnv(h: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *h ^= b as u64;
        *h = h.wrapping_mul(1099511628211);
    }
}

fn fingerprint(events: &[NoteEvent], profile: &InstrumentProfile) -> u64 {
    let mut h: u64 = 14695981039346656037;
    fnv(&mut h, &(events.len() as u64).to_le_bytes());
    fnv(&mut h, &(profile.strings.len() as u64).to_le_bytes());
    for &s in &profile.strings {
        fnv(&mut h, &s.to_le_bytes());
    }
    fnv(&mut h, &profile.max_fret.to_le_bytes());
    for ev in events {
        fnv(&mut h, &ev.id.to_le_bytes());
        fnv(&mut h, &ev.midi.to_le_bytes());
        fnv(&mut h, &ev.start_sec.to_bits().to_le_bytes());
        fnv(&mut h, &[ev.is_active as u8]);
        if !ev.is_active {
            fnv(&mut h, &ev.end_sec.to_bits().to_le_bytes());
            fnv(&mut h, &ev.confidence.to_bits().to_le_bytes());
        }
    }
    h
}

pub(crate) fn string_y(string_idx: usize, string_count: usize, staff_rect: Rect) -> f32 {
    if string_count == 0 || !staff_rect.height().is_finite() {
        return staff_rect.top();
    }
    staff_rect.top() + (string_idx as f32 + 0.5) * staff_rect.height() / string_count as f32
}

pub(crate) fn y_to_string_idx(y: f32, string_count: usize, staff_rect: Rect) -> usize {
    if string_count == 0
        || !y.is_finite()
        || !staff_rect.top().is_finite()
        || !staff_rect.height().is_finite()
        || staff_rect.height() <= 0.0
    {
        return 0;
    }
    (((y - staff_rect.top()) / staff_rect.height()) * string_count as f32)
        .floor()
        .clamp(0.0, (string_count - 1) as f32) as usize
}

pub(super) fn select_instrument(
    entry: &InstrumentEntry,
    state: &mut NotefyViewState,
    actions: &mut UiActions,
) {
    state.instrument_editor.prompt = editor::NamePrompt::None;
    state.instrument_editor.error = None;
    state.active_instrument_id.clone_from(&entry.id);
    state.tab_cache.set_profile(entry.profile.clone());
    actions.instrument_action = Some(crate::InstrumentAction::Select {
        id: entry.id.clone(),
    });
}

fn variant_tooltip(min: u8, max: u8) -> String {
    format!("Frets {min}–{max}")
}

fn badge_tooltip_text(
    note: &TabNote,
    profile: &InstrumentProfile,
    accidental_style: notefy_dsp::AccidentalStyle,
) -> String {
    format!(
        "{} · String {} ({}) · Fret {}",
        midi_to_label(note.midi, accidental_style),
        note.string_idx + 1,
        profile
            .string_labels
            .get(note.string_idx)
            .map_or("?", String::as_str),
        note.fret
    )
}

#[cfg(test)]
pub(crate) fn show(
    ui: &mut egui::Ui,
    snapshot: &VisualizerSnapshot<'_>,
    state: &mut NotefyViewState,
    actions: &mut UiActions,
) {
    let max_ev_end = timeline::max_event_end(snapshot.events, snapshot.now_sec);
    show_with_max_ev_end(ui, snapshot, state, actions, max_ev_end);
}

pub(crate) fn show_with_max_ev_end(
    ui: &mut egui::Ui,
    snapshot: &VisualizerSnapshot<'_>,
    state: &mut NotefyViewState,
    actions: &mut UiActions,
    max_ev_end: f64,
) {
    let panel = ui.available_rect_before_wrap();
    #[cfg(test)]
    {
        state.last_tab_rect = panel;
        state.last_tab_variant_rects = Vec::new();
        state.last_tab_badge_rects = Vec::new();
        state.last_tab_omitted_rect = Rect::NOTHING;
    }
    if panel.width() <= 0.0 || panel.height() <= 0.0 {
        return;
    }

    let painter = ui.painter_at(panel);
    painter.rect_filled(panel, CornerRadius::ZERO, theme::BG);
    painter.line_segment(
        [
            Pos2::new(panel.left(), panel.top() + 0.5),
            Pos2::new(panel.right(), panel.top() + 0.5),
        ],
        Stroke::new(1.0_f32, theme::GRID),
    );

    let header_rect = Rect::from_min_max(
        Pos2::new(panel.left(), panel.top() + 1.0),
        Pos2::new(panel.right(), panel.top() + 1.0 + theme::TAB_HEADER_HEIGHT),
    );
    painter.rect_filled(header_rect, CornerRadius::ZERO, theme::PANEL_BG);

    // Collapsed = header bar only; the arrow emits `toggle_tab` (host flips `show_tab`).
    let expanded = panel.height() > theme::TAB_HEADER_HEIGHT + 2.0;
    let mut variant_rects = Vec::new();
    let mut omitted_rect = Rect::NOTHING;
    let mut toggle_rect = Rect::NOTHING;

    // Header: the same `CollapsingHeader` widget/style as the Settings panel.
    let row = header_rect.shrink2(egui::vec2(8.0, 1.0));
    let heading_width = 112.0_f32.min(row.width());
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(Rect::from_min_size(
            row.min,
            egui::vec2(heading_width, row.height()),
        )),
        |ui| {
            let header = egui::CollapsingHeader::new("Guitar Tab")
                .id_salt("notefy_guitar_tab")
                .open(Some(expanded))
                .show(ui, |_| {});
            toggle_rect = header.header_response.rect;
            if header.header_response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if header.header_response.clicked() {
                actions.toggle_tab = true;
            }
        },
    );

    if expanded {
        let controls_rect = Rect::from_min_max(
            Pos2::new(row.left() + heading_width, row.top()),
            Pos2::new(
                (row.left() + heading_width + 202.0).min(row.right()),
                row.bottom(),
            ),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(controls_rect), |ui| {
            ui.horizontal_centered(|ui| {
                let active_entry = state
                    .instrument_entries
                    .iter()
                    .find(|entry| entry.id == state.active_instrument_id);
                let is_dirty = active_entry.is_some_and(|entry| {
                    entry.profile.strings != state.tab_cache.profile.strings
                        || entry.profile.max_fret != state.tab_cache.profile.max_fret
                });
                let active_name = active_entry.map_or_else(
                    || state.tab_cache.profile.name.as_str(),
                    |entry| entry.profile.name.as_str(),
                );
                let selected_text = if is_dirty {
                    format!("{active_name} *")
                } else {
                    active_name.to_owned()
                };
                egui::ComboBox::from_id_salt("tab_instrument_selector")
                    .width(155.0)
                    .selected_text(selected_text)
                    .show_ui(ui, |ui| {
                        let entries = state.instrument_entries.clone();
                        let builtin_count = state
                            .instrument_entries
                            .iter()
                            .take_while(|entry| entry.is_builtin)
                            .count();
                        for (index, entry) in entries.iter().enumerate() {
                            if index == builtin_count && entries.len() > builtin_count {
                                ui.separator();
                            }
                            let item = ui.selectable_label(
                                entry.id == state.active_instrument_id,
                                &entry.profile.name,
                            );
                            if item.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if item.clicked() {
                                select_instrument(entry, state, actions);
                                ui.close_menu();
                            }
                        }
                    });
                let tune = ui.add_sized(
                    egui::vec2(38.0, ui.available_height()),
                    egui::SelectableLabel::new(state.instrument_editor_open, "Tune"),
                );
                if tune.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if tune.clicked() {
                    state.instrument_editor_open = !state.instrument_editor_open;
                }
            });
        });
    }

    #[cfg(test)]
    {
        state.last_tab_toggle_rect = toggle_rect;
    }
    if !expanded {
        return;
    }

    if state.instrument_editor_open {
        editor::show(ui.ctx(), header_rect, snapshot, state, actions);
    }
    state.tab_cache.update(snapshot.events);
    let arrangement = &state.tab_cache.arrangement;
    let variants = &arrangement.variants;
    let effective = if state.tab_variant < variants.len() {
        state.tab_variant
    } else {
        0
    };
    let profile = &state.tab_cache.profile;
    let omitted_count = arrangement.omitted_count;
    let string_count = profile.strings.len();
    let edit_id = Id::new("notefy_tab_edit");
    let mut edit_state = ui
        .ctx()
        .data(|data| data.get_temp::<TabEditState>(edit_id))
        .unwrap_or_default();
    if let Some((midi, start, end)) = edit_state.pending_created.take() {
        if let Some(event) = snapshot.events.iter().find(|event| {
            !event.is_active
                && event.midi == midi
                && (event.start_sec - start).abs() <= 1e-6
                && (event.end_sec - end).abs() <= 1e-6
        }) {
            edit_state.selected_note_id = Some(event.id);
        }
    }

    // Variant buttons + omitted badge, right-aligned in the header row (same rect as the
    // collapsing header). Explicit rects keep every item on one exact centre line.
    {
        let mut right = row.right();
        if omitted_count > 0 {
            let text = format!("{omitted_count} omitted");
            let font = egui::TextStyle::Body.resolve(ui.style());
            let galley = ui.fonts(|f| f.layout_no_wrap(text, font, theme::ACTIVE_NOTE));
            let size = galley.size();
            let rect = egui::Rect::from_min_size(
                egui::pos2(right - size.x, row.center().y - size.y / 2.0),
                size,
            );
            ui.painter().galley(rect.min, galley, theme::ACTIVE_NOTE);
            omitted_rect = rect;
            ui.interact(
                rect,
                egui::Id::new("tab_omitted_badge"),
                egui::Sense::hover(),
            )
            .on_hover_text(format!(
                "{omitted_count} notes not shown: pitch outside the instrument range, more than {string_count} simultaneous notes, or same-string clash"
            ));
            right = rect.left() - 10.0;
        }
        for (i, _variant) in variants.iter().enumerate().rev() {
            let (min, max) = state
                .tab_cache
                .variant_fret_bounds
                .get(i)
                .copied()
                .flatten()
                .unwrap_or((0, 0));
            let tooltip = variant_tooltip(min, max);
            let btn = ui
                .put(
                    egui::Rect::from_center_size(
                        egui::pos2(right - 10.0, row.center().y),
                        egui::vec2(20.0, row.height()),
                    ),
                    egui::Button::new(format!("{}", i + 1)).selected(i == effective),
                )
                .on_hover_text(tooltip);
            variant_rects.push(btn.rect);
            right = btn.rect.left() - 4.0;
            if btn.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if btn.clicked() {
                actions.select_tab_variant = Some(i);
            }
        }
        variant_rects.reverse();
    }
    let staff_rect = Rect::from_min_max(Pos2::new(panel.left(), header_rect.bottom()), panel.max);
    let gutter_rect = Rect::from_min_size(
        staff_rect.min,
        egui::vec2(theme::GUTTER_WIDTH, staff_rect.height()),
    );
    let canvas_rect = Rect::from_min_max(
        Pos2::new(gutter_rect.right(), staff_rect.top()),
        staff_rect.max,
    );
    let canvas_resp = ui.interact(
        canvas_rect,
        Id::new("tab_canvas_gestures"),
        Sense::click_and_drag(),
    );
    let render_now_safe = timeline::finite_or(snapshot.now_sec, 0.0);
    timeline::handle_canvas_gestures(
        ui,
        &canvas_resp,
        state,
        snapshot.events,
        canvas_rect,
        render_now_safe,
        max_ev_end,
        false,
    );
    let arrangement = &state.tab_cache.arrangement;
    let variants = &arrangement.variants;
    let profile = &state.tab_cache.profile;
    let view_start_sec = state.view_start_sec;
    let span = state.view_span_sec;
    painter.rect_filled(gutter_rect, CornerRadius::ZERO, theme::PANEL_BG);

    // String lines, gutter labels, playhead.
    if string_count > 0 && staff_rect.height() > 0.0 {
        for i in 0..string_count {
            let y = string_y(i, string_count, staff_rect);
            painter.line_segment(
                [
                    Pos2::new(canvas_rect.left(), y),
                    Pos2::new(canvas_rect.right(), y),
                ],
                Stroke::new(1.0_f32, theme::GRID),
            );
            if let Some(label) = profile.string_labels.get(i) {
                painter.text(
                    Pos2::new(gutter_rect.right() - 6.0, y),
                    Align2::RIGHT_CENTER,
                    label.as_str(),
                    FontId::monospace(11.0),
                    theme::TEXT_MUTED,
                );
            }
        }
        painter.line_segment(
            [
                Pos2::new(gutter_rect.right() - 0.5, staff_rect.top()),
                Pos2::new(gutter_rect.right() - 0.5, staff_rect.bottom()),
            ],
            Stroke::new(1.0_f32, theme::OCTAVE_LINE),
        );
    }

    let view_end_sec = view_start_sec + span as f64;
    if snapshot.now_sec.is_finite()
        && snapshot.now_sec >= view_start_sec
        && snapshot.now_sec <= view_end_sec
    {
        let px = timeline::time_to_x(snapshot.now_sec, view_end_sec, span, canvas_rect);
        if (canvas_rect.left()..=canvas_rect.right()).contains(&px) {
            painter.line_segment(
                [
                    Pos2::new(px, staff_rect.top()),
                    Pos2::new(px, staff_rect.bottom()),
                ],
                Stroke::new(2.0_f32, theme::ACCENT),
            );
        }
    }

    // Fret badges.
    let mut badge_rects: Vec<(u64, Rect)> = Vec::new();
    let variant = variants.get(effective);
    if string_count > 0 {
        let row_h = staff_rect.height() / string_count as f32;
        let badge_h = theme::TAB_BADGE_HEIGHT.min(row_h - 1.0).max(4.0);
        update_drag_preview(
            ui.ctx(),
            &mut edit_state,
            canvas_rect,
            staff_rect,
            string_count,
            view_start_sec,
            span,
        );
        if let Some(variant) = variant {
            for note in &variant.notes {
                let event = state.tab_cache.event(snapshot.events, note.event_id);
                let note_end = event.map_or(note.start_sec, |event| {
                    if event.is_active {
                        render_now_safe
                    } else {
                        event.end_sec
                    }
                });
                if note.start_sec > view_end_sec || note_end < view_start_sec {
                    continue;
                }
                let active_drag = edit_state
                    .drag
                    .as_ref()
                    .filter(|drag| drag.note_id() == note.event_id)
                    .and_then(|drag| {
                        drag.midi_and_string(profile)
                            .map(|(midi, string_idx)| (drag, midi, string_idx))
                    });
                let preview_end_sec = active_drag.map(|(drag, ..)| drag.current_end);
                let displayed_note =
                    active_drag.map_or(*note, |(drag, midi, string_idx)| TabNote {
                        midi,
                        string_idx,
                        fret: midi.saturating_sub(profile.strings[string_idx]),
                        start_sec: drag.current_start,
                        ..*note
                    });
                let selected = edit_state.selected_note_id == Some(note.event_id);
                let highlighted = state.last_clicked.is_some_and(|(id, at)| {
                    id == note.event_id && at.elapsed() < timeline::CLICK_HIGHLIGHT
                });
                paint_badge(
                    &painter,
                    snapshot,
                    &displayed_note,
                    event,
                    preview_end_sec,
                    canvas_rect,
                    staff_rect,
                    string_count,
                    badge_h,
                    view_start_sec,
                    span,
                    highlighted,
                    selected,
                    &mut badge_rects,
                );
            }
        }
    }
    handle_badge_pointer(
        ui,
        &canvas_resp,
        snapshot,
        &state.tab_cache,
        variant,
        &mut edit_state,
        actions,
        &mut state.last_clicked,
        canvas_rect,
        profile,
        view_start_sec,
        span,
        &badge_rects,
    );
    handle_canvas_edit(
        ui,
        &canvas_resp,
        snapshot,
        &state.tab_cache,
        &mut edit_state,
        actions,
        canvas_rect,
        staff_rect,
        string_count,
        profile,
        view_start_sec,
        span,
        &badge_rects,
    );
    handle_keyboard_edit(
        ui.ctx(),
        snapshot,
        &state.tab_cache,
        &mut edit_state,
        actions,
        profile,
        variants,
        effective,
    );
    ui.ctx()
        .data_mut(|data| data.insert_temp(edit_id, edit_state));

    #[cfg(test)]
    {
        state.last_tab_variant_rects = variant_rects;
        state.last_tab_badge_rects = badge_rects;
        state.last_tab_omitted_rect = omitted_rect;
    }
    #[cfg(not(test))]
    {
        let _ = (variant_rects, omitted_rect);
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_badge(
    painter: &egui::Painter,
    snapshot: &VisualizerSnapshot<'_>,
    note: &TabNote,
    event: Option<&NoteEvent>,
    preview_end_sec: Option<f64>,
    canvas_rect: Rect,
    staff_rect: Rect,
    string_count: usize,
    badge_h: f32,
    view_start_sec: f64,
    span: f32,
    highlighted: bool,
    selected: bool,
    badge_rects: &mut Vec<(u64, Rect)>,
) {
    if !note.start_sec.is_finite() || note.string_idx >= string_count {
        return;
    }
    let view_end_sec = view_start_sec + f64::from(span);
    let end_sec = preview_end_sec
        .filter(|end_sec| end_sec.is_finite())
        .unwrap_or_else(|| match event {
            Some(event) if event.is_active && snapshot.now_sec.is_finite() => {
                snapshot.now_sec.max(note.start_sec)
            }
            Some(event) if event.is_active => note.start_sec,
            Some(event) if event.end_sec.is_finite() => event.end_sec.max(note.start_sec),
            _ => note.start_sec,
        });
    let x0 = timeline::time_to_x(note.start_sec, view_end_sec, span, canvas_rect);
    let x1 = timeline::time_to_x(end_sec, view_end_sec, span, canvas_rect);
    let w = (x1 - x0).max(theme::TAB_BADGE_MIN_WIDTH);
    if !x0.is_finite() || !w.is_finite() {
        return;
    }
    let y = string_y(note.string_idx, string_count, staff_rect);
    let rect = Rect::from_min_size(Pos2::new(x0, y - badge_h / 2.0), egui::vec2(w, badge_h));
    if rect.right() < canvas_rect.left() || rect.left() > canvas_rect.right() {
        return;
    }
    let clipped = rect.intersect(canvas_rect);
    if clipped.width() <= 0.0 || clipped.height() <= 0.0 {
        return;
    }

    let active = event.is_some_and(|e| e.is_active);
    let active_color = theme::active_pitch_class_color(note.midi);
    let (fill, text_color) = if active {
        (active_color, theme::BLOCK_LABEL_TEXT)
    } else {
        (theme::PANEL_BG, theme::TEXT)
    };
    painter.rect_filled(clipped, CornerRadius::same(2), fill);
    let stroke_color = if highlighted || selected {
        theme::ACCENT
    } else if active {
        active_color
    } else {
        theme::pitch_class_color(note.midi)
    };
    painter.rect_stroke(
        clipped,
        CornerRadius::same(2),
        Stroke::new(if highlighted { 1.5_f32 } else { 1.0_f32 }, stroke_color),
        StrokeKind::Inside,
    );
    if badge_h >= 9.0 {
        let (pos, align) = if w > theme::TAB_BADGE_MIN_WIDTH + 1.0 && clipped.left() == rect.left()
        {
            (
                Pos2::new(clipped.left() + 4.0, clipped.center().y),
                Align2::LEFT_CENTER,
            )
        } else {
            (clipped.center(), Align2::CENTER_CENTER)
        };
        painter.text(
            pos,
            align,
            note.fret.to_string(),
            FontId::monospace((badge_h * 0.68).clamp(9.0, 13.0)),
            text_color,
        );
    }
    badge_rects.push((note.event_id, clipped));
}

#[allow(clippy::too_many_arguments)]
fn handle_badge_pointer(
    ui: &egui::Ui,
    canvas_resp: &egui::Response,
    snapshot: &VisualizerSnapshot<'_>,
    cache: &TabCache,
    variant: Option<&TabVariant>,
    edit_state: &mut TabEditState,
    actions: &mut UiActions,
    last_clicked: &mut Option<(u64, Instant)>,
    canvas_rect: Rect,
    profile: &InstrumentProfile,
    view_start_sec: f64,
    span: f32,
    badge_rects: &[(u64, Rect)],
) {
    let find = |pos: Pos2| {
        badge_rects
            .iter()
            .rev()
            .find(|(_, rect)| rect.contains(pos))
            .map(|&(id, rect)| (id, rect))
    };
    let hovered = ui.input(|input| input.pointer.hover_pos()).and_then(find);
    if let Some((id, rect)) = hovered {
        let pos = ui
            .input(|input| input.pointer.hover_pos())
            .unwrap_or(rect.center());
        let zone = timeline::hit_test_note_zone(pos, rect).unwrap_or(timeline::NoteHitZone::Body);
        ui.ctx().set_cursor_icon(match zone {
            timeline::NoteHitZone::LeftEdge | timeline::NoteHitZone::RightEdge => {
                egui::CursorIcon::ResizeHorizontal
            }
            timeline::NoteHitZone::Body => egui::CursorIcon::PointingHand,
        });
        if let Some(note) = variant.and_then(|variant| {
            variant
                .notes
                .iter()
                .find(|note| note.event_id == id && note.string_idx < profile.strings.len())
        }) {
            canvas_resp.clone().on_hover_text(badge_tooltip_text(
                note,
                profile,
                snapshot.accidental_style,
            ));
        }
    }

    let pressed = ui
        .input(|input| input.pointer.press_origin())
        .or_else(|| canvas_resp.interact_pointer_pos())
        .and_then(find);
    if canvas_resp.drag_started_by(egui::PointerButton::Primary) && edit_state.drag.is_none() {
        if let Some((id, rect)) = pressed {
            let pointer = ui
                .input(|input| input.pointer.press_origin())
                .unwrap_or(rect.center());
            let zone =
                timeline::hit_test_note_zone(pointer, rect).unwrap_or(timeline::NoteHitZone::Body);
            if let Some(note) =
                variant.and_then(|variant| variant.notes.iter().find(|note| note.event_id == id))
            {
                if let Some(event) = cache
                    .event(snapshot.events, id)
                    .filter(|event| !event.is_active)
                {
                    let start = timeline::finite_or(event.start_sec, 0.0);
                    let end = timeline::finite_or(event.end_sec, start)
                        .max(start)
                        .max(start + timeline::MIN_EDIT_NOTE_SEC);
                    let kind = match zone {
                        timeline::NoteHitZone::LeftEdge => TabDragKind::ResizeLeft {
                            id,
                            string_idx: note.string_idx,
                            midi: note.midi,
                            orig_end: end,
                        },
                        timeline::NoteHitZone::RightEdge => TabDragKind::ResizeRight {
                            id,
                            string_idx: note.string_idx,
                            midi: note.midi,
                            orig_start: start,
                        },
                        timeline::NoteHitZone::Body => TabDragKind::Move {
                            id,
                            orig_fret: note.fret,
                            orig_start: start,
                            orig_end: end,
                            grab_offset_sec: timeline::x_to_time(
                                pointer.x,
                                view_start_sec,
                                span,
                                canvas_rect,
                            ) - start,
                        },
                    };
                    edit_state.selected_note_id = Some(id);
                    edit_state.pending_created = None;
                    edit_state.drag = Some(TabDragState {
                        kind,
                        current_string_idx: note.string_idx,
                        current_start: start,
                        current_end: end,
                    });
                }
            }
        }
    }

    let Some((id, _)) = hovered.or(pressed) else {
        return;
    };
    let Some(event) = cache.event(snapshot.events, id) else {
        return;
    };
    let modifiers = ui.input(|input| input.modifiers);
    if canvas_resp.clicked_by(egui::PointerButton::Secondary)
        && !event.is_active
        && !modifiers.ctrl
        && !modifiers.command
    {
        actions.delete_note_id = Some(id);
        edit_state.selected_note_id = None;
    }
    if canvas_resp.clicked_by(egui::PointerButton::Primary) {
        *last_clicked = Some((id, Instant::now()));
        actions.audition_note = Some(*event);
        if !event.is_active {
            edit_state.selected_note_id = Some(id);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_canvas_edit(
    ui: &egui::Ui,
    canvas_resp: &egui::Response,
    snapshot: &VisualizerSnapshot<'_>,
    cache: &TabCache,
    edit_state: &mut TabEditState,
    actions: &mut UiActions,
    canvas_rect: Rect,
    staff_rect: Rect,
    string_count: usize,
    profile: &InstrumentProfile,
    view_start_sec: f64,
    view_span_sec: f32,
    badge_rects: &[(u64, Rect)],
) {
    if canvas_resp.clicked_by(egui::PointerButton::Primary)
        && edit_state.drag.is_none()
        && string_count > 0
    {
        if let Some(pos) = canvas_resp.interact_pointer_pos() {
            if !badge_rects.iter().any(|(_, rect)| rect.contains(pos)) {
                let string_idx = y_to_string_idx(pos.y, string_count, staff_rect);
                let Some(&midi) = profile.strings.get(string_idx) else {
                    return;
                };
                let start_sec =
                    timeline::x_to_time(pos.x, view_start_sec, view_span_sec, canvas_rect).max(0.0);
                let end_sec = start_sec + timeline::DEFAULT_NEW_NOTE_SEC;
                actions.note_edit = Some(NoteEditAction::Create {
                    midi,
                    start_sec,
                    end_sec,
                });
                actions.audition_note = Some(NoteEvent {
                    id: 0,
                    midi,
                    start_sec,
                    end_sec,
                    avg_cents: 0.0,
                    confidence: 1.0,
                    is_active: false,
                });
                edit_state.selected_note_id = None;
                edit_state.pending_created = Some((midi, start_sec, end_sec));
            }
        }
    }

    let (primary_down, released) = ui.input(|input| {
        (
            input.pointer.primary_down(),
            input.pointer.button_released(egui::PointerButton::Primary),
        )
    });
    if !primary_down || released {
        if let Some(drag) = edit_state.drag.take() {
            let Some((midi, _)) = drag.midi_and_string(profile) else {
                return;
            };
            if let Some(event) = cache
                .event(snapshot.events, drag.note_id())
                .filter(|event| !event.is_active)
            {
                if event.midi != midi
                    || (event.start_sec - drag.current_start).abs() > f64::EPSILON
                    || (event.end_sec - drag.current_end).abs() > f64::EPSILON
                {
                    actions.note_edit = Some(NoteEditAction::Update {
                        id: event.id,
                        midi,
                        start_sec: drag.current_start,
                        end_sec: drag.current_end,
                    });
                    actions.audition_note = Some(NoteEvent {
                        midi,
                        start_sec: drag.current_start,
                        end_sec: drag.current_end,
                        ..*event
                    });
                    edit_state.selected_note_id = Some(event.id);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn update_drag_preview(
    ctx: &egui::Context,
    edit_state: &mut TabEditState,
    canvas_rect: Rect,
    staff_rect: Rect,
    string_count: usize,
    view_start_sec: f64,
    view_span_sec: f32,
) {
    if string_count == 0 {
        return;
    }
    let Some(pos) = ctx.input(|input| {
        input
            .pointer
            .interact_pos()
            .or_else(|| input.pointer.latest_pos())
            .or_else(|| input.pointer.hover_pos())
    }) else {
        return;
    };
    let Some(drag) = edit_state.drag.as_mut() else {
        return;
    };
    match drag.kind {
        TabDragKind::Move {
            orig_start,
            orig_end,
            grab_offset_sec,
            ..
        } => {
            drag.current_start =
                (timeline::x_to_time(pos.x, view_start_sec, view_span_sec, canvas_rect)
                    - grab_offset_sec)
                    .max(0.0);
            drag.current_end = drag.current_start + (orig_end - orig_start).max(0.0);
            drag.current_string_idx = y_to_string_idx(pos.y, string_count, staff_rect);
        }
        TabDragKind::ResizeLeft { orig_end, .. } => {
            let start = timeline::x_to_time(pos.x, view_start_sec, view_span_sec, canvas_rect);
            drag.current_start = start.min(orig_end - timeline::MIN_EDIT_NOTE_SEC).max(0.0);
            drag.current_end = orig_end;
        }
        TabDragKind::ResizeRight { orig_start, .. } => {
            drag.current_start = orig_start;
            drag.current_end =
                timeline::x_to_time(pos.x, view_start_sec, view_span_sec, canvas_rect)
                    .max(orig_start + timeline::MIN_EDIT_NOTE_SEC);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_keyboard_edit(
    ctx: &egui::Context,
    snapshot: &VisualizerSnapshot<'_>,
    cache: &TabCache,
    edit_state: &mut TabEditState,
    actions: &mut UiActions,
    profile: &InstrumentProfile,
    variants: &[TabVariant],
    effective: usize,
) {
    if ctx.wants_keyboard_input() {
        return;
    }
    let Some(id) = edit_state.selected_note_id else {
        return;
    };
    let Some(event) = cache
        .event(snapshot.events, id)
        .filter(|event| !event.is_active)
    else {
        return;
    };
    let Some(note) = variants
        .get(effective)
        .and_then(|variant| variant.notes.iter().find(|note| note.event_id == id))
    else {
        return;
    };
    let Some(&open_midi) = profile.strings.get(note.string_idx) else {
        return;
    };
    let (up, down) = ctx.input(|input| {
        if input.modifiers.ctrl || input.modifiers.command || input.modifiers.alt {
            return (false, false);
        }
        (
            input.key_pressed(egui::Key::ArrowUp)
                || input.key_pressed(egui::Key::Plus)
                || input.key_pressed(egui::Key::Equals),
            input.key_pressed(egui::Key::ArrowDown) || input.key_pressed(egui::Key::Minus),
        )
    });
    if !up && !down {
        return;
    }
    let fret = if up {
        note.fret.saturating_add(1).min(profile.max_fret)
    } else {
        note.fret.saturating_sub(1)
    };
    let midi = (u16::from(open_midi) + u16::from(fret)).min(127) as u8;
    actions.note_edit = Some(NoteEditAction::Update {
        id,
        midi,
        start_sec: event.start_sec,
        end_sec: event.end_sec,
    });
    actions.audition_note = Some(NoteEvent { midi, ..*event });
}

#[cfg(test)]
mod tests;
