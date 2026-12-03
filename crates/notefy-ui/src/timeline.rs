//! Scrolling real-time piano-roll note timeline canvas (painting) and `show`.
//!
//! Pure coordinate/state math lives in `viewport`; re-exported so `crate::timeline::*`
//! paths stay valid.

use egui::{
    Align2, CornerRadius, FontId, Id, PointerButton, Pos2, Rect, Sense, Stroke, StrokeKind,
};
use notefy_dsp::{midi_to_label, NoteEvent};
use std::time::{Duration, Instant};

mod viewport;
pub(crate) use viewport::*;

use crate::{theme, NoteEditAction, NotefyViewState, VisualizerSnapshot};

/// Apply the timeline's mouse gestures to any canvas sharing its viewport.
#[allow(clippy::too_many_arguments)]
pub(crate) fn handle_canvas_gestures(
    ui: &egui::Ui,
    response: &egui::Response,
    state: &mut NotefyViewState,
    events: &[NoteEvent],
    canvas_rect: Rect,
    render_now_safe: f64,
    max_ev_end: f64,
    allow_vertical: bool,
) {
    let canvas_w = canvas_rect.width().max(1.0);
    let cursor = ui.input(|i| i.pointer.hover_pos());
    let cursor_frac_x = cursor
        .map(|p| ((p.x - canvas_rect.left()) / canvas_w).clamp(0.0, 1.0))
        .unwrap_or(0.5);
    let cursor_frac_y = cursor
        .map(|p| ((p.y - canvas_rect.top()) / canvas_rect.height().max(1.0)).clamp(0.0, 1.0))
        .unwrap_or(0.5);

    if response.hovered() {
        let (scroll, modifiers, zoom_delta) =
            ui.input(|i| (i.smooth_scroll_delta, i.modifiers, i.zoom_delta()));
        if modifiers.ctrl || modifiers.command || modifiers.mac_cmd {
            if zoom_delta.is_finite() && zoom_delta > 0.0 && (zoom_delta - 1.0).abs() > 1e-4 {
                apply_horizontal_zoom(
                    state,
                    1.0 / zoom_delta,
                    cursor_frac_x,
                    render_now_safe,
                    max_ev_end,
                );
            }
        } else {
            let scroll_y = if modifiers.shift && scroll.x.abs() > scroll.y.abs() {
                scroll.x
            } else {
                scroll.y
            };
            if scroll_y.is_finite() && scroll_y != 0.0 {
                let mut modifiers = modifiers;
                if !allow_vertical {
                    modifiers.shift = true;
                    modifiers.alt = false;
                }
                apply_scroll(
                    state,
                    scroll_y,
                    modifiers,
                    cursor_frac_x,
                    cursor_frac_y,
                    render_now_safe,
                    max_ev_end,
                );
            }
        }
    }

    if response.dragged_by(PointerButton::Middle) {
        let drag_delta = response.drag_delta();
        let row_h = if allow_vertical {
            row_height(state.view.0, state.view.1, canvas_rect)
        } else {
            1.0
        };
        apply_middle_drag(
            state,
            if allow_vertical {
                drag_delta
            } else {
                egui::vec2(drag_delta.x, 0.0)
            },
            canvas_w,
            row_h,
            render_now_safe,
            max_ev_end,
        );
    }

    let modifiers = ui.input(|i| i.modifiers);
    if response.clicked_by(PointerButton::Secondary) && modifiers.ctrl {
        apply_zoom_to_fit(state, events, render_now_safe);
    }
}

