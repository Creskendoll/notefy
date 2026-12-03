//! egui visualizer widgets for Notefy.
//!
//! This crate must not depend on `nih_plug`.

use notefy_dsp::{AccidentalStyle, NoteEvent, NoteInfo, PitchEstimate};
use std::time::Instant;

pub use notefy_dsp::tab::InstrumentAction;

const COPY_MIDI_TOOLTIP: &str = "Copy notes as Standard MIDI File (in FL Studio: Piano Roll menu -> File -> Paste from MIDI clipboard / Shift+Ctrl+V)";

pub mod hud;
pub(crate) mod tab;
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
    /// Labels use this.
    pub accidental_style: AccidentalStyle,
    /// Arm sound-triggered recording (`sync_transport` parameter).
    pub record_armed: bool,
    /// Present while an opened or dragged-in audio file is being processed.
    pub loading: Option<LoadingProgress>,
    /// True while polyphonic timeline playback is running.
    pub is_playing: bool,
    /// True when a detection setting changed while manual edits exist.
    pub reanalysis_pending_confirm: bool,
    /// True while an external file hovers over the standalone window.
    pub external_file_hovering: bool,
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

/// A manual note edit emitted by the Piano Roll or Guitar Tab.
#[derive(Debug, Clone, PartialEq)]
pub enum NoteEditAction {
    /// Create a completed note; the host assigns the final id.
    Create {
        midi: u8,
        start_sec: f64,
        end_sec: f64,
    },
    /// Update an existing completed note's pitch and/or time bounds.
    Update {
        id: u64,
        midi: u8,
        start_sec: f64,
        end_sec: f64,
    },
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
    pub open_midi: bool,
    pub dropped_audio: Option<DroppedAudio>,
    /// Note block clicked on the timeline; the host auditions it.
    pub audition_note: Option<NoteEvent>,
    /// User clicked/dragged the playlist seek bar; the host seeks playback.
    pub seek_to_sec: Option<f64>,
    /// User right-clicked a completed note; the host removes it from its history.
    pub delete_note_id: Option<u64>,
    /// User clicked the top-bar `Record` toggle; the host flips `sync_transport`.
    pub toggle_record: bool,
    /// User clicked the top-bar `Tab` toggle; the host flips `show_tab`.
    pub toggle_tab: bool,
    /// User toggled the `Piano Roll` header; the host flips `show_piano`.
    pub toggle_piano: bool,
    /// User clicked tab variation button `i` (0-based).
    pub select_tab_variant: Option<usize>,
    /// Instrument-management request emitted by the Tab panel.
    pub instrument_action: Option<InstrumentAction>,
    /// User toggled playback (Space or toolbar Play/Stop).
    pub toggle_playback: bool,
    /// Manual note edit emitted by the Piano Roll or Guitar Tab.
    pub note_edit: Option<NoteEditAction>,
    /// User accepted re-analysis and discarding manual edits.
    pub confirm_reanalysis: bool,
    /// User chose to keep manual edits and skip re-analysis.
    pub dismiss_reanalysis: bool,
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
    /// Previous `(now_sec, egui_time)` sample and last plausible playhead movement time.
    pub(crate) playhead_motion: Option<(f64, f64)>,
    pub(crate) last_playhead_moved_at: Option<f64>,
    /// True while a primary drag started inside `ruler_canvas` is active.
    pub(crate) dragging_ruler: bool,
    /// Top-bar Auto-Focus camera toggle (default `true`).
    pub(crate) auto_focus: bool,
    pub(crate) standalone: bool,
    pub(crate) show_tab: bool,
    /// Vertical space for the Piano Roll; collapsing keeps the ruler and scrollbar.
    pub(crate) show_piano: bool,
    /// User-dragged Guitar Tab height; clamped on render.
    pub(crate) tab_height: f32,
    pub(crate) tab_variant: usize,
    pub(crate) tab_cache: tab::TabCache,
    pub(crate) instrument_entries: Vec<notefy_dsp::tab::InstrumentEntry>,
    pub(crate) active_instrument_id: String,
    pub(crate) instrument_editor_open: bool,
    pub(crate) instrument_editor: tab::editor::StringEditorState,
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
    #[allow(dead_code)] // Written by the ruler play button (Wave 1B).
    pub(crate) last_play_rect: egui::Rect,
    #[cfg(test)]
    #[allow(dead_code)] // Written by the Piano Roll header (Wave 1C).
    pub(crate) last_piano_toggle_rect: egui::Rect,
    #[cfg(test)]
    pub(crate) last_offscreen_rects: timeline::OffscreenIndicatorRects,
    #[cfg(test)]
    pub(crate) last_scrollbar_rect: egui::Rect,
    #[cfg(test)]
    pub(crate) last_tab_rect: egui::Rect,
    #[cfg(test)]
    pub(crate) last_tab_toggle_rect: egui::Rect,
    #[cfg(test)]
    pub(crate) last_tab_variant_rects: Vec<egui::Rect>,
    #[cfg(test)]
    pub(crate) last_tab_badge_rects: Vec<(u64, egui::Rect)>,
    #[cfg(test)]
    pub(crate) last_tab_omitted_rect: egui::Rect,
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
            playhead_motion: None,
            last_playhead_moved_at: None,
            dragging_ruler: false,
            auto_focus: true,
            standalone: false,
            show_tab: false,
            show_piano: true,
            tab_height: theme::TAB_PANEL_HEIGHT,
            tab_variant: 0,
            tab_cache: tab::TabCache::new(),
            instrument_entries: notefy_dsp::tab::InstrumentLibrary::builtin_entries(),
            active_instrument_id: notefy_dsp::tab::BUILTIN_GUITAR_6_ID.to_owned(),
            instrument_editor_open: false,
            instrument_editor: tab::editor::StringEditorState::default(),
            last_clicked: None,
            #[cfg(test)]
            last_canvas_rect: egui::Rect::NOTHING,
            #[cfg(test)]
            last_ruler_rect: egui::Rect::NOTHING,
            #[cfg(test)]
            last_reset_seek_rect: egui::Rect::NOTHING,
            #[cfg(test)]
            last_play_rect: egui::Rect::NOTHING,
            #[cfg(test)]
            last_piano_toggle_rect: egui::Rect::NOTHING,
            #[cfg(test)]
            last_offscreen_rects: timeline::OffscreenIndicatorRects::default(),
            #[cfg(test)]
            last_scrollbar_rect: egui::Rect::NOTHING,
            #[cfg(test)]
            last_tab_rect: egui::Rect::NOTHING,
            #[cfg(test)]
            last_tab_toggle_rect: egui::Rect::NOTHING,
            #[cfg(test)]
            last_tab_variant_rects: Vec::new(),
            #[cfg(test)]
            last_tab_badge_rects: Vec::new(),
            #[cfg(test)]
            last_tab_omitted_rect: egui::Rect::NOTHING,
        }
    }
}

