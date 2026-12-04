use parking_lot::Mutex;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const SUPPORTED_EXTENSIONS: &[&str] = &["wav", "mp3", "flac", "ogg", "mid", "midi"];

#[derive(Default)]
pub struct DropState {
    pub paths: Mutex<Vec<PathBuf>>,
    pub hovering: AtomicBool,
    pub repaint_ctx: Mutex<Option<nih_plug_egui::egui::Context>>,
}

impl DropState {
    pub fn push_paths(&self, paths: impl IntoIterator<Item = PathBuf>) {
        self.paths.lock().extend(paths);
    }

    pub fn take_paths(&self) -> Vec<PathBuf> {
        std::mem::take(&mut *self.paths.lock())
    }

    pub fn set_hovering(&self, hovering: bool) {
        self.hovering.store(hovering, Ordering::Release);
    }

    pub fn is_hovering(&self) -> bool {
        self.hovering.load(Ordering::Acquire)
    }

    pub fn set_ctx(&self, ctx: nih_plug_egui::egui::Context) {
        *self.repaint_ctx.lock() = Some(ctx);
    }

    pub fn request_repaint(&self) {
        let ctx = self.repaint_ctx.lock().clone();
        if let Some(ctx) = ctx {
            ctx.request_repaint();
        }
    }
}

pub fn is_supported_drop_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            SUPPORTED_EXTENSIONS
                .iter()
                .any(|supported| ext.eq_ignore_ascii_case(supported))
        })
}

/// Teardown handle for the platform file-drop hooks; keep it alive while the editor lives.
pub struct DropGuard {
    #[cfg(target_os = "windows")]
    hwnds: Vec<isize>,
    #[cfg(target_os = "macos")]
    ns_view_key: usize,
}

#[cfg(target_os = "windows")]
impl Drop for DropGuard {
    fn drop(&mut self) {
        win_drop::release(&self.hwnds);
    }
}

#[cfg(target_os = "macos")]
impl Drop for DropGuard {
    fn drop(&mut self) {
        mac_drop::release(self.ns_view_key);
    }
}

#[cfg(target_os = "windows")]
pub mod win_drop {
    use super::{is_supported_drop_path, DropGuard, DropState};
    use parking_lot::Mutex;
    use std::collections::HashMap;
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use std::path::PathBuf;
    use std::ptr;
    use std::sync::{Arc, OnceLock};

    type Hwnd = *mut core::ffi::c_void;
    type Hdrop = *mut core::ffi::c_void;
    type WndProc = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;

