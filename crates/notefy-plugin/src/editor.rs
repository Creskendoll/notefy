//! `nih_plug_egui` editor wiring `UiPipeline`, `NotefyUi`, and the Settings panel.

use crate::clip::{
    copy_midi_to_clipboard, export_midi_to_path, ClipAnalysisJob, ClipJobUpdate, ClipSource,
};
use crate::instruments::InstrumentStore;
use crate::params::{AccidentalStyleParam, NotefyParams};
use crate::pipeline::{AudioShared, UiPipeline};
use crate::platform_drop::{DropGuard, DropState};
use crate::settings;
use nih_plug::prelude::{Editor, GuiContext, ParamSetter, ParentWindowHandle, PluginApi};
use nih_plug_egui::egui::{self, Vec2};
use nih_plug_egui::{create_egui_editor, resizable_window::ResizableWindow};
use notefy_dsp::tab::InstrumentAction;
use notefy_dsp::tracker::TrackerConfig;
use notefy_dsp::PitchFrame;
use notefy_ui::{NotefyUi, UiActions};
use parking_lot::{Mutex, RwLock};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::TryRecvError;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Tempo assumed when exporting the board; Notefy has no tempo parameter.
const EXPORT_TEMPO_BPM: f64 = 120.0;
const AUDIO_EXTENSIONS: &[&str] = &["wav", "mp3", "flac", "ogg"];

#[derive(Clone, Copy)]
enum DialogKind {
    OpenAudio,
    OpenMidi,
    ExportMidi,
}

/// One native dialog at a time, off the GUI thread, with the picked path handed
/// back to the next `update()` frame.
#[derive(Default)]
struct Dialogs {
    open: AtomicBool,
    result: Mutex<Option<(DialogKind, PathBuf)>>,
}

/// rfd's modal dialog pumps Win32 messages when called from `update()`, which
/// re-enters FL Studio's GUI thread and crashes it. Run it on its own thread and
/// pick the result up on a later frame. Elsewhere AppKit requires the main thread.
fn start_dialog(dialogs: &Arc<Dialogs>, kind: DialogKind, ctx: &egui::Context) {
    if dialogs.open.swap(true, Ordering::AcqRel) {
        return;
    }

    #[cfg(target_os = "windows")]
    {
        let dialogs = dialogs.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            if let Some(path) = pick(kind) {
                *dialogs.result.lock() = Some((kind, path));
            }
            dialogs.open.store(false, Ordering::Release);
            ctx.request_repaint();
        });
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(path) = pick(kind) {
            *dialogs.result.lock() = Some((kind, path));
        }
        dialogs.open.store(false, Ordering::Release);
        ctx.request_repaint();
    }
}

fn pick(kind: DialogKind) -> Option<PathBuf> {
    match kind {
        DialogKind::OpenAudio => rfd::FileDialog::new()
            .add_filter("Audio", AUDIO_EXTENSIONS)
            .pick_file(),
        DialogKind::OpenMidi => rfd::FileDialog::new()
            .add_filter("MIDI", &["mid", "midi"])
            .pick_file(),
        DialogKind::ExportMidi => rfd::FileDialog::new()
            .add_filter("MIDI", &["mid"])
            .set_file_name("notefy.mid")
            .save_file(),
    }
}

/// Host `tab_variant` param (`1..=3`) to zero-based UI variant index (`0..3`).
pub(crate) fn tab_variant_param_to_idx(v: i32) -> usize {
    (v - 1).clamp(0, (notefy_dsp::tab::MAX_TAB_VARIANTS - 1) as i32) as usize
}

/// Zero-based UI variant index to host `tab_variant` param (`1..=3`), clamped.
pub(crate) fn tab_variant_idx_to_param(idx: usize) -> i32 {
    i32::try_from(idx)
        .unwrap_or(i32::MAX)
        .saturating_add(1)
        .clamp(1, notefy_dsp::tab::MAX_TAB_VARIANTS as i32)
}

fn clip_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || "audio".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

fn apply_instrument_action(
    instruments: &mut InstrumentStore,
    persisted_field: &RwLock<String>,
    action: InstrumentAction,
) {
    if let Err(err) = instruments.apply_action(action, persisted_field) {
        nih_plug::nih_log!("Notefy: instrument action failed: {err}");
    }
}

fn is_midi_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("mid") || ext.eq_ignore_ascii_case("midi"))
}

fn load_midi_bytes(
    state: &EditorUserState,
    pipeline: &mut UiPipeline,
    name: String,
    bytes: Arc<[u8]>,
    config: TrackerConfig,
    noise_gate_db: f32,
    ctx: &egui::Context,
) {
    start_clip_job(
        state,
        pipeline,
        name,
        ClipSource::MidiBytes(bytes),
        config,
        noise_gate_db,
        ctx,
    );
}

fn load_midi_path(
    state: &EditorUserState,
    pipeline: &mut UiPipeline,
    path: &Path,
    config: TrackerConfig,
    noise_gate_db: f32,
    ctx: &egui::Context,
) {
    start_clip_job(
        state,
        pipeline,
        clip_name(path),
        ClipSource::MidiPath(path.to_owned()),
        config,
        noise_gate_db,
        ctx,
    );
}

/// Decode/analyze audio or parse MIDI in the background, replacing any previous job.
fn start_clip_job(
    state: &EditorUserState,
    pipeline: &mut UiPipeline,
    name: String,
    source: ClipSource,
    config: TrackerConfig,
    noise_gate_db: f32,
    ctx: &egui::Context,
) {
    let wakeup_ctx = ctx.clone();
    let job = ClipAnalysisJob::spawn(
        name.clone(),
        source,
        config,
        noise_gate_db,
        Box::new(move || wakeup_ctx.request_repaint()),
    );
    // Dropping the previous job cancels it via `Drop`.
    *state.clip_job.lock() = Some((job, false));
    // A fresh clip supersedes any pending re-analysis of the previous one.
    *state.reanalysis.lock() = ReanalysisSchedule::default();
    pipeline.stop_playback(&state.shared);
    pipeline.begin_clip_load(name);
    ctx.request_repaint();
}

