//! Guitar tablature panel rendered below the piano-roll scrollbar.

use std::time::Instant;

use egui::{Align2, CornerRadius, FontId, Id, Pos2, Rect, Sense, Stroke, StrokeKind};
use notefy_dsp::tab::{
    generate_tab_variants, InstrumentEntry, InstrumentProfile, TabArrangement, TabNote,
};
use notefy_dsp::{midi_to_label, NoteEvent};

use crate::{theme, timeline, NotefyViewState, UiActions, VisualizerSnapshot};

pub(crate) mod editor;

pub(crate) type SolverFn = fn(&[NoteEvent], &InstrumentProfile) -> TabArrangement;

pub(crate) struct TabCache {
    profile: InstrumentProfile,
    solver: SolverFn,
    fingerprint: Option<u64>,
    arrangement: TabArrangement,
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
            recomputes: 0,
        }
    }

    #[allow(dead_code)]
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
            self.fingerprint = Some(fp);
            self.recomputes += 1;
        }
        &self.arrangement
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

fn select_instrument(
    entry: &InstrumentEntry,
    state: &mut NotefyViewState,
    actions: &mut UiActions,
) {
    state.active_instrument_id.clone_from(&entry.id);
    state.tab_cache.set_profile(entry.profile.clone());
    actions.instrument_action = Some(crate::InstrumentAction::Select {
        id: entry.id.clone(),
    });
}

fn find_event(events: &[NoteEvent], id: u64) -> Option<&NoteEvent> {
    events
        .binary_search_by_key(&id, |e| e.id)
        .ok()
        .map(|i| &events[i])
        .or_else(|| events.iter().find(|e| e.id == id))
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

pub(crate) fn show(
    ui: &mut egui::Ui,
    snapshot: &VisualizerSnapshot<'_>,
    state: &mut NotefyViewState,
    actions: &mut UiActions,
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

    // Variant buttons + omitted badge, right-aligned in the header row (same rect as the
    // collapsing header). Explicit rects keep every item on one exact centre line.
    if expanded {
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
        for (i, variant) in variants.iter().enumerate().rev() {
            let min = variant.notes.iter().map(|n| n.fret).min().unwrap_or(0);
            let max = variant.notes.iter().map(|n| n.fret).max().unwrap_or(0);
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
        timeline::max_event_end(snapshot.events, render_now_safe),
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
    if string_count > 0 {
        let row_h = staff_rect.height() / string_count as f32;
        let badge_h = theme::TAB_BADGE_HEIGHT.min(row_h - 1.0).max(4.0);
        if let Some(variant) = variants.get(effective) {
            for note in &variant.notes {
                paint_badge(
                    ui,
                    &painter,
                    snapshot,
                    &mut state.last_clicked,
                    actions,
                    note,
                    profile,
                    canvas_rect,
                    staff_rect,
                    string_count,
                    badge_h,
                    view_start_sec,
                    span,
                    &mut badge_rects,
                );
            }
        }
    }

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
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    snapshot: &VisualizerSnapshot<'_>,
    last_clicked: &mut Option<(u64, Instant)>,
    actions: &mut UiActions,
    note: &TabNote,
    profile: &InstrumentProfile,
    canvas_rect: Rect,
    staff_rect: Rect,
    string_count: usize,
    badge_h: f32,
    view_start_sec: f64,
    span: f32,
    badge_rects: &mut Vec<(u64, Rect)>,
) {
    if !note.start_sec.is_finite() || note.string_idx >= string_count {
        return;
    }
    let view_end_sec = view_start_sec + span as f64;
    let event = find_event(snapshot.events, note.event_id);
    let end_sec = match event {
        Some(event) if event.is_active && snapshot.now_sec.is_finite() => {
            snapshot.now_sec.max(note.start_sec)
        }
        Some(event) if event.is_active => note.start_sec,
        Some(event) if event.end_sec.is_finite() => event.end_sec.max(note.start_sec),
        _ => note.start_sec,
    };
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
    let highlighted = last_clicked
        .is_some_and(|(id, at)| id == note.event_id && at.elapsed() < timeline::CLICK_HIGHLIGHT);
    let (fill, text_color) = if active {
        (theme::ACTIVE_NOTE, theme::BLOCK_LABEL_TEXT)
    } else {
        (theme::PANEL_BG, theme::TEXT)
    };
    painter.rect_filled(clipped, CornerRadius::same(2), fill);
    let stroke_color = if highlighted {
        theme::ACCENT
    } else if active {
        theme::ACTIVE_NOTE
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

    let tooltip = badge_tooltip_text(note, profile, snapshot.accidental_style);
    let resp = ui
        .interact(
            clipped,
            Id::new(format!("tab_badge_{}", note.event_id)),
            Sense::click(),
        )
        .on_hover_text(tooltip);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        if let Some(ev) = find_event(snapshot.events, note.event_id) {
            *last_clicked = Some((ev.id, Instant::now()));
            actions.audition_note = Some(*ev);
        }
    }
    badge_rects.push((note.event_id, clipped));
}

#[cfg(test)]
mod tests;