/// Rects of the top menu bar; empty unless the submenu is open.
#[derive(Clone, Copy)]
struct MenuRects {
    file: egui::Rect,
    open: egui::Rect,
    open_midi: egui::Rect,
    export: egui::Rect,
    copy_midi: egui::Rect,
    auto_focus: egui::Rect,
    record: egui::Rect,
    clear: egui::Rect,
    accidental: egui::Rect,
    loading_bar: egui::Rect,
    loading_fill: egui::Rect,
}

impl MenuRects {
    const EMPTY: Self = Self {
        file: egui::Rect::NOTHING,
        open: egui::Rect::NOTHING,
        open_midi: egui::Rect::NOTHING,
        export: egui::Rect::NOTHING,
        copy_midi: egui::Rect::NOTHING,
        auto_focus: egui::Rect::NOTHING,
        record: egui::Rect::NOTHING,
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
    last_reanalysis_buttons: (egui::Rect, egui::Rect),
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
            last_reanalysis_buttons: (egui::Rect::NOTHING, egui::Rect::NOTHING),
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, snapshot: &VisualizerSnapshot<'_>) -> UiActions {
        let dt = ui.input(|i| i.unstable_dt).clamp(0.0, 0.25);

        let mut actions = UiActions::default();
        #[cfg(test)]
        let mut reanalysis_buttons = (egui::Rect::NOTHING, egui::Rect::NOTHING);
        if !ui.ctx().wants_keyboard_input() {
            ui.input(|i| {
                if i.key_pressed(egui::Key::Space)
                    && !i.modifiers.ctrl
                    && !i.modifiers.command
                    && !i.modifiers.alt
                    && !i.modifiers.shift
                    && !snapshot.events.is_empty()
                {
                    actions.toggle_playback = true;
                }
                if i.modifiers.command && !i.modifiers.alt && !i.modifiers.shift {
                    if i.key_pressed(egui::Key::S) && !snapshot.events.is_empty() {
                        actions.export_midi = true;
                    }
                    if i.key_pressed(egui::Key::O) {
                        actions.open_audio = true;
                    }
                }
            });
        }
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);