/// Opening or dropping an audio clip disarms `Record`; the user can re-arm it to
/// overwrite the clip from the playhead.
#[allow(clippy::too_many_arguments)]
fn begin_audio_load(
    state: &EditorUserState,
    pipeline: &mut UiPipeline,
    setter: &ParamSetter,
    name: String,
    source: ClipSource,
    config: TrackerConfig,
    noise_gate_db: f32,
    ctx: &egui::Context,
) {
    if state.params.sync_transport.value() {
        setter.begin_set_parameter(&state.params.sync_transport);
        setter.set_parameter(&state.params.sync_transport, false);
        setter.end_set_parameter(&state.params.sync_transport);
    }
    pipeline.set_record_armed(false, &state.shared);
    start_clip_job(state, pipeline, name, source, config, noise_gate_db, ctx);
}

fn start_reanalysis_job(
    params: &NotefyParams,
    clip_job: &Mutex<Option<(ClipAnalysisJob, bool)>>,
    pipeline: &mut UiPipeline,
    ctx: &egui::Context,
) {
    let Some(clip) = pipeline.reanalysis_source() else {
        return;
    };
    let detection = settings::detection_settings(params);
    let config = settings::tracker_config(params);
    let wakeup_ctx = ctx.clone();
    pipeline.begin_reanalysis_load(clip.name.clone());
    let job = ClipAnalysisJob::spawn(
        clip.name.clone(),
        ClipSource::Decoded(clip),
        config,
        detection.noise_gate_db,
        Box::new(move || wakeup_ctx.request_repaint()),
    );
    *clip_job.lock() = Some((job, true));
    ctx.request_repaint();
}

fn start_reanalysis_if_due(
    reanalysis: &Mutex<ReanalysisSchedule>,
    params: &NotefyParams,
    clip_job: &Mutex<Option<(ClipAnalysisJob, bool)>>,
    pipeline: &mut UiPipeline,
    now: Instant,
    ctx: &egui::Context,
) -> bool {
    if !reanalysis.lock().due_at.is_some_and(|due| now >= due) {
        return false;
    }
    reanalysis.lock().due_at = None;
    start_reanalysis_job(params, clip_job, pipeline, ctx);
    true
}

fn update_reanalysis_schedule(
    last_detection_settings: &mut settings::DetectionSettings,
    reanalysis: &Mutex<ReanalysisSchedule>,
    shared: &AudioShared,
    pipeline: &UiPipeline,
    current: settings::DetectionSettings,
    now: Instant,
) {
    if current == *last_detection_settings {
        return;
    }
    *last_detection_settings = current;
    if !pipeline.has_reanalysis_audio() || pipeline.is_actively_recording(shared) {
        return;
    }
    let mut schedule = reanalysis.lock();
    if pipeline.has_manual_edits() {
        schedule.pending_confirm = true;
        schedule.due_at = None;
    } else {
        schedule.due_at = Some(now + Duration::from_millis(150));
    }
}

fn handle_settings_feedback(
    params: &NotefyParams,
    shared: &AudioShared,
    last_preview_at: &mut Option<Instant>,
    last_preview_value: &mut Option<(u8, i32)>,
    pipeline: &mut UiPipeline,
    feedback: settings::SettingsFeedback,
    now: Instant,
) -> bool {
    let preview = feedback
        .preview_duration_ms
        .map(|ms| (0, (ms * 100.0).round() as i32))
        .or_else(|| {
            feedback
                .preview_gate_db
                .map(|db| (1, (db * 10.0).round() as i32))
        });
    let Some((kind, value)) = preview else {
        return false;
    };
    let changed = *last_preview_value != Some((kind, value));
    let throttled = last_preview_at
        .is_none_or(|last| now.saturating_duration_since(last) >= Duration::from_millis(250));
    if !feedback.immediate && !(changed && throttled) {
        return false;
    }
    if kind == 0 {
        pipeline.trigger_duration_preview(
            shared,
            feedback.preview_duration_ms.unwrap(),
            params.a4_hz.value(),
        );
    } else {
        pipeline.trigger_gate_preview(
            shared,
            feedback.preview_gate_db.unwrap(),
            params.a4_hz.value(),
        );
    }
    *last_preview_at = Some(now);
    *last_preview_value = Some((kind, value));
    true
}

fn confirm_reanalysis(
    reanalysis: &Mutex<ReanalysisSchedule>,
    params: &NotefyParams,
    clip_job: &Mutex<Option<(ClipAnalysisJob, bool)>>,
    pipeline: &mut UiPipeline,
    ctx: &egui::Context,
) {
    *reanalysis.lock() = ReanalysisSchedule::default();
    pipeline.clear_manual_edits();
    start_reanalysis_job(params, clip_job, pipeline, ctx);
}

/// Drain this frame's `ClipJobUpdate`s; only the latest `Progress` is applied, and it is
/// dropped when `Finished`/`Failed`/disconnect arrived in the same drain. Returns whether
/// the job is still running.
fn drain_clip_job(job: &ClipAnalysisJob, pipeline: &mut UiPipeline, reanalysis: bool) -> bool {
    let mut latest = None;
    let running = loop {
        match job.try_recv() {
            Ok(ClipJobUpdate::Decoding) => {}
            Ok(ClipJobUpdate::Progress {
                progress,
                events,
                analyzed_sec,
            }) => latest = Some((progress, events, analyzed_sec)),
            Ok(ClipJobUpdate::Finished(analyzed)) => {
                latest = None;
                if reanalysis {
                    let keep_live_audio = pipeline.loaded_clip().is_none();
                    pipeline.finish_reanalysis_clip(analyzed, keep_live_audio);
                } else {
                    pipeline.finish_clip_load(analyzed);
                }
                break false;
            }
            Ok(ClipJobUpdate::MidiFinished(events)) => {
                latest = None;
                pipeline.load_midi_events(events);
                break false;
            }
            Ok(ClipJobUpdate::Failed(err)) => {
                latest = None;
                nih_plug::nih_log!("Notefy: {err}");
                pipeline.fail_clip_load();
                break false;
            }
            Err(TryRecvError::Empty) => break true,
            Err(TryRecvError::Disconnected) => {
                latest = None;
                pipeline.fail_clip_load();
                break false;
            }
        }
    };
    if let Some((progress, events, analyzed_sec)) = latest {
        if reanalysis {
            // Keep the board (and manual edits) while the spinner advances.
            pipeline.set_loading_progress(progress);
        } else {
            pipeline.apply_clip_progress(progress, events, analyzed_sec);
        }
    }
    running
}

