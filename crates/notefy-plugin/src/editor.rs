//! `nih_plug_egui` editor wiring `UiPipeline`, `NotefyUi`, and the Settings panel.

use crate::clip::{
    copy_midi_to_clipboard, export_midi_to_path, ClipAnalysisJob, ClipJobUpdate, ClipSource,
};
use crate::instruments::InstrumentStore;
use crate::params::{AccidentalStyleParam, NotefyParams};
use crate::pipeline::{AudioShared, UiPipeline};
use crate::settings;
use nih_plug::prelude::{Editor, GuiContext, ParentWindowHandle, PluginApi};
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

/// Tempo assumed when exporting the board; Notefy has no tempo parameter.
const EXPORT_TEMPO_BPM: f64 = 120.0;
const AUDIO_EXTENSIONS: &[&str] = &["wav", "mp3", "flac", "ogg"];

/// Paths dropped through `WM_DROPFILES` on Windows, drained from `update()`.
type DropQueue = Arc<Mutex<Vec<PathBuf>>>;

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
/// pick the result up on a later frame.
fn start_dialog(dialogs: &Arc<Dialogs>, kind: DialogKind, ctx: &egui::Context) {
    if dialogs.open.swap(true, Ordering::AcqRel) {
        return;
    }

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
    *state.clip_job.lock() = Some(job);
    pipeline.begin_clip_load(name);
    ctx.request_repaint();
}

/// Drain this frame's `ClipJobUpdate`s; only the latest `Progress` is applied, and it is
/// dropped when `Finished`/`Failed`/disconnect arrived in the same drain. Returns whether
/// the job is still running.
fn drain_clip_job(job: &ClipAnalysisJob, pipeline: &mut UiPipeline) -> bool {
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
                pipeline.finish_clip_load(analyzed);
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
        pipeline.apply_clip_progress(progress, events, analyzed_sec);
    }
    running
}

/// Poll the in-flight clip job, keeping it in `state.clip_job` while it runs.
fn poll_clip_job(state: &EditorUserState, pipeline: &mut UiPipeline, ctx: &egui::Context) {
    let Some(job) = state.clip_job.lock().take() else {
        return;
    };
    if drain_clip_job(&job, pipeline) {
        *state.clip_job.lock() = Some(job);
        // Keeps the top-bar spinner and progress bar animating.
        ctx.request_repaint();
    }
}

struct EditorUserState {
    ui: NotefyUi,
    pipeline: Mutex<UiPipeline>,
    shared: Arc<AudioShared>,
    params: Arc<NotefyParams>,
    dialogs: Arc<Dialogs>,
    drops: DropQueue,
    /// In-flight background clip analysis; replacing or dropping it cancels it.
    clip_job: Mutex<Option<ClipAnalysisJob>>,
    instruments: InstrumentStore,
    last_instrument_rev: u64,
}