    const WM_NCDESTROY: u32 = 0x0082;
    const WM_SETFOCUS: u32 = 0x0007;
    const WM_LBUTTONDOWN: u32 = 0x0201;
    const WM_RBUTTONDOWN: u32 = 0x0204;
    const WM_MBUTTONDOWN: u32 = 0x0207;
    const WM_DROPFILES: u32 = 0x0233;
    const WM_COPYGLOBALDATA: u32 = 0x0049;
    const WM_COPYDATA: u32 = 0x004A;
    const WM_APP_FINALIZE_DROP: u32 = 0x8000 + 0x4E;
    const DROP_FILTER_MESSAGES: [u32; 3] = [WM_DROPFILES, WM_COPYDATA, WM_COPYGLOBALDATA];
    const MSGFLT_ALLOW: u32 = 1;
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
        fn ChangeWindowMessageFilterEx(
            hwnd: Hwnd,
            msg: u32,
            action: u32,
            filter: *mut core::ffi::c_void,
        ) -> i32;
        fn DefWindowProcW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn GetActiveWindow() -> Hwnd;
        fn GetClassNameW(hwnd: Hwnd, buf: *mut u16, max: i32) -> i32;
        fn GetFocus() -> Hwnd;
        fn GetWindow(hwnd: Hwnd, cmd: u32) -> Hwnd;
        fn GetWindowLongPtrW(hwnd: Hwnd, index: i32) -> isize;
        fn PostMessageW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> i32;
        fn SetFocus(hwnd: Hwnd) -> Hwnd;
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
        drop_state: Arc<DropState>,
        focus_target: Option<isize>,
    }

    fn subclasses() -> &'static Mutex<HashMap<isize, Subclass>> {
        static SUBCLASSES: OnceLock<Mutex<HashMap<isize, Subclass>>> = OnceLock::new();
        SUBCLASSES.get_or_init(Mutex::default)
    }

    #[cfg(test)]
    pub(super) fn track_for_test(hwnd: isize) {
        subclasses().lock().insert(
            hwnd,
            Subclass {
                old_proc: DefWindowProcW,
                drop_state: Arc::new(DropState::default()),
                focus_target: None,
            },
        );
    }

    #[cfg(test)]
    pub(super) fn is_tracked(hwnd: isize) -> bool {
        subclasses().lock().contains_key(&hwnd)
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

    /// Lets drops through when Explorer runs at a different integrity level (e.g. elevated app).
    unsafe fn allow_drop_messages(hwnd: Hwnd) {
        for msg in DROP_FILTER_MESSAGES {
            unsafe { ChangeWindowMessageFilterEx(hwnd, msg, MSGFLT_ALLOW, ptr::null_mut()) };
        }
    }

    /// Keyboard focus lands on the baseview child, falling back to this window.
    fn resolved_focus(hwnd: Hwnd, focus_target: Option<isize>) -> Hwnd {
        focus_target.map_or(hwnd, |target| target as Hwnd)
    }

    fn is_click_message(msg: u32) -> bool {
        matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN)
    }

    /// The baseview window is created synchronously by the editor's `spawn`.
    ///
    /// # Safety
    /// `parent` must be a live Win32 window handle.
    pub unsafe fn install(
        parent: Hwnd,
        drop_state: Arc<DropState>,
        is_standalone: bool,
    ) -> DropGuard {
        if parent.is_null() {
            return DropGuard { hwnds: Vec::new() };
        }
        let mut hwnds = Vec::new();
        let parent_is_baseview = class_name(parent).starts_with("Baseview-");
        let child = find_baseview_child(parent);
        let focus_target = (is_standalone && !child.is_null()).then_some(child as isize);

        if is_standalone || parent_is_baseview {
            unsafe {
                allow_drop_messages(parent);
                RevokeDragDrop(parent);
                DragAcceptFiles(parent, 1);
                hwnds.extend(subclass(parent, drop_state.clone(), focus_target));
                // baseview registers its own drop target *after* the build callback this runs
                // in, so defer the revoke until its message loop pumps this message.
                PostMessageW(parent, WM_APP_FINALIZE_DROP, 0, 0);
            }
        } else if child.is_null() {
            nih_plug::nih_log!("Notefy: baseview child window not found; file drops disabled");
            return DropGuard { hwnds };
        }

        if !child.is_null() && child != parent {
            unsafe {
                allow_drop_messages(child);
                RevokeDragDrop(child);
                DragAcceptFiles(child, 1);
                hwnds.extend(subclass(child, drop_state, None));
            }
        }
        DropGuard { hwnds }
    }

    /// Undoes `subclass` for every window this guard installed on.
    pub(super) fn release(hwnds: &[isize]) {
        for &key in hwnds {
            let Some(entry) = subclasses().lock().remove(&key) else {
                continue;
            };
            let hwnd = key as Hwnd;
            let current = unsafe { GetWindowLongPtrW(hwnd, GWLP_WNDPROC) };
            if current == wnd_proc as *const () as usize as isize {
                unsafe {
                    SetWindowLongPtrW(
                        hwnd,
                        GWLP_WNDPROC,
                        entry.old_proc as *const () as usize as isize,
                    );
                }
            }
        }
    }

    unsafe fn subclass(
        hwnd: Hwnd,
        drop_state: Arc<DropState>,
        focus_target: Option<isize>,
    ) -> Option<isize> {
        let key = hwnd as isize;
        if subclasses().lock().contains_key(&key) {
            return None;
        }
        let old = unsafe {
            SetWindowLongPtrW(hwnd, GWLP_WNDPROC, wnd_proc as *const () as usize as isize)
        };
        if old == 0 {
            return None;
        }
        subclasses().lock().insert(
            key,
            Subclass {
                old_proc: unsafe { std::mem::transmute::<isize, WndProc>(old) },
                drop_state,
                focus_target,
            },
        );
        Some(key)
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
            .map(|entry| (entry.old_proc, entry.drop_state.clone(), entry.focus_target));
        let Some((old_proc, drop_state, focus_target)) = entry else {
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        };
        let target = resolved_focus(hwnd, focus_target);

        if msg == WM_APP_FINALIZE_DROP {
            // Runs once baseview has registered its own OLE drop target on this window.
            unsafe {
                RevokeDragDrop(hwnd);
                DragAcceptFiles(hwnd, 1);
                allow_drop_messages(hwnd);
                if let Some(target) = focus_target {
                    if GetActiveWindow() == hwnd {
                        SetFocus(target as Hwnd);
                    }
                }
            }
            return 0;
        }

        if msg == WM_SETFOCUS {
            if let Some(target) = focus_target {
                // Window activation focuses the parent; hand it to the egui child.
                unsafe { SetFocus(target as Hwnd) };
            }
        } else if is_click_message(msg) && unsafe { GetFocus() } != target {
            unsafe { SetFocus(target) };
        }

        if msg == WM_DROPFILES {
            unsafe { SetFocus(target) };
            let hdrop = wparam as Hdrop;
            let count = unsafe { DragQueryFileW(hdrop, u32::MAX, ptr::null_mut(), 0) };
            let mut paths = Vec::with_capacity(1);
            for index in 0..count {
                let len = unsafe { DragQueryFileW(hdrop, index, ptr::null_mut(), 0) } as usize;
                let mut buf = vec![0u16; len + 1];
                let written =
                    unsafe { DragQueryFileW(hdrop, index, buf.as_mut_ptr(), buf.len() as u32) }
                        as usize;
                if written > 0 {
                    buf.truncate(written.min(len));
                    let path = PathBuf::from(OsString::from_wide(&buf));
                    if is_supported_drop_path(&path) {
                        paths.push(path);
                        break;
                    }
                }
            }
            unsafe { DragFinish(hdrop) };
            drop_state.push_paths(paths);
            drop_state.set_hovering(false);
            drop_state.request_repaint();
            return 0;
        }

        if msg == WM_NCDESTROY {
            subclasses().lock().remove(&(hwnd as isize));
        }
        unsafe { CallWindowProcW(old_proc, hwnd, msg, wparam, lparam) }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn finalize_message_stays_in_private_wm_app_range() {
            assert!((0x8000..=0xBFFF).contains(&WM_APP_FINALIZE_DROP));
            assert_ne!(WM_APP_FINALIZE_DROP, WM_DROPFILES);
        }

        #[test]
        fn drop_filter_covers_shell_messages() {
            assert_eq!(
                DROP_FILTER_MESSAGES,
                [WM_DROPFILES, WM_COPYDATA, WM_COPYGLOBALDATA]
            );
            assert_eq!(MSGFLT_ALLOW, 1);
        }

        #[test]
        fn focus_resolves_to_child_or_self() {
            let hwnd = 0x1234 as Hwnd;
            assert_eq!(resolved_focus(hwnd, None), hwnd);
            assert_eq!(resolved_focus(hwnd, Some(0x5678)), 0x5678 as Hwnd);
        }

        #[test]
        fn click_messages_are_the_three_mouse_buttons() {
            for msg in [WM_LBUTTONDOWN, WM_RBUTTONDOWN, WM_MBUTTONDOWN] {
                assert!(is_click_message(msg));
            }
            for msg in [WM_SETFOCUS, WM_DROPFILES, WM_APP_FINALIZE_DROP] {
                assert!(!is_click_message(msg));
            }
        }
    }
}