/// Poll the in-flight clip job, keeping it in `state.clip_job` while it runs.
fn poll_clip_job(state: &EditorUserState, pipeline: &mut UiPipeline, ctx: &egui::Context) {
    let Some((job, reanalysis)) = state.clip_job.lock().take() else {
        return;
    };
    if drain_clip_job(&job, pipeline, reanalysis) {
        *state.clip_job.lock() = Some((job, reanalysis));
        // Keeps the top-bar spinner and progress bar animating.
        ctx.request_repaint();
    }
}

/// Reload the instrument store when the host swaps presets under an open editor.
fn sync_persisted_instrument(state: &mut EditorUserState) {
    let current = state.params.tab_instrument.read().clone();
    if current == state.last_persisted_instrument {
        return;
    }
    state.instruments = InstrumentStore::load(crate::instruments::default_config_path(), &current);
    state.last_persisted_instrument = current;
    // `load` restarts the revision counter, so force the next frame to push it to the UI.
    state.last_instrument_rev = 0;
}

struct EditorUserState {
    ui: NotefyUi,
    pipeline: Mutex<UiPipeline>,
    shared: Arc<AudioShared>,
    params: Arc<NotefyParams>,
    dialogs: Arc<Dialogs>,
    drop_state: Arc<DropState>,
    /// In-flight background clip analysis; replacing or dropping it cancels it.
    /// The flag marks a re-analysis rather than a fresh clip load.
    clip_job: Mutex<Option<(ClipAnalysisJob, bool)>>,
    instruments: InstrumentStore,
    /// Last persisted instrument snapshot already applied to `instruments`.
    last_persisted_instrument: String,
    last_instrument_rev: u64,
    last_detection_settings: settings::DetectionSettings,
    reanalysis: Mutex<ReanalysisSchedule>,
    last_preview_at: Option<Instant>,
    last_preview_value: Option<(u8, i32)>,
}

/// Pending settings re-analysis of the loaded clip; reset when a new clip starts.
#[derive(Default)]
struct ReanalysisSchedule {
    due_at: Option<Instant>,
    pending_confirm: bool,
}