/// How long the clicked note block keeps its highlight border.
pub(crate) const CLICK_HIGHLIGHT: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum PianoDragKind {
    Create {
        anchor_sec: f64,
        midi: u8,
    },
    Move {
        id: u64,
        orig_midi: u8,
        orig_start: f64,
        orig_end: f64,
        grab_offset_sec: f64,
    },
    ResizeLeft {
        id: u64,
        midi: u8,
        orig_end: f64,
    },
    ResizeRight {
        id: u64,
        midi: u8,
        orig_start: f64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PianoDragState {
    pub(crate) kind: PianoDragKind,
    pub(crate) current_midi: u8,
    pub(crate) current_start: f64,
    pub(crate) current_end: f64,
    pub(crate) origin_pos: Pos2,
    pub(crate) moved: bool,
}

fn get_piano_drag(ctx: &egui::Context) -> Option<PianoDragState> {
    ctx.data_mut(|d| d.get_temp::<Option<PianoDragState>>(Id::new("notefy_piano_drag")))
        .flatten()
}

fn set_piano_drag(ctx: &egui::Context, drag: Option<PianoDragState>) {
    ctx.data_mut(|d| d.insert_temp(Id::new("notefy_piano_drag"), drag));
}

fn synthetic_note(id: u64, midi: u8, start_sec: f64, end_sec: f64) -> NoteEvent {
    NoteEvent {
        id,
        midi,
        start_sec,
        end_sec,
        avg_cents: 0.0,
        confidence: 1.0,
        is_active: false,
    }
}
const PLAYHEAD_MOVING_GRACE_SEC: f64 = 0.2;

/// Play/Stop glyph for the ruler-corner transport button.
fn play_icon(is_playing: bool) -> &'static str {
    if is_playing {
        "■"
    } else {
        "▶"
    }
}

/// Fill and edge colors for an active semitone row: seek-bar accent wash.
pub(crate) fn active_row_colors() -> (egui::Color32, egui::Color32) {
    (
        theme::ACCENT.gamma_multiply(0.10),
        theme::ACCENT.gamma_multiply(0.25),
    )
}

fn playhead_is_moving(state: &mut NotefyViewState, now_sec: f64, frame_time: f64) -> bool {
    if !now_sec.is_finite() || !frame_time.is_finite() {
        state.playhead_motion = None;
        state.last_playhead_moved_at = None;
        return false;
    }

    if let Some((previous_sec, previous_time)) = state.playhead_motion {
        let elapsed = frame_time - previous_time;
        let movement = (now_sec - previous_sec).abs();
        if elapsed > 0.0 && movement > f64::EPSILON && movement <= elapsed * 8.0 {
            state.last_playhead_moved_at = Some(frame_time);
        }
    }
    state.playhead_motion = Some((now_sec, frame_time));

    state.last_playhead_moved_at.is_some_and(|moved_at| {
        frame_time >= moved_at && frame_time - moved_at <= PLAYHEAD_MOVING_GRACE_SEC
    })
}

fn note_hover_text(label: &str, cents: f32, confidence: f32) -> String {
    let cents = if cents.is_finite() { cents } else { 0.0 };
    let conf_pct = if confidence.is_finite() {
        confidence.clamp(0.0, 1.0) * 100.0
    } else {
        0.0
    };
    format!("{label} · Cents: {cents:+.1} · Conf: {conf_pct:.0}%")
}

/// Subtle background wash plus edge lines over one semitone row.
fn paint_active_row(painter: &egui::Painter, midi: u8, lo: f32, hi: f32, rect: Rect) {
    let row = midi_row_rect(midi, lo, hi, rect);
    let (fill, stroke_color) = active_row_colors();
    painter.rect_filled(row, CornerRadius::ZERO, fill);
    let edge = Stroke::new(1.0_f32, stroke_color);
    painter.line_segment([row.left_top(), row.right_top()], edge);
    painter.line_segment([row.left_bottom(), row.right_bottom()], edge);
}

#[cfg(test)]
#[derive(Debug, Clone, Copy)]
pub(crate) struct OffscreenIndicatorRects {
    pub above: Rect,
    pub below: Rect,
    pub left: Rect,
    pub right: Rect,
}

#[cfg(test)]
impl Default for OffscreenIndicatorRects {
    fn default() -> Self {
        Self {
            above: Rect::NOTHING,
            below: Rect::NOTHING,
            left: Rect::NOTHING,
            right: Rect::NOTHING,
        }
    }
}

fn is_black_key(midi: i32) -> bool {
    matches!(midi.rem_euclid(12), 1 | 3 | 6 | 8 | 10)
}

/// Translucent drop-zone shown while a file is dragged over the window.
fn paint_drop_overlay(painter: &egui::Painter, rect: Rect, hovering_file: bool) {
    if !hovering_file {
        return;
    }
    painter.rect_filled(rect, CornerRadius::same(6), theme::DROP_OVERLAY);
    painter.rect_stroke(
        rect.shrink(2.0),
        CornerRadius::same(6),
        Stroke::new(2.0_f32, theme::ACCENT),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        "Drop audio clip to analyze",
        FontId::proportional(16.0),
        theme::TEXT,
    );
}

/// Clickable directional badge naming an off-screen active note (or the live playhead).
/// `anchor` is the badge edge/corner to place at that point on the canvas.
fn paint_offscreen_pill(
    ui: &egui::Ui,
    painter: &egui::Painter,
    anchor: Pos2,
    align: Align2,
    text: &str,
    id: &str,
) -> egui::Response {
    let galley = painter.layout_no_wrap(
        text.to_owned(),
        FontId::monospace(11.0),
        theme::BLOCK_LABEL_TEXT,
    );
    let rect = align.anchor_size(anchor, galley.size() + egui::vec2(12.0, 6.0));
    painter.rect_filled(
        rect,
        CornerRadius::same(4),
        theme::ACCENT.gamma_multiply(0.88),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0_f32, theme::ACCENT),
        StrokeKind::Inside,
    );
    painter.galley(
        rect.min + egui::vec2(6.0, 3.0),
        galley,
        theme::BLOCK_LABEL_TEXT,
    );
    let resp = ui.interact(rect, Id::new(id), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Collapsible `Piano Roll` header, rendered under the time ruler so the ruler and its
/// `|<` / Play buttons stay on top.
fn draw_piano_header(
    ui: &mut egui::Ui,
    state: &mut NotefyViewState,
    actions: &mut crate::UiActions,
) {
    let width = ui.available_width();
    if width <= 0.0 || ui.available_height() <= 0.0 {
        #[cfg(test)]
        {
            state.last_piano_toggle_rect = Rect::NOTHING;
        }
        return;
    }

    let (header_rect, _) = ui.allocate_exact_size(
        egui::vec2(width, theme::PIANO_HEADER_HEIGHT),
        Sense::hover(),
    );
    let painter = ui.painter_at(header_rect);
    painter.rect_filled(header_rect, CornerRadius::ZERO, theme::PANEL_BG);
    painter.line_segment(
        [
            Pos2::new(header_rect.left(), header_rect.bottom() - 0.5),
            Pos2::new(header_rect.right(), header_rect.bottom() - 0.5),
        ],
        Stroke::new(1.0_f32, theme::GRID),
    );

    let mut toggle_rect = Rect::NOTHING;
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(header_rect.shrink2(egui::vec2(8.0, 1.0))),
        |ui| {
            let header = egui::CollapsingHeader::new("Piano Roll")
                .id_salt("notefy_piano_roll")
                .open(Some(state.show_piano))
                .show(ui, |_| {});
            let resp = crate::with_hand_cursor(ui, header.header_response);
            toggle_rect = resp.rect;
            if resp.clicked() {
                actions.toggle_piano = true;
            }
        },
    );

    #[cfg(test)]
    {
        state.last_piano_toggle_rect = toggle_rect;
    }
}

// ---- main widget ------------------------------------------------------------

/// Render the full scrolling timeline body followed by its horizontal scrollbar.
pub(crate) fn show(
    ui: &mut egui::Ui,
    snapshot: &VisualizerSnapshot<'_>,
    state: &mut NotefyViewState,
    render_now: f64,
    dt: f32,
    actions: &mut crate::UiActions,
) {
    ui.spacing_mut().item_spacing.y = 0.0;
    let avail = ui.available_size();
    if avail.x <= 0.0 || avail.y <= 1.0 {
        return;
    }

    let scrollbar_h = theme::SCROLLBAR_HEIGHT.min(avail.y.max(0.0));
    let body_rect = Rect::from_min_size(
        ui.cursor().min,
        egui::vec2(avail.x, (avail.y - scrollbar_h).max(0.0)),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(body_rect), |ui| {
        show_without_scrollbar(ui, snapshot, state, render_now, dt, actions);
    });
    let scrollbar_rect =
        Rect::from_min_size(body_rect.left_bottom(), egui::vec2(avail.x, scrollbar_h));
    ui.scope_builder(egui::UiBuilder::new().max_rect(scrollbar_rect), |ui| {
        show_scrollbar(ui, snapshot, state);
    });
}

/// Render the time ruler (`|<` / Play/Stop), the `Piano Roll` header, and, when expanded, the
/// pitch gutter + note-grid canvas. Does not allocate or paint the horizontal scrollbar.
pub(crate) fn show_without_scrollbar(
    ui: &mut egui::Ui,
    snapshot: &VisualizerSnapshot<'_>,
    state: &mut NotefyViewState,
    render_now: f64,
    dt: f32,
    actions: &mut crate::UiActions,
) {
    // Ruler and header must consume their exact allocated height, so no inter-widget spacing
    // may eat into it.
    ui.spacing_mut().item_spacing.y = 0.0;

    let avail = ui.available_size();
    if avail.x <= 0.0 || avail.y <= 1.0 {
        return;
    }

    // Top strip: time ruler / playlist-style seek bar.
    let ruler_h = theme::RULER_HEIGHT.min((avail.y - 1.0).max(0.0));
    let (ruler_rect, ruler_resp) =
        ui.allocate_exact_size(egui::vec2(avail.x, ruler_h), Sense::click_and_drag());
    let ruler_canvas = Rect::from_min_max(
        Pos2::new(ruler_rect.left() + theme::GUTTER_WIDTH, ruler_rect.top()),
        Pos2::new(ruler_rect.right(), ruler_rect.bottom()),
    );
    #[cfg(test)]
    {
        state.last_ruler_rect = ruler_canvas;
    }

    draw_piano_header(ui, state, actions);

    let avail = ui.available_size();
    if avail.x <= 0.0 || avail.y <= 1.0 {
        return;
    }

    // The pitch gutter and note grid only exist while the Piano Roll is expanded; the ruler
    // and header stay visible when it is collapsed.
    let canvas = if state.show_piano {
        let canvas_h = avail.y.max(1.0);
        let (full_rect, response) =
            ui.allocate_exact_size(egui::vec2(avail.x, canvas_h), Sense::click_and_drag());
        if full_rect.width() <= theme::GUTTER_WIDTH + 1.0 || full_rect.height() <= 1.0 {
            return;
        }
        let gutter_rect = Rect::from_min_size(
            full_rect.min,
            egui::vec2(theme::GUTTER_WIDTH, full_rect.height()),
        );
        let canvas_rect = Rect::from_min_max(
            Pos2::new(gutter_rect.right(), full_rect.top()),
            full_rect.max,
        );
        #[cfg(test)]
        {
            state.last_canvas_rect = canvas_rect;
        }
        Some((response, gutter_rect, canvas_rect))
    } else {
        #[cfg(test)]
        {
            state.last_canvas_rect = Rect::NOTHING;
            state.last_offscreen_rects = OffscreenIndicatorRects::default();
        }
        None
    };

    state.view_span_sec = clamp_span(state.view_span_sec);

    // --- growing board ---
    let render_now_safe = finite_or(render_now, 0.0);
    let max_ev_end = max_event_end(snapshot.events, render_now_safe);
    let frame_time = ui.input(|i| i.time);
    let playhead_is_moving = playhead_is_moving(state, render_now, frame_time);
    let hover_pos = ui.input(|i| i.pointer.hover_pos());

    // --- FL Studio input handling ---
    let canvas_or_window_focused = !ui.ctx().wants_keyboard_input();

    if let Some((response, _, canvas_rect)) = &canvas {
        handle_canvas_gestures(
            ui,
            response,
            state,
            snapshot.events,
            *canvas_rect,
            render_now_safe,
            max_ev_end,
            true,
        );
    }

    // Keyboard
    if canvas_or_window_focused {
        let keys = ui.input(|i| {
            let m = i.modifiers;
            let mut pressed = Vec::new();
            for k in [
                egui::Key::Home,
                egui::Key::End,
                egui::Key::ArrowLeft,
                egui::Key::ArrowRight,
                egui::Key::Equals,
                egui::Key::Plus,
                egui::Key::Minus,
            ] {
                if i.key_pressed(k) {
                    pressed.push((k, m));
                }
            }
            pressed
        });
        for (k, m) in keys {
            apply_key(state, k, m, render_now_safe, max_ev_end);
        }
    }

    // Auto-Focus camera; manual input above already disables it, so it can't fight the user.
    apply_auto_focus(state, snapshot.events, render_now_safe, dt);

    // --- resolve viewport ---
    let prelim_total = total_duration_sec(render_now_safe, max_ev_end, state.view_span_sec);
    state.view_span_sec = state
        .view_span_sec
        .clamp(theme::MIN_WINDOW_SEC, max_span_sec(prelim_total));
    let span = state.view_span_sec;
    let total_duration_sec = total_duration_sec(render_now_safe, max_ev_end, span);

    apply_follow_playhead(state, render_now_safe, span);
    state.view_start_sec = clamp_view_start(state.view_start_sec, span, total_duration_sec);
    let view_start_sec = state.view_start_sec;
    let view_end_sec = view_start_sec + span as f64;

    // --- top ruler / seek bar ---
    let playhead_sec = render_now_safe;
    let playhead_visible = playhead_sec >= view_start_sec && playhead_sec <= view_end_sec;
    if ruler_h > 0.0 {
        let ruler_painter = ui.painter_at(ruler_rect);
        ruler_painter.rect_filled(ruler_rect, CornerRadius::ZERO, theme::PANEL_BG);
        ruler_painter.line_segment(
            [
                Pos2::new(ruler_rect.left(), ruler_rect.bottom() - 0.5),
                Pos2::new(ruler_rect.right(), ruler_rect.bottom() - 0.5),
            ],
            Stroke::new(1.0_f32, theme::GRID),
        );

        if ruler_canvas.width() > 1.0 {
            let px_per_sec = ruler_canvas.width() as f64 / span as f64;
            let step = ruler_tick_step(px_per_sec as f32);
            let first_tick = (view_start_sec / step).ceil() * step;
            // leave room for the label text before the right edge
            let last_tick = view_end_sec - step * 0.15;
            let mut t = first_tick;
            let mut guard = 0;
            while t <= last_tick && guard < 256 {
                let x = time_to_x(t, view_end_sec, span, ruler_canvas);
                ruler_painter.line_segment(
                    [
                        Pos2::new(x, ruler_canvas.bottom() - 5.0),
                        Pos2::new(x, ruler_canvas.bottom()),
                    ],
                    Stroke::new(1.0_f32, theme::GRID),
                );
                ruler_painter.text(
                    Pos2::new(x + 3.0, ruler_canvas.bottom() - 3.0),
                    Align2::LEFT_BOTTOM,
                    ruler_label(t, step),
                    FontId::monospace(10.0),
                    theme::TEXT_MUTED,
                );
                t += step;
                guard += 1;
            }

            if playhead_visible {
                let px = time_to_x(playhead_sec, view_end_sec, span, ruler_canvas);
                ruler_painter.add(egui::Shape::convex_polygon(
                    vec![
                        Pos2::new(px - 5.0, ruler_canvas.bottom() - 8.0),
                        Pos2::new(px + 5.0, ruler_canvas.bottom() - 8.0),
                        Pos2::new(px, ruler_canvas.bottom()),
                    ],
                    theme::ACCENT,
                    Stroke::NONE,
                ));
            }

            // Click/drag the ruler to seek. A drag started on the ruler keeps scrubbing from
            // pointer X even when the pointer leaves the 22 px strip vertically.
            let press_in_ruler = ui
                .input(|i| i.pointer.press_origin())
                .is_some_and(|p| ruler_canvas.contains(p));
            let primary_down = ui.input(|i| i.pointer.primary_down());
            if ruler_resp.drag_started_by(PointerButton::Primary) && press_in_ruler {
                state.dragging_ruler = true;
            }
            if !primary_down {
                state.dragging_ruler = false;
            }
            if state.dragging_ruler {
                if let Some(pos) =
                    ui.input(|i| i.pointer.interact_pos().or_else(|| i.pointer.latest_pos()))
                {
                    actions.seek_to_sec =
                        Some(x_to_time(pos.x, view_start_sec, span, ruler_canvas));
                    state.follow_live = true;
                }
            } else if ruler_resp.clicked_by(PointerButton::Primary) {
                if let Some(pos) = ruler_resp.interact_pointer_pos() {
                    if ruler_canvas.contains(pos) {
                        actions.seek_to_sec =
                            Some(x_to_time(pos.x, view_start_sec, span, ruler_canvas));
                        state.follow_live = true;
                    }
                }
            }
        }
    }

    if let Some((response, gutter_rect, canvas_rect)) = &canvas {
        let gutter_rect = *gutter_rect;
        let canvas_rect = *canvas_rect;

        // --- vertical framing ---
        if response.double_clicked()
            && response
                .interact_pointer_pos()
                .is_some_and(|p| gutter_rect.contains(p))
        {
            state.manual_view = false;
        }
        let (lo, hi) = {
            if !state.manual_view {
                state.view = auto_frame(state.view, snapshot.events, view_end_sec, span, dt);
            }
            sanitize_range(state.view.0, state.view.1)
        };
        let row_h = row_height(lo, hi, canvas_rect);
        let vis = visible_events(snapshot.events, view_end_sec, span);

        // FL Studio: plain right-click (or right-drag) deletes the completed note under the pointer.
        // Ctrl + right-click stays zoom-to-fit and is handled above.
        let right_held =
            response.hovered() && ui.input(|i| i.pointer.secondary_down() && !i.modifiers.ctrl);
        if right_held {
            if let Some(ev) = hover_pos
                .and_then(|pos| hit_test_note(vis, pos, view_end_sec, span, lo, hi, canvas_rect))
            {
                actions.delete_note_id = Some(ev.id);
            }
        }

        let gutter_painter = ui.painter_at(gutter_rect);
        let painter = ui.painter_at(canvas_rect);

        gutter_painter.rect_filled(gutter_rect, CornerRadius::ZERO, theme::PANEL_BG);
        painter.rect_filled(canvas_rect, CornerRadius::ZERO, theme::BG);

        // Semitone rows, black-key shading, horizontal grid, and pitch-axis gutter labels
        let min_midi = (lo.floor() as i32).clamp(theme::MIDI_MIN as i32, theme::MIDI_MAX as i32);
        let max_midi = (hi.ceil() as i32).clamp(theme::MIDI_MIN as i32, theme::MIDI_MAX as i32);
        let show_all_labels = row_h >= 11.0;

        for midi in min_midi..=max_midi {
            let y_top = midi_to_y(midi as f32 + 0.5, lo, hi, canvas_rect);
            let y_bot = midi_to_y(midi as f32 - 0.5, lo, hi, canvas_rect);
            let y_mid = midi_to_y(midi as f32, lo, hi, canvas_rect);

            if is_black_key(midi) {
                let row_rect = Rect::from_min_max(
                    Pos2::new(canvas_rect.left(), y_top),
                    Pos2::new(canvas_rect.right(), y_bot),
                );
                painter.rect_filled(row_rect, CornerRadius::ZERO, theme::BLACK_KEY_ROW);
            }

            let is_c = midi.rem_euclid(12) == 0;
            let line_stroke = if is_c {
                Stroke::new(1.5_f32, theme::OCTAVE_LINE)
            } else {
                Stroke::new(1.0_f32, theme::GRID)
            };
            painter.line_segment(
                [
                    Pos2::new(canvas_rect.left(), y_bot),
                    Pos2::new(canvas_rect.right(), y_bot),
                ],
                line_stroke,
            );

            if is_c || show_all_labels {
                let label = midi_to_label(midi as u8, snapshot.accidental_style);
                let font_size = if is_c { 11.5 } else { 10.0 };
                let color = if is_c { theme::TEXT } else { theme::TEXT_MUTED };
                gutter_painter.text(
                    Pos2::new(gutter_rect.right() - 6.0, y_mid),
                    Align2::RIGHT_CENTER,
                    label,
                    FontId::monospace(font_size),
                    color,
                );
            }
        }

        // Gutter separator line
        gutter_painter.line_segment(
            [
                Pos2::new(gutter_rect.right() - 0.5, gutter_rect.top()),
                Pos2::new(gutter_rect.right() - 0.5, gutter_rect.bottom()),
            ],
            Stroke::new(1.0_f32, theme::OCTAVE_LINE),
        );

        // Subtle vertical time grid lines every 1 or 2 seconds
        if view_end_sec.is_finite() {
            let step = if span > 15.0 { 2.0 } else { 1.0 };
            let first_tick = (view_start_sec / step).ceil() * step;
            let mut t = first_tick;
            let tick_stroke = Stroke::new(1.0_f32, theme::GRID.gamma_multiply(0.55));
            let mut guard = 0;
            while t < view_end_sec && guard < 256 {
                let x = time_to_x(t, view_end_sec, span, canvas_rect);
                painter.line_segment(
                    [
                        Pos2::new(x, canvas_rect.top()),
                        Pos2::new(x, canvas_rect.bottom()),
                    ],
                    tick_stroke,
                );
                t += step;
                guard += 1;
            }
        }

        // Every sounding note highlights its whole semitone row; each block also grows from
        // `start_sec` to its live `end_sec`.
        for midi in active_row_midis(snapshot.active_notes, snapshot.active_note) {
            paint_active_row(&painter, midi, lo, hi, canvas_rect);
        }

        // Visible note blocks (completed notes + the note being recorded)
        let block_rounding = CornerRadius::same(theme::BLOCK_ROUNDING);

        // Hover cursor + primary-click audition, using the same block geometry as painting.
        let hovered_note = if response.hovered() {
            hover_pos
                .and_then(|pos| hit_test_note(vis, pos, view_end_sec, span, lo, hi, canvas_rect))
        } else {
            None
        };
        let hover_zone = match (hover_pos, hovered_note) {
            (Some(pos), Some(ev)) => event_rect(&ev, view_end_sec, span, lo, hi, canvas_rect)
                .and_then(|r| hit_test_note_zone(pos, r)),
            _ => None,
        };
        match hover_zone {
            Some(NoteHitZone::LeftEdge) | Some(NoteHitZone::RightEdge) => {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            Some(_) => ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand),
            None => {}
        }

        // Piano-roll note editing: create / move / resize via primary drag.
        let pointer_pos = ui.input(|i| {
            i.pointer
                .interact_pos()
                .or_else(|| i.pointer.latest_pos())
                .or_else(|| i.pointer.hover_pos())
        });
        let primary_down = ui.input(|i| i.pointer.primary_down());
        let mut drag = get_piano_drag(ui.ctx());
        let mut drag_finished = false;
        if drag.is_none() && response.drag_started_by(PointerButton::Primary) {
            let start_pos = ui.input(|i| i.pointer.press_origin()).or(pointer_pos);
            if let Some(pos) = start_pos {
                if canvas_rect.contains(pos) {
                    let t = x_to_time(pos.x, view_start_sec, span, canvas_rect);
                    if let Some(idx) = hit_test(vis, pos, view_end_sec, span, lo, hi, canvas_rect) {
                        let ev = vis[idx];
                        if !ev.is_active {
                            let zone = event_rect(&ev, view_end_sec, span, lo, hi, canvas_rect)
                                .and_then(|r| hit_test_note_zone(pos, r))
                                .unwrap_or(NoteHitZone::Body);
                            let kind = match zone {
                                NoteHitZone::LeftEdge => PianoDragKind::ResizeLeft {
                                    id: ev.id,
                                    midi: ev.midi,
                                    orig_end: ev.end_sec,
                                },
                                NoteHitZone::RightEdge => PianoDragKind::ResizeRight {
                                    id: ev.id,
                                    midi: ev.midi,
                                    orig_start: ev.start_sec,
                                },
                                NoteHitZone::Body => PianoDragKind::Move {
                                    id: ev.id,
                                    orig_midi: ev.midi,
                                    orig_start: ev.start_sec,
                                    orig_end: ev.end_sec,
                                    grab_offset_sec: t - ev.start_sec,
                                },
                            };
                            drag = Some(PianoDragState {
                                kind,
                                current_midi: ev.midi,
                                current_start: ev.start_sec,
                                current_end: ev.end_sec,
                                origin_pos: pos,
                                moved: false,
                            });
                        }
                    } else {
                        let midi = y_to_midi(pos.y, canvas_rect, lo, hi);
                        drag = Some(PianoDragState {
                            kind: PianoDragKind::Create {
                                anchor_sec: t,
                                midi,
                            },
                            current_midi: midi,
                            current_start: t,
                            current_end: t + DEFAULT_NEW_NOTE_SEC,
                            origin_pos: pos,
                            moved: false,
                        });
                    }
                }
            }
        }
        if let Some(mut d) = drag {
            if let Some(pos) = pointer_pos {
                if pos.distance(d.origin_pos) >= DRAG_THRESHOLD_PX {
                    d.moved = true;
                }
                let t = x_to_time(pos.x, view_start_sec, span, canvas_rect);
                match d.kind {
                    PianoDragKind::Create { anchor_sec, .. } => {
                        let raw_start = anchor_sec.min(t);
                        let raw_end = anchor_sec.max(t);
                        let dur = (raw_end - raw_start).max(DEFAULT_NEW_NOTE_SEC);
                        d.current_start = raw_start.max(0.0);
                        d.current_end = d.current_start + dur;
                        d.current_midi = y_to_midi(pos.y, canvas_rect, lo, hi);
                    }
                    PianoDragKind::Move {
                        orig_start,
                        orig_end,
                        grab_offset_sec,
                        ..
                    } => {
                        let orig_dur = (orig_end - orig_start).max(MIN_EDIT_NOTE_SEC);
                        let s = (t - grab_offset_sec).max(0.0);
                        d.current_start = s;
                        d.current_end = s + orig_dur;
                        d.current_midi = y_to_midi(pos.y, canvas_rect, lo, hi);
                    }
                    PianoDragKind::ResizeLeft { orig_end, .. } => {
                        d.current_start = t.clamp(0.0, (orig_end - MIN_EDIT_NOTE_SEC).max(0.0));
                        d.current_end = orig_end;
                    }
                    PianoDragKind::ResizeRight { orig_start, .. } => {
                        d.current_start = orig_start;
                        d.current_end = t.max(orig_start + MIN_EDIT_NOTE_SEC);
                    }
                }
            }
            let released = !primary_down || response.drag_stopped_by(PointerButton::Primary);
            if released {
                drag_finished = true;
                match d.kind {
                    PianoDragKind::Create { .. } => {
                        actions.note_edit = Some(NoteEditAction::Create {
                            midi: d.current_midi,
                            start_sec: d.current_start,
                            end_sec: d.current_end,
                        });
                        actions.audition_note = Some(synthetic_note(
                            0,
                            d.current_midi,
                            d.current_start,
                            d.current_end,
                        ));
                    }
                    PianoDragKind::Move { id, .. }
                    | PianoDragKind::ResizeLeft { id, .. }
                    | PianoDragKind::ResizeRight { id, .. } => {
                        if d.moved {
                            actions.note_edit = Some(NoteEditAction::Update {
                                id,
                                midi: d.current_midi,
                                start_sec: d.current_start,
                                end_sec: d.current_end,
                            });
                            actions.audition_note = Some(synthetic_note(
                                id,
                                d.current_midi,
                                d.current_start,
                                d.current_end,
                            ));
                            state.last_clicked = Some((id, Instant::now()));
                        } else if let Some(ev) = snapshot.events.iter().find(|e| e.id == id) {
                            state.last_clicked = Some((id, Instant::now()));
                            actions.audition_note = Some(*ev);
                        }
                    }
                }
                drag = None;
            } else {
                if matches!(
                    d.kind,
                    PianoDragKind::ResizeLeft { .. } | PianoDragKind::ResizeRight { .. }
                ) {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                }
                drag = Some(d);
            }
        }
        set_piano_drag(ui.ctx(), drag);
        let active_drag = drag;

        if !drag_finished {
            let clicked_note = response
                .clicked_by(PointerButton::Primary)
                .then(|| response.interact_pointer_pos())
                .flatten()
                .and_then(|pos| hit_test_note(vis, pos, view_end_sec, span, lo, hi, canvas_rect));
            if let Some(ev) = clicked_note {
                state.last_clicked = Some((ev.id, Instant::now()));
                actions.audition_note = Some(ev);
            } else if response.clicked_by(PointerButton::Primary) {
                if let Some(pos) = response.interact_pointer_pos() {
                    if canvas_rect.contains(pos) {
                        let t = x_to_time(pos.x, view_start_sec, span, canvas_rect);
                        let midi = y_to_midi(pos.y, canvas_rect, lo, hi);
                        actions.note_edit = Some(NoteEditAction::Create {
                            midi,
                            start_sec: t,
                            end_sec: t + DEFAULT_NEW_NOTE_SEC,
                        });
                        actions.audition_note =
                            Some(synthetic_note(0, midi, t, t + DEFAULT_NEW_NOTE_SEC));
                    }
                }
            }
        }

        for ev in vis {
            if let Some(d) = active_drag {
                let drag_id = match d.kind {
                    PianoDragKind::Move { id, .. }
                    | PianoDragKind::ResizeLeft { id, .. }
                    | PianoDragKind::ResizeRight { id, .. } => Some(id),
                    PianoDragKind::Create { .. } => None,
                };
                if drag_id == Some(ev.id) {
                    continue;
                }
            }
            let Some(block) = event_rect(ev, view_end_sec, span, lo, hi, canvas_rect) else {
                continue;
            };
            let color = if ev.is_active {
                theme::ACTIVE_NOTE
            } else {
                theme::pitch_class_color(ev.midi)
            };
            painter.rect_filled(block, block_rounding, color);

            // 200 ms click highlight on the auditioned block.
            if state
                .last_clicked
                .is_some_and(|(id, at)| id == ev.id && at.elapsed() < CLICK_HIGHLIGHT)
            {
                painter.rect_stroke(
                    block,
                    block_rounding,
                    Stroke::new(1.5_f32, theme::ACCENT),
                    StrokeKind::Inside,
                );
                ui.ctx().request_repaint();
            }

            if block.width() >= theme::MIN_LABEL_WIDTH && block.height() >= 9.0 {
                let label = midi_to_label(ev.midi, snapshot.accidental_style);
                let font_size = (block.height() * 0.68).clamp(9.0, 13.0);
                let clipped = painter.with_clip_rect(block.intersect(canvas_rect));
                clipped.text(
                    Pos2::new(block.left() + 4.0, block.center().y),
                    Align2::LEFT_CENTER,
                    label,
                    FontId::monospace(font_size),
                    theme::BLOCK_LABEL_TEXT,
                );
            }
        }

        if let Some(d) = active_drag {
            let x0 = time_to_x(d.current_start, view_end_sec, span, canvas_rect)
                .clamp(canvas_rect.left(), canvas_rect.right());
            let mut x1 = time_to_x(d.current_end, view_end_sec, span, canvas_rect)
                .clamp(canvas_rect.left(), canvas_rect.right());
            if x1 - x0 < theme::MIN_BLOCK_WIDTH {
                x1 = (x0 + theme::MIN_BLOCK_WIDTH).min(canvas_rect.right());
            }
            let y_center = midi_to_y(d.current_midi as f32, lo, hi, canvas_rect);
            let half_h = (0.5 * row_h * theme::BLOCK_HEIGHT_FRAC).max(1.0);
            let preview = Rect::from_min_max(
                Pos2::new(x0, y_center - half_h),
                Pos2::new(x1, y_center + half_h),
            );
            painter.rect_filled(
                preview,
                block_rounding,
                theme::pitch_class_color(d.current_midi),
            );
            painter.rect_stroke(
                preview,
                block_rounding,
                Stroke::new(1.5_f32, theme::ACCENT),
                StrokeKind::Inside,
            );
        }

        // Vertical playhead at the actual audio time (not the right edge).
        if playhead_visible {
            let px = time_to_x(playhead_sec, view_end_sec, span, canvas_rect);
            if (canvas_rect.left()..=canvas_rect.right()).contains(&px) {
                painter.line_segment(
                    [
                        Pos2::new(px, canvas_rect.top()),
                        Pos2::new(px, canvas_rect.bottom()),
                    ],
                    Stroke::new(2.0_f32, theme::ACCENT),
                );
            }
        }

        // Directional edge badges for active notes outside the visible viewport.
        let offscreen = compute_offscreen(
            snapshot.active_notes,
            snapshot.active_note,
            lo,
            hi,
            playhead_sec,
            view_start_sec,
            view_end_sec,
        );
        #[cfg(test)]
        let mut indicator_rects = OffscreenIndicatorRects::default();
        if !offscreen.above.is_empty() {
            let lead = midi_to_label(*offscreen.above.last().unwrap(), snapshot.accidental_style);
            let text = if offscreen.above.len() > 1 {
                format!("▲ {lead} +{}", offscreen.above.len() - 1)
            } else {
                format!("▲ {lead}")
            };
            let resp = paint_offscreen_pill(
                ui,
                &painter,
                Pos2::new(canvas_rect.center().x, canvas_rect.top() + 6.0),
                Align2::CENTER_TOP,
                &text,
                "notefy_offscreen_above",
            );
            #[cfg(test)]
            {
                indicator_rects.above = resp.rect;
            }
            if resp.clicked() {
                let (cur_lo, cur_hi) = sanitize_range(state.view.0, state.view.1);
                let span_v = cur_hi - cur_lo;
                let top = *offscreen.above.last().unwrap() as f32 + theme::AUTO_FRAME_PAD;
                let new_hi = top.max(cur_hi).min(theme::MIDI_MAX);
                state.view = ((new_hi - span_v).max(theme::MIDI_MIN), new_hi);
                state.manual_view = true;
            }
        }
        if !offscreen.below.is_empty() {
            let lead = midi_to_label(*offscreen.below.first().unwrap(), snapshot.accidental_style);
            let text = if offscreen.below.len() > 1 {
                format!("▼ {lead} +{}", offscreen.below.len() - 1)
            } else {
                format!("▼ {lead}")
            };
            let resp = paint_offscreen_pill(
                ui,
                &painter,
                Pos2::new(canvas_rect.center().x, canvas_rect.bottom() - 6.0),
                Align2::CENTER_BOTTOM,
                &text,
                "notefy_offscreen_below",
            );
            #[cfg(test)]
            {
                indicator_rects.below = resp.rect;
            }
            if resp.clicked() {
                let (cur_lo, cur_hi) = sanitize_range(state.view.0, state.view.1);
                let span_v = cur_hi - cur_lo;
                let bottom = *offscreen.below.first().unwrap() as f32 - theme::AUTO_FRAME_PAD;
                let new_lo = bottom.min(cur_lo).max(theme::MIDI_MIN);
                state.view = (new_lo, (new_lo + span_v).min(theme::MIDI_MAX));
                state.manual_view = true;
            }
        }
        if playhead_is_moving && offscreen.left {
            let resp = paint_offscreen_pill(
                ui,
                &painter,
                Pos2::new(canvas_rect.left() + 6.0, canvas_rect.center().y),
                Align2::LEFT_CENTER,
                "◀ Live",
                "notefy_offscreen_left",
            );
            #[cfg(test)]
            {
                indicator_rects.left = resp.rect;
            }
            if resp.clicked() {
                state.follow_live = true;
                apply_follow_playhead(state, playhead_sec, span);
            }
        }
        if playhead_is_moving && offscreen.right {
            let resp = paint_offscreen_pill(
                ui,
                &painter,
                Pos2::new(canvas_rect.right() - 6.0, canvas_rect.center().y),
                Align2::RIGHT_CENTER,
                "Live ▶",
                "notefy_offscreen_right",
            );
            #[cfg(test)]
            {
                indicator_rects.right = resp.rect;
            }
            if resp.clicked() {
                state.follow_live = true;
                apply_follow_playhead(state, playhead_sec, span);
            }
        }
        #[cfg(test)]
        {
            state.last_offscreen_rects = indicator_rects;
        }

        // Drop-zone overlay while files are dragged over the window
        let hovering_file =
            snapshot.external_file_hovering || ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
        paint_drop_overlay(&painter, canvas_rect, hovering_file);

        // Hover tooltip inspection
        if let Some(ev) = &hovered_note {
            let text = note_hover_text(
                &midi_to_label(ev.midi, snapshot.accidental_style),
                ev.avg_cents,
                ev.confidence,
            );

            egui::show_tooltip_at_pointer(
                ui.ctx(),
                ui.layer_id(),
                Id::new("notefy_note_tooltip"),
                |ui| {
                    ui.label(text);
                },
            );
        }
    }

    // Ruler gutter corner: reset-to-start and Play/Stop icon buttons. Last, because its
    // out-of-flow scope rewinds the layout cursor to the scope rect (egui 0.31), which would
    // leave a gap above the tab panel and misplace the scrollbar.
    if ruler_h > 0.0 {
        let corner_rect =
            Rect::from_min_size(ruler_rect.min, egui::vec2(theme::GUTTER_WIDTH, ruler_h));
        ui.painter_at(corner_rect)
            .rect_filled(corner_rect, CornerRadius::ZERO, theme::PANEL_BG);
        let inner = corner_rect.shrink(3.0);
        let btn_h = (ruler_h - 6.0).max(12.0);
        let btn_w = 24.0;
        let gap = 2.0;
        let reset_rect = Rect::from_min_size(inner.min, egui::vec2(btn_w, btn_h));
        let play_rect = Rect::from_min_size(
            Pos2::new(inner.left() + btn_w + gap, inner.top()),
            egui::vec2(btn_w, btn_h),
        );
        let (reset_resp, play_resp) = ui
            .scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                // Tighter padding keeps the hover highlight inside each icon slot.
                ui.spacing_mut().button_padding = egui::vec2(2.0, 0.0);
                ui.spacing_mut().interact_size = egui::vec2(btn_w, btn_h);
                let reset = ui
                    .scope_builder(egui::UiBuilder::new().max_rect(reset_rect), |ui| {
                        ui.add_sized(
                            [btn_w, btn_h],
                            egui::Button::new(egui::RichText::new("|<").monospace().size(10.5)),
                        )
                    })
                    .inner
                    .on_hover_text("Reset seek bar to start (0:00)");
                let reset = crate::with_hand_cursor(ui, reset);
                let play = ui
                    .add_enabled_ui(!snapshot.events.is_empty(), |ui| {
                        ui.scope_builder(egui::UiBuilder::new().max_rect(play_rect), |ui| {
                            ui.add_sized(
                                [btn_w, btn_h],
                                egui::Button::new(
                                    egui::RichText::new(play_icon(snapshot.is_playing)).size(11.0),
                                ),
                            )
                        })
                        .inner
                    })
                    .inner
                    .on_hover_text(if snapshot.is_playing {
                        "Stop playback (Space)"
                    } else {
                        "Play notes (Space)"
                    });
                let play = crate::with_hand_cursor(ui, play);
                (reset, play)
            })
            .inner;
        #[cfg(test)]
        {
            state.last_reset_seek_rect = reset_resp.rect;
            state.last_play_rect = play_resp.rect;
        }
        if reset_resp.clicked() {
            actions.seek_to_sec = Some(0.0);
            state.view_start_sec = 0.0;
            state.follow_live = true;
            state.dragging_ruler = false;
        }
        if play_resp.clicked() {
            actions.toggle_playback = true;
        }
    }
}