pub fn create(
    params: Arc<NotefyParams>,
    shared: Arc<AudioShared>,
    consumer: rtrb::Consumer<PitchFrame>,
    audition_tx: rtrb::Producer<f32>,
) -> Option<Box<dyn Editor>> {
    let egui_state = params.editor_state.clone();
    let drops: DropQueue = Arc::default();
    let editor_shared = shared.clone();
    let mut pipeline = UiPipeline::new(consumer, &shared);
    pipeline.set_audition_tx(audition_tx);
    let instruments = InstrumentStore::load(
        crate::instruments::default_config_path(),
        &params.tab_instrument.read(),
    );
    let user_state = EditorUserState {
        ui: NotefyUi::new(),
        pipeline: Mutex::new(pipeline),
        shared,
        params,
        dialogs: Arc::new(Dialogs::default()),
        drops: drops.clone(),
        clip_job: Mutex::new(None),
        instruments,
        last_instrument_rev: 0,
    };

    let inner = create_egui_editor(
        egui_state.clone(),
        user_state,
        |ctx, state| {
            notefy_ui::apply_theme(ctx);
            state.pipeline.lock().mark_opened();
        },
        move |ctx, setter, state| {
            ResizableWindow::new("notefy")
                .min_size(Vec2::new(480.0, 300.0))
                .show(ctx, &egui_state, |ui| {
                    let mut pipeline = state.pipeline.lock();
                    settings::sync_pipeline(&state.params, &mut pipeline);
                    pipeline.pump(&state.shared);
                    poll_clip_job(state, &mut pipeline, ctx);
                    let standalone = state.shared.is_standalone();
                    state.ui.set_standalone(standalone);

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
                    panel.show_inside(ui, |ui| {
                        settings::show(ui, &state.params, setter, standalone);
                    });

                    let actions = {
                        let snapshot = pipeline.snapshot();
                        state
                            .ui
                            .set_show_confidence_meter(state.params.show_confidence_meter.value());
                        state.ui.set_show_tab(state.params.show_tab.value());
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
                    }

                    if actions.toggle_accidental_style {
                        let next = match state.params.accidental_style.value() {
                            AccidentalStyleParam::Sharps => AccidentalStyleParam::Flats,
                            AccidentalStyleParam::Flats => AccidentalStyleParam::Sharps,
                        };
                        setter.begin_set_parameter(&state.params.accidental_style);
                        setter.set_parameter(&state.params.accidental_style, next);
                        setter.end_set_parameter(&state.params.accidental_style);
                        settings::sync_pipeline(&state.params, &mut pipeline);
                    }

                    if !standalone && actions.toggle_follow_host {
                        let next = !state.params.sync_transport.value();
                        setter.begin_set_parameter(&state.params.sync_transport);
                        setter.set_parameter(&state.params.sync_transport, next);
                        setter.end_set_parameter(&state.params.sync_transport);
                        settings::sync_pipeline(&state.params, &mut pipeline);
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
                        }
                        pipeline.apply_actions(UiActions {
                            clear_history: actions.clear_history,
                            delete_note_id: actions.delete_note_id,
                            ..Default::default()
                        });
                    }

                    if let Some(sec) = actions.seek_to_sec {
                        pipeline.seek_to(sec);
                    }

                    if actions.copy_midi {
                        let events = pipeline.snapshot().events.to_vec();
                        if let Err(err) = copy_midi_to_clipboard(&events, EXPORT_TEMPO_BPM) {
                            nih_plug::nih_log!("Notefy: could not copy MIDI: {err}");
                        }
                    }

                    if let Some(ev) = actions.audition_note {
                        pipeline.trigger_audition(ev);
                    }
                    pipeline.pump_audition();

                    let config = pipeline.config();
                    let noise_gate_db = state.params.noise_gate_db.value();

                    // Dialog results and Win32 drops are queued by other threads.
                    let selection = state.dialogs.result.lock().take();
                    if let Some((kind, path)) = selection {
                        match kind {
                            DialogKind::OpenAudio => start_clip_job(
                                state,
                                &mut pipeline,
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

                    // Multiple dropped files: the last one wins.
                    if let Some(path) = state.drops.lock().drain(..).next_back() {
                        if is_midi_path(&path) {
                            load_midi_path(state, &mut pipeline, &path, config, noise_gate_db, ctx);
                        } else {
                            start_clip_job(
                                state,
                                &mut pipeline,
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
                                (Some(path), _) => start_clip_job(
                                    state,
                                    &mut pipeline,
                                    dropped.name,
                                    ClipSource::Path(path),
                                    config,
                                    noise_gate_db,
                                    ctx,
                                ),
                                (None, Some(bytes)) => start_clip_job(
                                    state,
                                    &mut pipeline,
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

    #[cfg(target_os = "windows")]
    let editor: Box<dyn Editor> = Box::new(EditorWithStandalone {
        inner,
        drops,
        shared: editor_shared,
    });
    #[cfg(not(target_os = "windows"))]
    let editor: Box<dyn Editor> = Box::new(EditorWithStandalone {
        inner,
        shared: editor_shared,
    });
    Some(editor)
}

/// egui-baseview never forwards baseview's OLE drop events, so the baseview child
/// window is subclassed to accept legacy `WM_DROPFILES` drops instead.
struct EditorWithStandalone {
    inner: Box<dyn Editor>,
    #[cfg(target_os = "windows")]
    drops: DropQueue,
    shared: Arc<AudioShared>,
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
        let handle = self.inner.spawn(parent, context);
        #[cfg(target_os = "windows")]
        // The baseview window is created synchronously by `spawn`.
        if let Some(hwnd) = hwnd {
            unsafe { win_drop::install(hwnd, self.drops.clone()) };
            // DAW hosts own the parent window, so only the standalone (which creates its
            // own top-level window) takes the launcher icon. baseview registers its class
            // with a NULL hIcon, so the exe icon alone never reaches the title bar/taskbar.
            if is_standalone {
                unsafe { win_icon::install(hwnd) };
            }
        }
        handle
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

/// Direct Win32 FFI for `WM_DROPFILES`; no extra crate needed.
#[cfg(target_os = "windows")]
mod win_drop {
    use super::DropQueue;
    use parking_lot::Mutex;
    use std::collections::HashMap;
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use std::path::PathBuf;
    use std::ptr;
    use std::sync::OnceLock;

    type Hwnd = *mut core::ffi::c_void;
    type Hdrop = *mut core::ffi::c_void;
    type WndProc = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;

    const WM_NCDESTROY: u32 = 0x0082;
    const WM_DROPFILES: u32 = 0x0233;
    const GW_CHILD: u32 = 5;
    const GW_HWNDNEXT: u32 = 2;
    const GWLP_WNDPROC: i32 = -4;

    #[link(name = "user32")]
    extern "system" {
        fn CallWindowProcW(
            prev: WndProc,
            hwnd: Hwnd,
            msg: u32,
            wparam: usize,
            lparam: isize,
        ) -> isize;
        fn DefWindowProcW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn GetClassNameW(hwnd: Hwnd, buf: *mut u16, max: i32) -> i32;
        fn GetWindow(hwnd: Hwnd, cmd: u32) -> Hwnd;
        fn SetWindowLongPtrW(hwnd: Hwnd, index: i32, value: isize) -> isize;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn DragAcceptFiles(hwnd: Hwnd, accept: i32);
        fn DragFinish(hdrop: Hdrop);
        fn DragQueryFileW(hdrop: Hdrop, index: u32, buf: *mut u16, max: u32) -> u32;
    }

    #[link(name = "ole32")]
    extern "system" {
        fn RevokeDragDrop(hwnd: Hwnd) -> i32;
    }

    struct Subclass {
        old_proc: WndProc,
        drops: DropQueue,
    }

    fn subclasses() -> &'static Mutex<HashMap<isize, Subclass>> {
        static SUBCLASSES: OnceLock<Mutex<HashMap<isize, Subclass>>> = OnceLock::new();
        SUBCLASSES.get_or_init(Mutex::default)
    }

    fn class_name(hwnd: Hwnd) -> String {
        let mut buf = [0u16; 64];
        let len =
            unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) }.max(0) as usize;
        String::from_utf16_lossy(&buf[..len])
    }

    /// The baseview window is a direct child of the host's window and is named
    /// `Baseview-<guid>`.
    fn find_baseview_child(parent: Hwnd) -> Hwnd {
        let mut child = unsafe { GetWindow(parent, GW_CHILD) };
        while !child.is_null() {
            if class_name(child).starts_with("Baseview-") {
                return child;
            }
            child = unsafe { GetWindow(child, GW_HWNDNEXT) };
        }
        ptr::null_mut()
    }

    /// Called once the baseview window exists; accepts file drops via the legacy
    /// `WM_DROPFILES` path and forwards other messages to baseview's window proc.
    pub(super) unsafe fn install(parent: Hwnd, drops: DropQueue) {
        let parent_is_baseview = class_name(parent).starts_with("Baseview-");
        let child = find_baseview_child(parent);
        if child.is_null() {
            if parent_is_baseview {
                unsafe {
                    RevokeDragDrop(parent);
                    DragAcceptFiles(parent, 1);
                    subclass(parent, drops);
                }
            } else {
                nih_plug::nih_log!("Notefy: baseview child window not found; file drops disabled");
            }
            return;
        }
        // baseview's OLE drop target swallows Explorer drops and egui-baseview
        // never reads its events; drop it so the shell uses WM_DROPFILES. The
        // standalone's own baseview window sits in the same hit-test chain.
        unsafe { RevokeDragDrop(child) };
        if parent_is_baseview {
            unsafe { RevokeDragDrop(parent) };
            unsafe { DragAcceptFiles(parent, 1) };
            unsafe { subclass(parent, drops.clone()) };
        }
        unsafe { DragAcceptFiles(child, 1) };
        unsafe { subclass(child, drops) };
    }

    unsafe fn subclass(hwnd: Hwnd, drops: DropQueue) {
        if subclasses().lock().contains_key(&(hwnd as isize)) {
            return;
        }
        let old = unsafe {
            SetWindowLongPtrW(hwnd, GWLP_WNDPROC, wnd_proc as *const () as usize as isize)
        };
        if old != 0 {
            subclasses().lock().insert(
                hwnd as isize,
                Subclass {
                    old_proc: unsafe { std::mem::transmute::<isize, WndProc>(old) },
                    drops,
                },
            );
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: Hwnd,
        msg: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize {
        let entry = subclasses()
            .lock()
            .get(&(hwnd as isize))
            .map(|entry| (entry.old_proc, entry.drops.clone()));
        let Some((old_proc, drops)) = entry else {
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        };

        if msg == WM_DROPFILES {
            let hdrop = wparam as Hdrop;
            let count = unsafe { DragQueryFileW(hdrop, u32::MAX, ptr::null_mut(), 0) };
            let mut paths = Vec::with_capacity(count as usize);
            for index in 0..count {
                let len = unsafe { DragQueryFileW(hdrop, index, ptr::null_mut(), 0) } as usize;
                let mut buf = vec![0u16; len + 1];
                if unsafe { DragQueryFileW(hdrop, index, buf.as_mut_ptr(), buf.len() as u32) } > 0 {
                    buf.truncate(len);
                    paths.push(PathBuf::from(OsString::from_wide(&buf)));
                }
            }
            unsafe { DragFinish(hdrop) };
            drops.lock().extend(paths);
            return 0;
        }

        if msg == WM_NCDESTROY {
            subclasses().lock().remove(&(hwnd as isize));
        }
        unsafe { CallWindowProcW(old_proc, hwnd, msg, wparam, lparam) }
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
    use crate::clip::a4_wav_bytes;
    use crate::pipeline::{AudioShared, RING_CAPACITY};
    use std::sync::Weak;
    use std::time::{Duration, Instant};

    fn make_pipeline() -> UiPipeline {
        let (_prod, cons) = rtrb::RingBuffer::new(RING_CAPACITY);
        UiPipeline::new(cons, &AudioShared::new(48_000.0))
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

        assert!(!drain_clip_job(&job, &mut pipeline));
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
        while drain_clip_job(&job, &mut pipeline) {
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
}