pub fn create(
    params: Arc<NotefyParams>,
    shared: Arc<AudioShared>,
    consumer: rtrb::Consumer<PitchFrame>,
    audition_tx: rtrb::Producer<f32>,
    audio_capture_rx: rtrb::Consumer<f32>,
) -> Option<Box<dyn Editor>> {
    let egui_state = params.editor_state.clone();
    let drop_state = Arc::new(DropState::default());
    let editor_shared = shared.clone();
    let mut pipeline = UiPipeline::new(consumer, &shared);
    pipeline.set_audition_tx(audition_tx);
    pipeline.set_audio_capture_rx(audio_capture_rx);
    let instruments = InstrumentStore::load(
        crate::instruments::default_config_path(),
        &params.tab_instrument.read(),
    );
    let last_persisted_instrument = params.tab_instrument.read().clone();
    let last_detection_settings = settings::detection_settings(&params);
    let user_state = EditorUserState {
        ui: NotefyUi::new(),
        pipeline: Mutex::new(pipeline),
        shared,
        params,
        dialogs: Arc::new(Dialogs::default()),
        drop_state: drop_state.clone(),
        clip_job: Mutex::new(None),
        instruments,
        last_persisted_instrument,
        last_instrument_rev: 0,
        last_detection_settings,
        reanalysis: Mutex::new(ReanalysisSchedule::default()),
        last_preview_at: None,
        last_preview_value: None,
    };

    let inner = create_egui_editor(
        egui_state.clone(),
        user_state,
        |ctx, state| {
            notefy_ui::apply_theme(ctx);
            state.drop_state.set_ctx(ctx.clone());
            state.pipeline.lock().mark_opened();
        },
        move |ctx, setter, state| {
            sync_persisted_instrument(state);
            ResizableWindow::new("notefy")
                .min_size(Vec2::new(480.0, 300.0))
                .show(ctx, &egui_state, |ui| {
                    let mut pipeline = state.pipeline.lock();
                    settings::sync_pipeline(&state.params, &mut pipeline, &state.shared);
                    pipeline.pump(&state.shared);
                    poll_clip_job(state, &mut pipeline, ctx);
                    let standalone = state.shared.is_standalone();
                    state.ui.set_standalone(standalone);
                    update_reanalysis_schedule(
                        &mut state.last_detection_settings,
                        &state.reanalysis,
                        &state.shared,
                        &pipeline,
                        settings::detection_settings(&state.params),
                        Instant::now(),
                    );

                    // Reserve bottom strip before NotefyUi consumes remaining height.
                    let panel = egui::TopBottomPanel::bottom("notefy_settings");
                    let panel = if settings::is_open(ctx) {
                        let max_h = settings::max_expanded_height(ui.available_height());
                        panel
                            .resizable(true)
                            .default_height(settings::DEFAULT_EXPANDED_HEIGHT)
                            .height_range(settings::MIN_EXPANDED_HEIGHT..=max_h)
                    } else {
                        panel.resizable(false)
                    };
                    let mut settings_feedback = settings::SettingsFeedback::default();
                    panel.show_inside(ui, |ui| {
                        settings_feedback = settings::show(ui, &state.params, setter, standalone);
                    });

                    let actions = {
                        let mut snapshot = pipeline.snapshot();
                        snapshot.reanalysis_pending_confirm =
                            state.reanalysis.lock().pending_confirm;
                        snapshot.external_file_hovering = state.drop_state.is_hovering();
                        state
                            .ui
                            .set_show_confidence_meter(state.params.show_confidence_meter.value());
                        state.ui.set_show_tab(state.params.show_tab.value());
                        state.ui.set_show_piano(state.params.show_piano.value());
                        state.ui.set_tab_variant(tab_variant_param_to_idx(
                            state.params.tab_variant.value(),
                        ));
                        let revision = state.instruments.revision();
                        if state.last_instrument_rev != revision {
                            state.ui.set_instrument_state(
                                state.instruments.entries(),
                                state.instruments.active_id().to_owned(),
                                state.instruments.working_profile().clone(),
                            );
                            state.last_instrument_rev = revision;
                        }
                        state.ui.show(ui, &snapshot)
                    };

                    if let Some(action) = actions.instrument_action {
                        apply_instrument_action(
                            &mut state.instruments,
                            &state.params.tab_instrument,
                            action,
                        );
                        // This action already wrote the persisted snapshot; don't reload it.
                        state.last_persisted_instrument =
                            state.params.tab_instrument.read().clone();
                    }

                    if actions.toggle_accidental_style {
                        let next = match state.params.accidental_style.value() {
                            AccidentalStyleParam::Sharps => AccidentalStyleParam::Flats,
                            AccidentalStyleParam::Flats => AccidentalStyleParam::Sharps,
                        };
                        setter.begin_set_parameter(&state.params.accidental_style);
                        setter.set_parameter(&state.params.accidental_style, next);
                        setter.end_set_parameter(&state.params.accidental_style);
                        settings::sync_pipeline(&state.params, &mut pipeline, &state.shared);
                    }

                    if !standalone && actions.toggle_record {
                        let next = !state.params.sync_transport.value();
                        setter.begin_set_parameter(&state.params.sync_transport);
                        setter.set_parameter(&state.params.sync_transport, next);
                        setter.end_set_parameter(&state.params.sync_transport);
                        settings::sync_pipeline(&state.params, &mut pipeline, &state.shared);
                    }

                    if actions.toggle_piano {
                        let next = !state.params.show_piano.value();
                        setter.begin_set_parameter(&state.params.show_piano);
                        setter.set_parameter(&state.params.show_piano, next);
                        setter.end_set_parameter(&state.params.show_piano);
                    }

                    if actions.toggle_tab {
                        let next = !state.params.show_tab.value();
                        setter.begin_set_parameter(&state.params.show_tab);
                        setter.set_parameter(&state.params.show_tab, next);
                        setter.end_set_parameter(&state.params.show_tab);
                    }

                    if let Some(idx) = actions.select_tab_variant {
                        setter.begin_set_parameter(&state.params.tab_variant);
                        setter.set_parameter(
                            &state.params.tab_variant,
                            tab_variant_idx_to_param(idx),
                        );
                        setter.end_set_parameter(&state.params.tab_variant);
                    }

                    if actions.clear_history || actions.delete_note_id.is_some() {
                        if actions.clear_history {
                            // Drop cancels the in-flight clip analysis.
                            *state.clip_job.lock() = None;
                            *state.reanalysis.lock() = ReanalysisSchedule::default();
                        }
                        pipeline.apply_actions(
                            UiActions {
                                clear_history: actions.clear_history,
                                delete_note_id: actions.delete_note_id,
                                ..Default::default()
                            },
                            &state.shared,
                        );
                    }

                    if let Some(sec) = actions.seek_to_sec {
                        pipeline.seek_to(sec, &state.shared);
                    }

                    if let Some(edit) = actions.note_edit {
                        if pipeline.is_playing() {
                            pipeline.stop_playback(&state.shared);
                        }
                        pipeline.apply_note_edit(edit);
                    }

                    if actions.toggle_playback {
                        pipeline.toggle_playback(&state.shared, state.params.a4_hz.value());
                    }

                    if actions.confirm_reanalysis {
                        confirm_reanalysis(
                            &state.reanalysis,
                            &state.params,
                            &state.clip_job,
                            &mut pipeline,
                            ctx,
                        );
                    } else if actions.dismiss_reanalysis {
                        *state.reanalysis.lock() = ReanalysisSchedule::default();
                    }

                    start_reanalysis_if_due(
                        &state.reanalysis,
                        &state.params,
                        &state.clip_job,
                        &mut pipeline,
                        Instant::now(),
                        ctx,
                    );
                    handle_settings_feedback(
                        &state.params,
                        &state.shared,
                        &mut state.last_preview_at,
                        &mut state.last_preview_value,
                        &mut pipeline,
                        settings_feedback,
                        Instant::now(),
                    );

                    if actions.copy_midi {
                        let events = pipeline.snapshot().events.to_vec();
                        if let Err(err) = copy_midi_to_clipboard(&events, EXPORT_TEMPO_BPM) {
                            nih_plug::nih_log!("Notefy: could not copy MIDI: {err}");
                        }
                    }

                    if let Some(ev) = actions.audition_note {
                        pipeline.trigger_audition(ev, &state.shared);
                    }
                    let audition_pending = pipeline.pump_audition(&state.shared);

                    let config = pipeline.config();
                    let noise_gate_db = state.params.noise_gate_db.value();

                    // Dialog results and Win32 drops are queued by other threads.
                    let selection = state.dialogs.result.lock().take();
                    if let Some((kind, path)) = selection {
                        match kind {
                            DialogKind::OpenAudio => begin_audio_load(
                                state,
                                &mut pipeline,
                                setter,
                                clip_name(&path),
                                ClipSource::Path(path),
                                config,
                                noise_gate_db,
                                ctx,
                            ),
                            DialogKind::OpenMidi => load_midi_path(
                                state,
                                &mut pipeline,
                                &path,
                                config,
                                noise_gate_db,
                                ctx,
                            ),
                            DialogKind::ExportMidi => {
                                let events = pipeline.snapshot().events.to_vec();
                                if let Err(err) =
                                    export_midi_to_path(&path, &events, EXPORT_TEMPO_BPM)
                                {
                                    nih_plug::nih_log!("Notefy: could not write MIDI: {err}");
                                }
                            }
                        }
                    }

                    // Multiple dropped files: the last supported one wins.
                    if let Some(path) = state.drop_state.take_paths().pop() {
                        if is_midi_path(&path) {
                            load_midi_path(state, &mut pipeline, &path, config, noise_gate_db, ctx);
                        } else {
                            begin_audio_load(
                                state,
                                &mut pipeline,
                                setter,
                                clip_name(&path),
                                ClipSource::Path(path),
                                config,
                                noise_gate_db,
                                ctx,
                            );
                        }
                    }

                    if let Some(dropped) = actions.dropped_audio {
                        let name_path = PathBuf::from(&dropped.name);
                        let is_midi = dropped
                            .path
                            .as_deref()
                            .map_or_else(|| is_midi_path(&name_path), is_midi_path);
                        if is_midi {
                            match (dropped.path, dropped.bytes) {
                                (Some(path), _) => load_midi_path(
                                    state,
                                    &mut pipeline,
                                    &path,
                                    config,
                                    noise_gate_db,
                                    ctx,
                                ),
                                (None, Some(bytes)) => load_midi_bytes(
                                    state,
                                    &mut pipeline,
                                    dropped.name,
                                    bytes,
                                    config,
                                    noise_gate_db,
                                    ctx,
                                ),
                                (None, None) => {
                                    nih_plug::nih_log!("Notefy: dropped MIDI has no data")
                                }
                            }
                        } else {
                            match (dropped.path, dropped.bytes) {
                                (Some(path), _) => begin_audio_load(
                                    state,
                                    &mut pipeline,
                                    setter,
                                    dropped.name,
                                    ClipSource::Path(path),
                                    config,
                                    noise_gate_db,
                                    ctx,
                                ),
                                (None, Some(bytes)) => begin_audio_load(
                                    state,
                                    &mut pipeline,
                                    setter,
                                    dropped.name,
                                    ClipSource::Bytes(bytes),
                                    config,
                                    noise_gate_db,
                                    ctx,
                                ),
                                (None, None) => {
                                    nih_plug::nih_log!("Notefy: dropped audio has no data")
                                }
                            }
                        }
                    }

                    if actions.open_audio {
                        start_dialog(&state.dialogs, DialogKind::OpenAudio, ctx);
                    }

                    if actions.open_midi {
                        start_dialog(&state.dialogs, DialogKind::OpenMidi, ctx);
                    }

                    if actions.export_midi {
                        start_dialog(&state.dialogs, DialogKind::ExportMidi, ctx);
                    }

                    if audition_pending
                        || pipeline.is_playing()
                        || state.reanalysis.lock().due_at.is_some()
                    {
                        ctx.request_repaint_after(Duration::from_millis(16));
                    }

                    #[cfg(debug_assertions)]
                    {
                        use nih_plug_egui::egui::{Align2, Color32, FontId, Pos2};
                        let rect = ui.max_rect();
                        let text = format!("dropped: {}", state.shared.dropped_frames());
                        ui.painter().text(
                            Pos2::new(rect.left() + 6.0, rect.bottom() - 4.0),
                            Align2::LEFT_BOTTOM,
                            text,
                            FontId::monospace(10.0),
                            Color32::from_gray(120),
                        );
                    }
                });
        },
    )?;

    let editor: Box<dyn Editor> = Box::new(EditorWithStandalone {
        inner,
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        drop_state,
        shared: editor_shared,
    });
    Some(editor)
}