        ui.vertical(|ui| {
            let menu_rects = draw_menu_bar(ui, snapshot, &mut self.state, &mut actions);
            #[cfg(test)]
            {
                self.last_menu_rects = menu_rects;
            }
            #[cfg(not(test))]
            let _ = menu_rects;

            if snapshot.reanalysis_pending_confirm {
                let buttons = draw_reanalysis_banner(ui, &mut actions);
                #[cfg(test)]
                {
                    reanalysis_buttons = buttons;
                }
                #[cfg(not(test))]
                let _ = buttons;
            }
            #[cfg(test)]
            {
                self.last_reanalysis_buttons = reanalysis_buttons;
            }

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

            draw_piano_header(ui, &mut self.state, &mut actions);

            let render_now = snapshot.now_sec;
            let avail = ui.available_size();
            // The Guitar Tab header bar is always visible; expanding adds the staff body.
            let collapsed_h = theme::TAB_HEADER_HEIGHT + 1.0;
            let (timeline_h, tab_h) = if self.state.show_piano {
                let tab_h = if self.state.show_tab {
                    clamped_tab_height(self.state.tab_height, avail.y).max(collapsed_h)
                } else {
                    collapsed_h
                }
                .min(avail.y.max(0.0));
                ((avail.y - tab_h).max(0.0), tab_h)
            } else {
                // Collapsed Piano Roll: only the ruler and scrollbar stay above the Tab panel.
                let timeline_h =
                    (theme::RULER_HEIGHT + theme::SCROLLBAR_HEIGHT).min(avail.y.max(0.0));
                let tab_h = if self.state.show_tab {
                    (avail.y - timeline_h).max(0.0)
                } else {
                    collapsed_h.min((avail.y - timeline_h).max(0.0))
                };
                (timeline_h, tab_h)
            };
            let top_left = ui.cursor().min;
            let timeline_rect =
                egui::Rect::from_min_size(top_left, egui::vec2(avail.x, timeline_h.max(0.0)));
            ui.scope_builder(egui::UiBuilder::new().max_rect(timeline_rect), |ui| {
                timeline::show(ui, snapshot, &mut self.state, render_now, dt, &mut actions);
            });
            if tab_h > 0.0 {
                let tab_rect = egui::Rect::from_min_size(
                    timeline_rect.left_bottom(),
                    egui::vec2(avail.x, tab_h),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(tab_rect), |ui| {
                    tab::show(ui, snapshot, &mut self.state, &mut actions);
                });

                // Splitter only while both panels are expanded; registered last so it owns the
                // pointer.
                if self.state.show_piano && tab_h > collapsed_h {
                    let splitter_rect = egui::Rect::from_center_size(
                        egui::pos2(tab_rect.center().x, tab_rect.top()),
                        egui::vec2(avail.x, theme::TAB_SPLITTER_HIT_HEIGHT),
                    );
                    let splitter = ui.interact(
                        splitter_rect,
                        egui::Id::new("tab_panel_splitter"),
                        egui::Sense::drag(),
                    );
                    if splitter.hovered() || splitter.dragged() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
                    }
                    if splitter.dragged() {
                        let requested = tab_h - splitter.drag_delta().y;
                        self.state.tab_height = clamped_tab_height(requested, avail.y);
                    }
                }
            } else {
                #[cfg(test)]
                {
                    self.state.last_tab_rect = egui::Rect::NOTHING;
                    self.state.last_tab_toggle_rect = egui::Rect::NOTHING;
                    self.state.last_tab_variant_rects = Vec::new();
                    self.state.last_tab_badge_rects = Vec::new();
                    self.state.last_tab_omitted_rect = egui::Rect::NOTHING;
                }
            }
        });

        if let Some(file) = ui.ctx().input(|i| i.raw.dropped_files.first().cloned()) {
            actions.dropped_audio = Some(DroppedAudio::from_file(file));
        }

        actions
    }

    pub fn set_show_confidence_meter(&mut self, show: bool) {
        self.state.show_confidence_meter = show;
    }

    /// Hide DAW-specific controls when running standalone.
    pub fn set_standalone(&mut self, standalone: bool) {
        self.state.standalone = standalone;
    }

    pub fn is_standalone(&self) -> bool {
        self.state.standalone
    }

    pub fn show_confidence_meter(&self) -> bool {
        self.state.show_confidence_meter
    }

    /// Whether the Auto-Focus camera follows the playhead and new notes.
    pub fn auto_focus(&self) -> bool {
        self.state.auto_focus
    }

    pub fn set_show_tab(&mut self, show: bool) {
        self.state.show_tab = show;
    }

    pub fn show_tab(&self) -> bool {
        self.state.show_tab
    }

    pub fn set_show_piano(&mut self, show: bool) {
        self.state.show_piano = show;
    }

    pub fn show_piano(&self) -> bool {
        self.state.show_piano
    }

    pub fn set_tab_variant(&mut self, variant: usize) {
        self.state.tab_variant = variant.min(notefy_dsp::tab::MAX_TAB_VARIANTS.saturating_sub(1));
    }

    pub fn tab_variant(&self) -> usize {
        self.state.tab_variant
    }

    /// Synchronize the instrument library and active working profile from the host.
    pub fn set_instrument_state(
        &mut self,
        entries: Vec<notefy_dsp::tab::InstrumentEntry>,
        active_id: String,
        working_profile: notefy_dsp::tab::InstrumentProfile,
    ) {
        self.state.instrument_entries = entries;
        self.state.active_instrument_id = active_id;
        self.state.tab_cache.set_profile(working_profile);
    }
}