/// Render the horizontal timeline scrollbar in its own allocated strip (callers place it under
/// the Guitar Tab panel). Handles thumb dragging and track scrubbing.
pub(crate) fn show_scrollbar(
    ui: &mut egui::Ui,
    snapshot: &VisualizerSnapshot<'_>,
    state: &mut NotefyViewState,
) {
    let avail = ui.available_size();
    if avail.x <= 0.0 || avail.y <= 0.0 {
        return;
    }
    let scrollbar_h = theme::SCROLLBAR_HEIGHT.min(avail.y.max(0.0));
    let (scrollbar_rect, scrollbar_resp) =
        ui.allocate_exact_size(egui::vec2(avail.x, scrollbar_h), Sense::drag());
    #[cfg(test)]
    {
        state.last_scrollbar_rect = scrollbar_rect;
    }

    state.view_span_sec = clamp_span(state.view_span_sec);
    let span = state.view_span_sec;
    let view_start_sec = state.view_start_sec;
    let render_now_safe = finite_or(snapshot.now_sec, 0.0);
    let max_ev_end = max_event_end(snapshot.events, render_now_safe);
    let total_duration_sec = total_duration_sec(render_now_safe, max_ev_end, span);

    // scrollbar track aligns with canvas (after gutter)
    let track = Rect::from_min_max(
        Pos2::new(
            scrollbar_rect.left() + theme::GUTTER_WIDTH,
            scrollbar_rect.top(),
        ),
        scrollbar_rect.max,
    );
    if scrollbar_h > 0.0 && track.width() > 0.0 {
        let scrollbar_painter = ui.painter_at(scrollbar_rect);
        scrollbar_painter.rect_filled(scrollbar_rect, CornerRadius::ZERO, theme::PANEL_BG);
        scrollbar_painter.rect_filled(
            Rect::from_min_size(
                Pos2::new(scrollbar_rect.left(), scrollbar_rect.top()),
                egui::vec2(track.left() - scrollbar_rect.left(), scrollbar_h),
            ),
            CornerRadius::ZERO,
            theme::PANEL_BG,
        );
        // track
        scrollbar_painter.rect_filled(track, CornerRadius::same(2), theme::BG);
        let thumb = scrollbar_thumb_rect(track, view_start_sec, span, total_duration_sec);
        let thumb_color = if scrollbar_resp.dragged() || scrollbar_resp.hovered() {
            theme::ACCENT.gamma_multiply(0.8)
        } else {
            theme::GRID
        };
        scrollbar_painter.rect_filled(thumb, CornerRadius::same(2), thumb_color);

        // drag thumb / track to scrub time
        if scrollbar_resp.dragged_by(PointerButton::Primary) {
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                let max_start = max_start_sec(span, total_duration_sec);
                let track_w = track.width().max(1.0);
                let thumb_w = thumb.width().min(track_w);
                let denom = (track_w - thumb_w).max(1.0);
                let frac = ((pos.x - track.left() - thumb_w * 0.5) / denom).clamp(0.0, 1.0);
                state.view_start_sec = pan_horizontal(0.0, frac as f64 * max_start, max_start);
                state.follow_live = false;
                state.auto_focus = false;
            }
        }
    }
}

#[cfg(test)]
mod tests;