#[cfg(target_os = "macos")]
pub mod mac_drop {
    use super::{is_supported_drop_path, DropGuard, DropState};
    use parking_lot::Mutex;
    use std::collections::HashMap;
    use std::ffi::{c_char, c_void, CStr};
    use std::path::PathBuf;
    use std::sync::{Arc, OnceLock};

    type Id = *mut c_void;
    type Class = *mut c_void;
    type Sel = *mut c_void;
    type Imp = *const c_void;
    type DraggingEntered = unsafe extern "C" fn(Id, Sel, Id) -> usize;
    type DraggingExited = unsafe extern "C" fn(Id, Sel, Id);
    type PerformDragOperation = unsafe extern "C" fn(Id, Sel, Id) -> i8;

    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> Class;
        fn objc_msgSend();
        fn object_getClass(object: Id) -> Class;
        fn sel_registerName(name: *const c_char) -> Sel;
        fn class_getInstanceMethod(class: Class, selector: Sel) -> Id;
        fn method_getImplementation(method: Id) -> Imp;
        fn class_addMethod(
            class: Class,
            selector: Sel,
            implementation: Imp,
            types: *const c_char,
        ) -> bool;
        fn method_setImplementation(method: Id, implementation: Imp) -> Imp;
    }

    #[link(name = "AppKit", kind = "framework")]
    extern "C" {
        static NSPasteboardTypeFileURL: Id;
    }

    #[derive(Default)]
    struct Originals {
        entered: HashMap<usize, Option<Imp>>,
        exited: HashMap<usize, Option<Imp>>,
        perform: HashMap<usize, Option<Imp>>,
    }

    // Method IMPs are immutable code addresses; the map is only reached under its mutex.
    unsafe impl Send for Originals {}

    fn states() -> &'static Mutex<HashMap<usize, Arc<DropState>>> {
        static STATES: OnceLock<Mutex<HashMap<usize, Arc<DropState>>>> = OnceLock::new();
        STATES.get_or_init(Mutex::default)
    }

    fn originals() -> &'static Mutex<Originals> {
        static ORIGINALS: OnceLock<Mutex<Originals>> = OnceLock::new();
        ORIGINALS.get_or_init(Mutex::default)
    }

    fn selector(name: &'static CStr) -> Sel {
        unsafe { sel_registerName(name.as_ptr()) }
    }

    unsafe fn send0(object: Id, selector: Sel) -> Id {
        let send: unsafe extern "C" fn(Id, Sel) -> Id =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        unsafe { send(object, selector) }
    }

    unsafe fn send1(object: Id, selector: Sel, arg: Id) -> Id {
        let send: unsafe extern "C" fn(Id, Sel, Id) -> Id =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        unsafe { send(object, selector, arg) }
    }

    unsafe fn install_method(
        class: Class,
        selector: Sel,
        implementation: Imp,
        encoding: &'static CStr,
    ) -> Option<Imp> {
        let method = unsafe { class_getInstanceMethod(class, selector) };
        let inherited = if method.is_null() {
            None
        } else {
            Some(unsafe { method_getImplementation(method) })
        };
        if unsafe { class_addMethod(class, selector, implementation, encoding.as_ptr()) } {
            inherited
        } else if method.is_null() {
            None
        } else {
            let current = unsafe { method_getImplementation(method) };
            if current == implementation {
                None
            } else {
                Some(unsafe { method_setImplementation(method, implementation) })
            }
        }
        .filter(|imp| !imp.is_null())
    }

    /// # Safety
    /// `ns_view` must be a live AppKit `NSView` object.
    pub unsafe fn install(
        ns_view: *mut c_void,
        drop_state: Arc<DropState>,
        is_standalone: bool,
    ) -> DropGuard {
        if !is_standalone || ns_view.is_null() {
            return DropGuard { ns_view_key: 0 };
        }
        let class = unsafe { object_getClass(ns_view) };
        if class.is_null() {
            return DropGuard { ns_view_key: 0 };
        }
        let class_key = class as usize;
        let enter = selector(c"draggingEntered:");
        let exit = selector(c"draggingExited:");
        let perform = selector(c"performDragOperation:");

        {
            let mut originals = originals().lock();
            if !originals.entered.contains_key(&class_key) {
                let entered = unsafe {
                    install_method(class, enter, dragging_entered as *const () as Imp, c"Q@:@")
                };
                let exited = unsafe {
                    install_method(class, exit, dragging_exited as *const () as Imp, c"v@:@")
                };
                let performed = unsafe {
                    install_method(
                        class,
                        perform,
                        perform_drag_operation as *const () as Imp,
                        c"c@:@",
                    )
                };
                originals.entered.insert(class_key, entered);
                originals.exited.insert(class_key, exited);
                originals.perform.insert(class_key, performed);
            }
        }
        states().lock().insert(ns_view as usize, drop_state);

        // NSArray/NSString return autoreleased objects; AppKit retains registered types.
        unsafe {
            let ns_array = objc_getClass(c"NSArray".as_ptr());
            let types = {
                let array_with_object: unsafe extern "C" fn(Id, Sel, Id) -> Id =
                    std::mem::transmute(objc_msgSend as *const ());
                array_with_object(
                    ns_array,
                    selector(c"arrayWithObject:"),
                    NSPasteboardTypeFileURL,
                )
            };
            let register: unsafe extern "C" fn(Id, Sel, Id) =
                std::mem::transmute(objc_msgSend as *const ());
            register(ns_view, selector(c"registerForDraggedTypes:"), types);
        }
        DropGuard {
            ns_view_key: ns_view as usize,
        }
    }

    /// Removes `ns_view`'s drop state when the editor closes.
    pub(super) fn release(ns_view_key: usize) {
        states().lock().remove(&ns_view_key);
    }

    #[cfg(test)]
    pub(super) fn insert_state_for_test(ns_view_key: usize, state: Arc<DropState>) {
        states().lock().insert(ns_view_key, state);
    }

    #[cfg(test)]
    pub(super) fn is_tracked(ns_view_key: usize) -> bool {
        states().lock().contains_key(&ns_view_key)
    }

    unsafe extern "C" fn dragging_entered(view: Id, sel: Sel, sender: Id) -> usize {
        let state = states().lock().get(&(view as usize)).cloned();
        if let Some(state) = state {
            let pasteboard = unsafe { send0(sender, selector(c"draggingPasteboard")) };
            let types = unsafe {
                let array_class = objc_getClass(c"NSArray".as_ptr());
                let array_with_object: unsafe extern "C" fn(Id, Sel, Id) -> Id =
                    std::mem::transmute(objc_msgSend as *const ());
                array_with_object(
                    array_class,
                    selector(c"arrayWithObject:"),
                    NSPasteboardTypeFileURL,
                )
            };
            let available =
                unsafe { send1(pasteboard, selector(c"availableTypeFromArray:"), types) };
            if !available.is_null() {
                state.set_hovering(true);
                state.request_repaint();
                return 1;
            }
            state.set_hovering(false);
            state.request_repaint();
            return 0;
        }
        unsafe { call_original_entered(view, sel, sender) }
    }

    unsafe extern "C" fn dragging_exited(view: Id, sel: Sel, sender: Id) {
        if let Some(state) = states().lock().get(&(view as usize)).cloned() {
            state.set_hovering(false);
            state.request_repaint();
        } else {
            unsafe { call_original_exited(view, sel, sender) };
        }
    }

    unsafe extern "C" fn perform_drag_operation(view: Id, sel: Sel, sender: Id) -> i8 {
        let Some(state) = states().lock().get(&(view as usize)).cloned() else {
            return unsafe { call_original_perform(view, sel, sender) };
        };
        let pasteboard = unsafe { send0(sender, selector(c"draggingPasteboard")) };
        let url_string = unsafe {
            send1(
                pasteboard,
                selector(c"stringForType:"),
                NSPasteboardTypeFileURL,
            )
        };
        if !url_string.is_null() {
            let ns_url = unsafe { objc_getClass(c"NSURL".as_ptr()) };
            let url = unsafe { send1(ns_url, selector(c"URLWithString:"), url_string) };
            let path = unsafe { send0(url, selector(c"path")) };
            if !path.is_null() {
                let utf8 = unsafe { send0(path, selector(c"UTF8String")) } as *const c_char;
                if !utf8.is_null() {
                    let path = PathBuf::from(
                        unsafe { CStr::from_ptr(utf8) }
                            .to_string_lossy()
                            .into_owned(),
                    );
                    if is_supported_drop_path(&path) {
                        state.push_paths([path]);
                    }
                }
            }
        }
        state.set_hovering(false);
        state.request_repaint();
        1
    }

    unsafe fn call_original_entered(view: Id, sel: Sel, sender: Id) -> usize {
        let class = unsafe { object_getClass(view) } as usize;
        let imp = originals().lock().entered.get(&class).copied().flatten();
        imp.map_or(0, |imp| unsafe {
            std::mem::transmute::<Imp, DraggingEntered>(imp)(view, sel, sender)
        })
    }

    unsafe fn call_original_exited(view: Id, sel: Sel, sender: Id) {
        let class = unsafe { object_getClass(view) } as usize;
        let imp = originals().lock().exited.get(&class).copied().flatten();
        if let Some(imp) = imp {
            unsafe { std::mem::transmute::<Imp, DraggingExited>(imp)(view, sel, sender) };
        }
    }

    unsafe fn call_original_perform(view: Id, sel: Sel, sender: Id) -> i8 {
        let class = unsafe { object_getClass(view) } as usize;
        let imp = originals().lock().perform.get(&class).copied().flatten();
        imp.map_or(0, |imp| unsafe {
            std::mem::transmute::<Imp, PerformDragOperation>(imp)(view, sel, sender)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drop_state_queues_and_drains_paths() {
        let state = DropState::default();
        state.push_paths([PathBuf::from("first.wav"), PathBuf::from("second.mid")]);

        assert_eq!(
            state.take_paths(),
            [PathBuf::from("first.wav"), PathBuf::from("second.mid")]
        );
        assert!(state.take_paths().is_empty());
    }

    #[test]
    fn drop_state_hover_flag_toggles() {
        let state = DropState::default();

        assert!(!state.is_hovering());
        state.set_hovering(true);
        assert!(state.is_hovering());
        state.set_hovering(false);
        assert!(!state.is_hovering());
    }

    #[test]
    fn drop_state_ignores_unsupported_extensions_helper() {
        for path in [
            "audio.wav",
            "audio.MP3",
            "audio.flac",
            "audio.ogg",
            "notes.mid",
            "notes.MIDI",
        ] {
            assert!(is_supported_drop_path(Path::new(path)), "{path}");
        }
        for path in ["image.png", "notes.txt", "no-extension"] {
            assert!(!is_supported_drop_path(Path::new(path)), "{path}");
        }
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn win_drop_null_parent_is_noop() {
        let state = std::sync::Arc::new(DropState::default());
        let guard = unsafe { win_drop::install(std::ptr::null_mut(), state.clone(), true) };
        assert!(!win_drop::is_tracked(0));
        drop(guard);
        assert_eq!(std::sync::Arc::strong_count(&state), 1);
    }

    #[test]
    fn drop_guard_is_send_and_cleans_up() {
        fn assert_send<T: Send>() {}
        assert_send::<DropGuard>();

        #[cfg(target_os = "windows")]
        {
            win_drop::track_for_test(7);
            assert!(win_drop::is_tracked(7));
            drop(DropGuard { hwnds: vec![7] });
            assert!(!win_drop::is_tracked(7));
        }

        #[cfg(target_os = "macos")]
        {
            let state = std::sync::Arc::new(DropState::default());
            mac_drop::insert_state_for_test(7, state.clone());
            assert!(mac_drop::is_tracked(7));
            drop(DropGuard { ns_view_key: 7 });
            assert!(!mac_drop::is_tracked(7));
            assert_eq!(std::sync::Arc::strong_count(&state), 1);
        }
    }
}