/// Installs standalone file-drop hooks around the platform editor window.
struct EditorWithStandalone {
    inner: Box<dyn Editor>,
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    drop_state: Arc<DropState>,
    shared: Arc<AudioShared>,
}

/// Keeps the platform drop hooks alive for as long as the host holds the editor handle.
struct EditorHandle {
    _inner: Box<dyn std::any::Any + Send>,
    #[allow(dead_code)] // Dropped with the handle; teardown runs in `DropGuard::drop`.
    _drop_guard: Option<DropGuard>,
}

impl Editor for EditorWithStandalone {
    fn spawn(
        &self,
        parent: ParentWindowHandle,
        context: Arc<dyn GuiContext>,
    ) -> Box<dyn std::any::Any + Send> {
        let is_standalone = context.plugin_api() == PluginApi::Standalone;
        self.shared.set_standalone(is_standalone);
        #[cfg(target_os = "windows")]
        let hwnd = match &parent {
            ParentWindowHandle::Win32Hwnd(hwnd) => Some(*hwnd),
            _ => None,
        };
        #[cfg(target_os = "macos")]
        let ns_view = match &parent {
            ParentWindowHandle::AppKitNsView(ns_view) => Some(*ns_view),
            _ => None,
        };
        let handle = self.inner.spawn(parent, context);
        #[cfg(target_os = "windows")]
        let drop_guard = hwnd.map(|hwnd| {
            // The baseview window is created synchronously by `spawn`.
            let guard = unsafe {
                crate::platform_drop::win_drop::install(
                    hwnd,
                    self.drop_state.clone(),
                    is_standalone,
                )
            };
            // DAW hosts own the parent window, so only the standalone (which creates its
            // own top-level window) takes the launcher icon. baseview registers its class
            // with a NULL hIcon, so the exe icon alone never reaches the title bar/taskbar.
            if is_standalone {
                unsafe { win_icon::install(hwnd) };
            }
            guard
        });
        #[cfg(target_os = "macos")]
        let drop_guard = ns_view.map(|ns_view| unsafe {
            crate::platform_drop::mac_drop::install(ns_view, self.drop_state.clone(), is_standalone)
        });
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        let drop_guard = None;
        Box::new(EditorHandle {
            _inner: handle,
            _drop_guard: drop_guard,
        })
    }

    fn size(&self) -> (u32, u32) {
        self.inner.size()
    }

    fn set_scale_factor(&self, factor: f32) -> bool {
        self.inner.set_scale_factor(factor)
    }

    fn param_value_changed(&self, id: &str, normalized_value: f32) {
        self.inner.param_value_changed(id, normalized_value)
    }

    fn param_modulation_changed(&self, id: &str, modulation_offset: f32) {
        self.inner.param_modulation_changed(id, modulation_offset)
    }

    fn param_values_changed(&self) {
        self.inner.param_values_changed()
    }
}

/// Direct Win32 FFI for the standalone window icon; no extra crate needed.
#[cfg(target_os = "windows")]
mod win_icon {
    use std::ffi::c_void;
    use std::ptr;

    type Hwnd = *mut c_void;
    type HIcon = *mut c_void;

    const WM_SETICON: u32 = 0x0080;
    const ICON_SMALL: usize = 0;
    const ICON_BIG: usize = 1;

    #[link(name = "user32")]
    extern "system" {
        fn SendMessageW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleFileNameW(module: *mut c_void, buf: *mut u16, size: u32) -> u32;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn ExtractIconExW(
            file: *const u16,
            index: i32,
            big: *mut HIcon,
            small: *mut HIcon,
            count: u32,
        ) -> u32;
    }

