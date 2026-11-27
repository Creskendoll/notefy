//! `nih_plug_egui` editor wiring `UiPipeline`, `NotefyUi`, and the Settings panel.

use crate::clip::{analyze_audio_file, analyze_clip, decode_audio, export_midi_to_path};
use crate::params::{AccidentalStyleParam, NotefyParams};
use crate::pipeline::{AudioShared, UiPipeline};
use crate::settings;
use nih_plug::prelude::Editor;
#[cfg(target_os = "windows")]
use nih_plug::prelude::{GuiContext, ParentWindowHandle};
use nih_plug_egui::egui::{self, Vec2};
use nih_plug_egui::{create_egui_editor, resizable_window::ResizableWindow};
use notefy_dsp::tracker::TrackerConfig;
use notefy_dsp::PitchFrame;
use notefy_ui::{NotefyUi, UiActions};
use parking_lot::Mutex;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Tempo assumed when exporting the board; Notefy has no tempo parameter.
const EXPORT_TEMPO_BPM: f64 = 120.0;
const AUDIO_EXTENSIONS: &[&str] = &["wav", "mp3", "flac", "ogg"];

/// Paths dropped through `WM_DROPFILES` on Windows, drained from `update()`.
type DropQueue = Arc<Mutex<Vec<PathBuf>>>;

#[derive(Clone, Copy)]
enum DialogKind {
    OpenAudio,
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

    // macOS's rfd sync API must run on the main thread, so keep it inline there.
    #[cfg(target_os = "macos")]
    {
        let _ = ctx;
        if let Some(path) = pick(kind) {
            *dialogs.result.lock() = Some((kind, path));
        }
        dialogs.open.store(false, Ordering::Release);
    }

    #[cfg(not(target_os = "macos"))]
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
}

fn pick(kind: DialogKind) -> Option<PathBuf> {
    match kind {
        DialogKind::OpenAudio => rfd::FileDialog::new()
            .add_filter("Audio", AUDIO_EXTENSIONS)
            .pick_file(),
        DialogKind::ExportMidi => rfd::FileDialog::new()
            .add_filter("MIDI", &["mid"])
            .set_file_name("notefy.mid")
            .save_file(),
    }
}

fn load_file(pipeline: &mut UiPipeline, path: &Path, config: TrackerConfig, noise_gate_db: f32) {
    let name = path.file_name().map_or_else(
        || "audio".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    match analyze_audio_file(name, path, config, noise_gate_db) {
        Ok(analyzed) => pipeline.load_analyzed_clip(analyzed),
        Err(err) => nih_plug::nih_log!("Notefy: {err}"),
    }
}

struct EditorUserState {
    ui: NotefyUi,
    pipeline: Mutex<UiPipeline>,
    shared: Arc<AudioShared>,
    params: Arc<NotefyParams>,
    dialogs: Arc<Dialogs>,
    drops: DropQueue,
}

pub fn create(
    params: Arc<NotefyParams>,
    shared: Arc<AudioShared>,
    consumer: rtrb::Consumer<PitchFrame>,
    audition_tx: rtrb::Producer<f32>,
) -> Option<Box<dyn Editor>> {
    let egui_state = params.editor_state.clone();
    let drops: DropQueue = Arc::default();
    let mut pipeline = UiPipeline::new(consumer, &shared);
    pipeline.set_audition_tx(audition_tx);
    let user_state = EditorUserState {
        ui: NotefyUi::new(),
        pipeline: Mutex::new(pipeline),
        shared,
        params,
        dialogs: Arc::new(Dialogs::default()),
        drops: drops.clone(),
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

                    // Reserve bottom strip before NotefyUi consumes remaining height.
                    egui::TopBottomPanel::bottom("notefy_settings").show_inside(ui, |ui| {
                        settings::show(ui, &state.params, setter);
                    });

                    let actions = {
                        let snapshot = pipeline.snapshot();
                        state
                            .ui
                            .set_show_confidence_meter(state.params.show_confidence_meter.value());
                        state.ui.show(ui, &snapshot)
                    };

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

                    if actions.toggle_follow_host {
                        let next = !state.params.sync_transport.value();
                        setter.begin_set_parameter(&state.params.sync_transport);
                        setter.set_parameter(&state.params.sync_transport, next);
                        setter.end_set_parameter(&state.params.sync_transport);
                        settings::sync_pipeline(&state.params, &mut pipeline);
                    }

                    if actions.clear_history || actions.delete_note_id.is_some() {
                        pipeline.apply_actions(UiActions {
                            clear_history: actions.clear_history,
                            delete_note_id: actions.delete_note_id,
                            ..Default::default()
                        });
                    }

                    if let Some(sec) = actions.seek_to_sec {
                        pipeline.seek_to(sec);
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
                            DialogKind::OpenAudio => {
                                load_file(&mut pipeline, &path, config, noise_gate_db)
                            }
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

                    let dropped_paths: Vec<PathBuf> = state.drops.lock().drain(..).collect();
                    for path in dropped_paths {
                        load_file(&mut pipeline, &path, config, noise_gate_db);
                    }

                    if let Some(dropped) = actions.dropped_audio {
                        match decode_audio(
                            dropped.name,
                            dropped.path.as_deref(),
                            dropped.bytes.as_deref(),
                        ) {
                            Ok(clip) => {
                                let analyzed = analyze_clip(clip, config, noise_gate_db);
                                pipeline.load_analyzed_clip(analyzed);
                            }
                            Err(err) => nih_plug::nih_log!("Notefy: {err}"),
                        }
                    }

                    if actions.open_audio {
                        start_dialog(&state.dialogs, DialogKind::OpenAudio, ctx);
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
    let editor: Box<dyn Editor> = Box::new(WithFileDrops { inner, drops });
    #[cfg(not(target_os = "windows"))]
    let editor: Box<dyn Editor> = inner;
    Some(editor)
}

/// egui-baseview never forwards baseview's OLE drop events, so the baseview child
/// window is subclassed to accept legacy `WM_DROPFILES` drops instead.
#[cfg(target_os = "windows")]
struct WithFileDrops {
    inner: Box<dyn Editor>,
    drops: DropQueue,
}

#[cfg(target_os = "windows")]
impl Editor for WithFileDrops {
    fn spawn(
        &self,
        parent: ParentWindowHandle,
        context: Arc<dyn GuiContext>,
    ) -> Box<dyn std::any::Any + Send> {
        let hwnd = match &parent {
            ParentWindowHandle::Win32Hwnd(hwnd) => Some(*hwnd),
            _ => None,
        };
        let handle = self.inner.spawn(parent, context);
        // The baseview window is created synchronously by `spawn`.
        if let Some(hwnd) = hwnd {
            unsafe { win_drop::install(hwnd, self.drops.clone()) };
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
        let child = find_baseview_child(parent);
        if child.is_null() {
            nih_plug::nih_log!("Notefy: baseview child window not found; file drops disabled");
            return;
        }
        // baseview's OLE drop target swallows Explorer drops and egui-baseview
        // never reads its events; drop it so the shell uses WM_DROPFILES. The
        // standalone's own baseview window sits in the same hit-test chain.
        unsafe { RevokeDragDrop(child) };
        if class_name(parent).starts_with("Baseview-") {
            unsafe { RevokeDragDrop(parent) };
        }
        unsafe { DragAcceptFiles(child, 1) };
        let old = unsafe {
            SetWindowLongPtrW(child, GWLP_WNDPROC, wnd_proc as *const () as usize as isize)
        };
        if old != 0 {
            subclasses().lock().insert(
                child as isize,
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