/// Pointing-hand cursor on hovered, enabled controls (`File` / top-bar buttons).
pub(crate) fn with_hand_cursor(ui: &egui::Ui, resp: egui::Response) -> egui::Response {
    if resp.enabled() && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

pub(crate) fn primary_button(text: &str) -> egui::Button<'_> {
    egui::Button::new(text).fill(theme::BTN_PRIMARY_BG)
}

pub(crate) fn destructive_button(text: &str) -> egui::Button<'_> {
    egui::Button::new(text).fill(theme::BTN_DESTRUCTIVE_BG)
}

/// Effective Guitar Tab height: `requested` clamped to
/// `[TAB_MIN_PANEL_HEIGHT, avail_y * TAB_MAX_HEIGHT_FRAC]`, or `0.0` when there is not enough
/// room to show the panel.
fn clamped_tab_height(requested: f32, avail_y: f32) -> f32 {
    if !avail_y.is_finite() {
        return 0.0;
    }
    let max_h = avail_y.max(0.0) * theme::TAB_MAX_HEIGHT_FRAC;
    if max_h < theme::TAB_MIN_PANEL_HEIGHT {
        return 0.0;
    }
    let requested = if requested.is_finite() {
        requested
    } else {
        theme::TAB_PANEL_HEIGHT
    };
    requested.clamp(theme::TAB_MIN_PANEL_HEIGHT, max_h)
}

/// Yellow warning banner for a pending re-analysis; returns `(confirm, dismiss)` rects for tests.
fn draw_reanalysis_banner(ui: &mut egui::Ui, actions: &mut UiActions) -> (egui::Rect, egui::Rect) {
    let banner = egui::Frame::NONE
        .fill(theme::WARNING_BANNER_BG)
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new(
                        "Settings changed — re-analyze audio and discard manual edits?",
                    )
                    .color(theme::TUNE_AMBER)
                    .strong(),
                );
                let confirm = ui.add(destructive_button("Re-analyze (discard edits)"));
                let confirm = with_hand_cursor(ui, confirm);
                if confirm.clicked() {
                    actions.confirm_reanalysis = true;
                }
                let dismiss = ui.add(primary_button("Keep edits"));
                let dismiss = with_hand_cursor(ui, dismiss);
                if dismiss.clicked() {
                    actions.dismiss_reanalysis = true;
                }
                (confirm.rect, dismiss.rect)
            })
            .inner
        });
    let rect = banner.response.rect;
    ui.painter().line_segment(
        [
            egui::Pos2::new(rect.left(), rect.bottom() - 0.5),
            egui::Pos2::new(rect.right(), rect.bottom() - 0.5),
        ],
        egui::Stroke::new(1.0_f32, theme::TUNE_AMBER),
    );
    banner.inner
}

/// Collapsible `"Piano Roll"` header above the ruler; emits the one-frame `toggle_piano` pulse.
fn draw_piano_header(ui: &mut egui::Ui, state: &mut NotefyViewState, actions: &mut UiActions) {
    let width = ui.available_width();
    if width <= 0.0 || ui.available_height() <= 0.0 {
        return;
    }
    let (header_rect, _) = ui.allocate_exact_size(
        egui::vec2(width, theme::PIANO_HEADER_HEIGHT),
        egui::Sense::hover(),
    );
    let painter = ui.painter_at(header_rect);
    painter.rect_filled(header_rect, egui::CornerRadius::ZERO, theme::PANEL_BG);
    painter.line_segment(
        [
            egui::Pos2::new(header_rect.left(), header_rect.bottom() - 0.5),
            egui::Pos2::new(header_rect.right(), header_rect.bottom() - 0.5),
        ],
        egui::Stroke::new(1.0_f32, theme::GRID),
    );

    let row = header_rect.shrink2(egui::vec2(8.0, 1.0));
    let heading_width = 112.0_f32.min(row.width());
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
            row.min,
            egui::vec2(heading_width, row.height()),
        )),
        |ui| {
            let header = egui::CollapsingHeader::new("Piano Roll")
                .id_salt("notefy_piano_roll")
                .open(Some(state.show_piano))
                .show(ui, |_| {});
            #[cfg(test)]
            {
                state.last_piano_toggle_rect = header.header_response.rect;
            }
            let header = with_hand_cursor(ui, header.header_response);
            if header.clicked() {
                actions.toggle_piano = true;
            }
        },
    );
}