    /// Best big/small icons from the running exe (standalone only, so the exe is ours).
    /// `ExtractIconExW` returns 16px for `small` and 32px for `big` from the PNG ICO;
    /// `LoadIconW`/`LoadImageW` cannot select sizes for PNG icons. Handles are
    /// intentionally never passed to `DestroyIcon`: the window keeps them for the
    /// process lifetime.
    pub(super) fn load() -> (HIcon, HIcon) {
        // Zero-initialized, so the path stays NUL-terminated when it fits.
        let mut path = [0u16; 1024];
        let len = unsafe { GetModuleFileNameW(ptr::null_mut(), path.as_mut_ptr(), 1024) };
        if len == 0 || len >= 1024 {
            return (ptr::null_mut(), ptr::null_mut());
        }
        let mut big: HIcon = ptr::null_mut();
        let mut small: HIcon = ptr::null_mut();
        let got = unsafe { ExtractIconExW(path.as_ptr(), 0, &mut big, &mut small, 1) };
        if got == 0 {
            (ptr::null_mut(), ptr::null_mut())
        } else {
            (small, big)
        }
    }

    /// Points the top-level window at the embedded exe icon. Called once from `spawn()`
    /// after the baseview window exists; failures only keep the default icon.
    pub(super) unsafe fn install(hwnd: Hwnd) {
        if hwnd.is_null() {
            return;
        }
        let (small, big) = load();
        if small.is_null() || big.is_null() {
            nih_plug::nih_log!("Notefy: could not extract app icon; launcher icon disabled");
            return;
        }
        unsafe {
            SendMessageW(hwnd, WM_SETICON, ICON_SMALL, small as isize);
            SendMessageW(hwnd, WM_SETICON, ICON_BIG, big as isize);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::{a4_wav_bytes, AnalyzedClip};
    use crate::pipeline::{AudioShared, RING_CAPACITY};
    use nih_plug::prelude::{GuiContext, ParamPtr, PluginState};
    use std::collections::BTreeMap;
    use std::sync::atomic::AtomicUsize;
    use std::sync::Weak;
    use std::time::{Duration, Instant};

    struct ParamContext {
        sets: Arc<AtomicUsize>,
        last_normalized: Arc<std::sync::Mutex<Option<f32>>>,
    }

    impl GuiContext for ParamContext {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Standalone
        }

        fn request_resize(&self) -> bool {
            true
        }

        unsafe fn raw_begin_set_parameter(&self, _param: ParamPtr) {}

        unsafe fn raw_set_parameter_normalized(&self, _param: ParamPtr, normalized: f32) {
            self.sets.fetch_add(1, Ordering::SeqCst);
            *self.last_normalized.lock().unwrap() = Some(normalized);
        }

        unsafe fn raw_end_set_parameter(&self, _param: ParamPtr) {}

        fn get_state(&self) -> PluginState {
            PluginState {
                version: String::new(),
                params: BTreeMap::new(),
                fields: BTreeMap::new(),
            }
        }

        fn set_state(&self, _state: PluginState) {}
    }

    fn make_pipeline() -> UiPipeline {
        let (_prod, cons) = rtrb::RingBuffer::new(RING_CAPACITY);
        UiPipeline::new(cons, &AudioShared::new(48_000.0))
    }

    fn make_editor_state() -> (EditorUserState, rtrb::Consumer<f32>) {
        let params = Arc::new(NotefyParams::default());
        let shared = Arc::new(AudioShared::new(48_000.0));
        shared.set_standalone(true);
        let (_pitch_tx, pitch_rx) = rtrb::RingBuffer::new(RING_CAPACITY);
        let mut pipeline = UiPipeline::new(pitch_rx, &shared);
        let (audition_tx, audition_rx) =
            rtrb::RingBuffer::new(crate::audition::AUDITION_RING_CAPACITY);
        pipeline.set_audition_tx(audition_tx);
        let samples = (0..48_000)
            .map(|i| 0.4 * (std::f32::consts::TAU * 440.0 * i as f32 / 48_000.0).sin())
            .collect();
        pipeline.load_analyzed_clip(AnalyzedClip {
            clip: crate::clip::LoadedClip {
                name: "recording.wav".to_owned(),
                sample_rate: 48_000.0,
                samples,
            }
            .into(),
            events: vec![notefy_dsp::NoteEvent {
                id: 1,
                midi: 69,
                start_sec: 0.0,
                end_sec: 1.0,
                avg_cents: 0.0,
                confidence: 1.0,
                is_active: false,
            }],
            duration_sec: 1.0,
        });
        let instruments = InstrumentStore::load(None, "");
        let last_persisted_instrument = params.tab_instrument.read().clone();
        let last_detection_settings = settings::detection_settings(&params);
        (
            EditorUserState {
                ui: NotefyUi::new(),
                pipeline: Mutex::new(pipeline),
                shared,
                params,
                dialogs: Arc::new(Dialogs::default()),
                drop_state: Arc::new(DropState::default()),
                clip_job: Mutex::new(None),
                instruments,
                last_persisted_instrument,
                last_instrument_rev: 0,
                last_detection_settings,
                reanalysis: Mutex::new(ReanalysisSchedule::default()),
                last_preview_at: None,
                last_preview_value: None,
            },
            audition_rx,
        )
    }

    fn wait_for_reanalysis(state: &EditorUserState, pipeline: &mut UiPipeline) {
        let (job, reanalysis) = state
            .clip_job
            .lock()
            .take()
            .expect("re-analysis job started");
        assert!(reanalysis, "re-analysis job flag must be set");
        let deadline = Instant::now() + Duration::from_secs(5);
        while drain_clip_job(&job, pipeline, true) {
            assert!(Instant::now() < deadline, "re-analysis did not finish");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Spawn a job and keep a weak handle to the worker's closure so tests can wait for exit.
    fn spawn_job(bytes: &[u8]) -> (Weak<()>, ClipAnalysisJob) {
        let worker = Arc::new(());
        let weak = Arc::downgrade(&worker);
        let job = ClipAnalysisJob::spawn(
            "test.wav".to_owned(),
            ClipSource::Bytes(bytes.into()),
            TrackerConfig::default(),
            -50.0,
            Box::new(move || {
                let _ = &worker;
            }),
        );
        (weak, job)
    }

    fn wait_for_worker(weak: &Weak<()>) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while weak.strong_count() > 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(weak.strong_count(), 0, "worker did not finish");
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn embedded_icon_has_small_and_big() {
        // Proves the resource reached this binary and sized extraction (16/32) works.
        let (small, big) = win_icon::load();
        assert!(
            !small.is_null() && !big.is_null(),
            "embedded exe icon missing from test binary"
        );
    }

    #[test]
    fn drain_clip_job_applies_finished_and_skips_superseded_progress() {
        let mut pipeline = make_pipeline();
        pipeline.begin_clip_load("a4.wav".to_owned());
        let (weak, job) = spawn_job(&a4_wav_bytes(2.0));
        // Let the worker queue `Decoding`, `Progress` and `Finished` before the first drain.
        wait_for_worker(&weak);

        assert!(!drain_clip_job(&job, &mut pipeline, false));
        let snap = pipeline.snapshot();
        assert!(snap.loading.is_none());
        // `Finished` restarts the playhead; applying a superseded `Progress` would move it.
        assert_eq!(snap.now_sec, 0.0);
        assert_eq!(snap.events.len(), 1, "{:?}", snap.events);
        assert_eq!(snap.events[0].midi, 69);
        assert_eq!(
            pipeline.loaded_clip().map(|clip| clip.name.as_str()),
            Some("test.wav")
        );
    }

    #[test]
    fn drain_clip_job_failed_input_clears_loading() {
        let mut pipeline = make_pipeline();
        pipeline.begin_clip_load("bad.wav".to_owned());
        let (_weak, job) = spawn_job(b"not audio");

        let deadline = Instant::now() + Duration::from_secs(5);
        while drain_clip_job(&job, &mut pipeline, false) {
            assert!(Instant::now() < deadline, "worker never failed");
            std::thread::sleep(Duration::from_millis(5));
        }

        assert!(pipeline.snapshot().loading.is_none());
        assert!(pipeline.loaded_clip().is_none());
    }

    #[test]
    fn tab_variant_mapping_round_trips_and_clamps() {
        for (param, idx) in [(1, 0), (2, 1), (3, 2)] {
            assert_eq!(tab_variant_param_to_idx(param), idx);
            assert_eq!(tab_variant_idx_to_param(idx), param);
        }

        // Out-of-range values clamp into 1..=3 / 0..=2 without panicking.
        assert_eq!(tab_variant_param_to_idx(0), 0);
        assert_eq!(tab_variant_param_to_idx(-7), 0);
        assert_eq!(tab_variant_param_to_idx(99), 2);
        assert_eq!(tab_variant_param_to_idx(i32::MAX), 2);
        assert_eq!(tab_variant_idx_to_param(3), 3);
        assert_eq!(tab_variant_idx_to_param(99), 3);
        assert_eq!(tab_variant_idx_to_param(usize::MAX), 3);
    }

    #[test]
    fn midi_path_detection_accepts_mid_extensions_case_insensitively() {
        assert!(is_midi_path(Path::new("song.mid")));
        assert!(is_midi_path(Path::new("song.midi")));
        assert!(is_midi_path(Path::new("song.MID")));
        assert!(is_midi_path(Path::new("song.MiDi")));
        assert!(!is_midi_path(Path::new("song.wav")));
        assert!(!is_midi_path(Path::new("song")));
    }

    #[test]
    fn opening_audio_disarms_record() {
        let (state, _audition_rx) = make_editor_state();
        let mut pipeline = state.pipeline.lock();
        assert!(state.params.sync_transport.value(), "armed by default");

        let sets = Arc::new(AtomicUsize::new(0));
        let mock = ParamContext {
            sets: sets.clone(),
            last_normalized: Arc::default(),
        };
        let setter = ParamSetter::new(&mock);
        begin_audio_load(
            &state,
            &mut pipeline,
            &setter,
            "clip.wav".to_owned(),
            ClipSource::Bytes(a4_wav_bytes(0.2).into()),
            TrackerConfig::default(),
            -50.0,
            &egui::Context::default(),
        );

        assert_eq!(
            sets.load(Ordering::SeqCst),
            1,
            "audio load sets Record=false"
        );
        assert_eq!(
            *mock.last_normalized.lock().unwrap(),
            Some(0.0),
            "Record must be sent the false value"
        );
        assert!(
            !pipeline.record_armed(),
            "pipeline disarms on the same frame"
        );
        assert!(pipeline.snapshot().loading.is_some(), "clip load starts");
    }

    #[test]
    fn editor_instrument_action_updates_store_and_persisted_param() {
        let mut instruments = InstrumentStore::load(None, "");
        let persisted = RwLock::new(String::new());

        apply_instrument_action(
            &mut instruments,
            &persisted,
            InstrumentAction::SaveAsNew {
                name: "Drop D".to_owned(),
                strings: vec![64, 59, 55, 50, 45, 38],
                max_fret: 24,
            },
        );

        assert_eq!(instruments.active_id(), "custom:1");
        assert_eq!(
            instruments.working_profile().strings,
            vec![64, 59, 55, 50, 45, 38]
        );
        let snapshot = notefy_dsp::tab::ActiveInstrumentSnapshot::from_json(&persisted.read())
            .expect("instrument action should persist a valid snapshot");
        assert_eq!(snapshot.id, "custom:1");
        assert_eq!(snapshot.name, "Drop D");
        assert_eq!(snapshot.strings, vec![64, 59, 55, 50, 45, 38]);
    }

    #[test]
    fn editor_reloads_instrument_store_on_preset_change() {
        let (mut state, _audition_rx) = make_editor_state();
        let bass = notefy_dsp::tab::ActiveInstrumentSnapshot {
            id: notefy_dsp::tab::BUILTIN_BASS_4_ID.to_owned(),
            name: "Bass (4-String Standard)".to_owned(),
            strings: vec![43, 38, 33, 28],
            max_fret: 24,
        };
        let persisted = bass.to_json();
        *state.params.tab_instrument.write() = persisted.clone();

        sync_persisted_instrument(&mut state);

        assert_eq!(
            state.instruments.active_id(),
            notefy_dsp::tab::BUILTIN_BASS_4_ID
        );
        assert_eq!(state.instruments.working_profile().strings, bass.strings);
        assert_eq!(state.last_persisted_instrument, persisted);
        assert_eq!(
            state.last_instrument_rev, 0,
            "next frame must push the reloaded store into the UI"
        );
    }

    #[test]
    fn start_clip_job_clears_pending_reanalysis_state() {
        let (state, _audition_rx) = make_editor_state();
        *state.reanalysis.lock() = ReanalysisSchedule {
            due_at: Some(Instant::now()),
            pending_confirm: true,
        };

        let mut pipeline = state.pipeline.lock();
        start_clip_job(
            &state,
            &mut pipeline,
            "clip.wav".to_owned(),
            ClipSource::Bytes(a4_wav_bytes(0.2).into()),
            TrackerConfig::default(),
            -50.0,
            &egui::Context::default(),
        );

        let schedule = state.reanalysis.lock();
        assert!(schedule.due_at.is_none());
        assert!(!schedule.pending_confirm);
        assert!(state
            .clip_job
            .lock()
            .as_ref()
            .is_some_and(|(_, reanalysis)| !reanalysis));
    }

    #[test]
    fn editor_settings_change_debounces_and_reanalyzes_clip() {
        let (mut state, _audition_rx) = make_editor_state();
        let mut pipeline = state.pipeline.lock();
        let loaded_clip = pipeline.loaded_clip().unwrap() as *const _;
        let now = Instant::now();
        let changed = settings::DetectionSettings {
            noise_gate_db: -45.0,
            ..state.last_detection_settings
        };
        update_reanalysis_schedule(
            &mut state.last_detection_settings,
            &state.reanalysis,
            &state.shared,
            &pipeline,
            changed,
            now,
        );
        assert_eq!(
            state.reanalysis.lock().due_at,
            Some(now + Duration::from_millis(150))
        );
        assert!(!start_reanalysis_if_due(
            &state.reanalysis,
            &state.params,
            &state.clip_job,
            &mut pipeline,
            now + Duration::from_millis(149),
            &egui::Context::default(),
        ));
        let ctx = egui::Context::default();
        assert!(start_reanalysis_if_due(
            &state.reanalysis,
            &state.params,
            &state.clip_job,
            &mut pipeline,
            now + Duration::from_millis(150),
            &ctx,
        ));
        assert!(state
            .clip_job
            .lock()
            .as_ref()
            .is_some_and(|(_, reanalysis)| *reanalysis));
        {
            let snap = pipeline.snapshot();
            let loading = snap.loading.clone().expect("reanalysis loading indicator");
            assert_eq!(loading.label, "recording.wav");
            assert_eq!(loading.progress, None);
            assert!(!snap.events.is_empty(), "reanalysis keeps the board");
        }
        wait_for_reanalysis(&state, &mut pipeline);
        assert_eq!(pipeline.loaded_clip().unwrap() as *const _, loaded_clip);
        assert!(!pipeline.snapshot().events.is_empty());
        assert!(pipeline.snapshot().loading.is_none());
    }

    #[test]
    fn editor_manual_edit_triggers_confirmation_banner_before_reanalysis() {
        let (mut state, _audition_rx) = make_editor_state();
        let mut pipeline = state.pipeline.lock();
        pipeline
            .apply_note_edit(notefy_ui::NoteEditAction::Create {
                midi: 60,
                start_sec: 1.0,
                end_sec: 1.5,
            })
            .unwrap();
        let changed = settings::DetectionSettings {
            noise_gate_db: -40.0,
            ..state.last_detection_settings
        };
        update_reanalysis_schedule(
            &mut state.last_detection_settings,
            &state.reanalysis,
            &state.shared,
            &pipeline,
            changed,
            Instant::now(),
        );
        assert!(state.reanalysis.lock().pending_confirm);
        assert!(state.reanalysis.lock().due_at.is_none());
        assert!(state.clip_job.lock().is_none());

        let ctx = egui::Context::default();
        confirm_reanalysis(
            &state.reanalysis,
            &state.params,
            &state.clip_job,
            &mut pipeline,
            &ctx,
        );
        assert!(!state.reanalysis.lock().pending_confirm);
        assert!(!pipeline.has_manual_edits());
        assert!(state.clip_job.lock().is_some());
        assert!(pipeline.snapshot().loading.is_some());
        wait_for_reanalysis(&state, &mut pipeline);
    }

    #[test]
    fn editor_settings_preview_throttles_drag_and_plays_on_release() {
        let (mut state, mut audition_rx) = make_editor_state();
        let mut pipeline = state.pipeline.lock();
        let t0 = Instant::now();
        let feedback = |ms, immediate| settings::SettingsFeedback {
            preview_duration_ms: Some(ms),
            immediate,
            ..Default::default()
        };

        assert!(handle_settings_feedback(
            &state.params,
            &state.shared,
            &mut state.last_preview_at,
            &mut state.last_preview_value,
            &mut pipeline,
            feedback(20.0, false),
            t0,
        ));
        state
            .shared
            .acknowledge_audition_flush(state.shared.audition_flush_epoch());
        pipeline.pump_audition(&state.shared);
        assert_eq!(std::iter::from_fn(|| audition_rx.pop().ok()).count(), 960);

        assert!(!handle_settings_feedback(
            &state.params,
            &state.shared,
            &mut state.last_preview_at,
            &mut state.last_preview_value,
            &mut pipeline,
            feedback(40.0, false),
            t0 + Duration::from_millis(100),
        ));
        pipeline.pump_audition(&state.shared);
        assert!(audition_rx.pop().is_err());

        assert!(handle_settings_feedback(
            &state.params,
            &state.shared,
            &mut state.last_preview_at,
            &mut state.last_preview_value,
            &mut pipeline,
            feedback(40.0, true),
            t0 + Duration::from_millis(110),
        ));
        state
            .shared
            .acknowledge_audition_flush(state.shared.audition_flush_epoch());
        pipeline.pump_audition(&state.shared);
        assert_eq!(std::iter::from_fn(|| audition_rx.pop().ok()).count(), 1_920);
    }
}