/// Slim top menu bar with the `File` submenu (`Open Audio...`, `Export MIDI...`), the
/// `Record` toggle and the `Auto-Focus` camera toggle.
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
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 0.0);
                ui.spacing_mut().button_padding = egui::vec2(8.0, 2.0);

                let file = ui.menu_button("File", |ui| {
                    let open = ui
                        .add(egui::Button::new("Open Audio...").shortcut_text(shortcut_label("O")));
                    let open = with_hand_cursor(ui, open);
                    rects.open = open.rect;
                    if open.clicked() {
                        actions.open_audio = true;
                        ui.close_menu();
                    }
                    let open_midi = ui.button("Open MIDI...");
                    let open_midi = with_hand_cursor(ui, open_midi);
                    rects.open_midi = open_midi.rect;
                    if open_midi.clicked() {
                        actions.open_midi = true;
                        ui.close_menu();
                    }
                    let export = ui.add_enabled(
                        !snapshot.events.is_empty(),
                        egui::Button::new("Export MIDI...").shortcut_text(shortcut_label("S")),
                    );
                    let export = with_hand_cursor(ui, export);
                    rects.export = export.rect;
                    if export.clicked() {
                        actions.export_midi = true;
                        ui.close_menu();
                    }
                    let copy = ui
                        .add_enabled(!snapshot.events.is_empty(), egui::Button::new("Copy MIDI"))
                        .on_hover_text(COPY_MIDI_TOOLTIP)
                        .on_disabled_hover_text(COPY_MIDI_TOOLTIP);
                    let copy = with_hand_cursor(ui, copy);
                    rects.copy_midi = copy.rect;
                    if copy.clicked() {
                        actions.copy_midi = true;
                        ui.close_menu();
                    }
                });
                rects.file = with_hand_cursor(ui, file.response).rect;

                if !state.standalone {
                    ui.separator();
                    let record = ui
                        .selectable_label(snapshot.record_armed, "Record")
                        .on_hover_text(
                        "Arm sound-triggered recording; stops after the configured silence timeout",
                    );
                    let record = with_hand_cursor(ui, record);
                    rects.record = record.rect;
                    if record.clicked() {
                        actions.toggle_record = true;
                    }
                }

                ui.separator();
                let auto_focus = ui
                    .selectable_label(state.auto_focus, "Auto-Focus")
                    .on_hover_text(
                        "Automatically pan and zoom camera to follow the seek bar and new notes",
                    );
                let auto_focus = with_hand_cursor(ui, auto_focus);
                rects.auto_focus = auto_focus.rect;
                if auto_focus.clicked() {
                    state.auto_focus = !state.auto_focus;
                    if state.auto_focus {
                        state.manual_view = false;
                        state.follow_live = true;
                    }
                }

                ui.separator();
                let clear = ui
                    .button("Clear")
                    .on_hover_text("Erase all detected notes and unload the current clip");
                let clear = with_hand_cursor(ui, clear);
                rects.clear = clear.rect;
                if clear.clicked() {
                    actions.clear_history = true;
                }

                ui.separator();
                let acc_label = match snapshot.accidental_style {
                    AccidentalStyle::Sharps => "#",
                    AccidentalStyle::Flats => "b",
                };
                let acc = ui
                    .button(egui::RichText::new(acc_label).strong())
                    .on_hover_text("Toggle sharps / flats");
                let acc = with_hand_cursor(ui, acc);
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
                            painter.rect_filled(
                                fill_rect,
                                egui::CornerRadius::same(2),
                                theme::ACCENT,
                            );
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
                            egui::RichText::new(format!("{} {:.0}%", loading.label, p * 100.0))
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

fn shortcut_label(key: &str) -> String {
    format!(
        "{}+{key}",
        if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Ctrl"
        }
    )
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
mod tests;
