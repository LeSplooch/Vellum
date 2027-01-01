//! Generic iOS / iPadOS FFI bridge declarations and safe wrappers matching `platform/ios/VellumIosBridge.m`.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use crate::ColorScheme;
use crate::mobile::{Insets, set_keyboard_inset_bottom, set_safe_area_insets};

/// Inbound events delivered from `VellumIosBridge.m` to the Rust application loop.
#[derive(Debug, Clone, PartialEq)]
pub enum IosInboundEvent {
    /// Hidden `UITextField` text or cursor changed.
    SoftInputText {
        text: String,
        cursor_utf16: usize,
    },
    /// Return/Send/Done/Search key pressed on the iOS keyboard.
    SoftInputSubmit,
    /// One or more files picked via `UIDocumentPickerViewController`.
    FilesPicked(Vec<PathBuf>),
    /// Directory picked via `UIDocumentPickerViewController` (`None` if cancelled).
    FolderPicked(Option<PathBuf>),
    /// Safe-area and keyboard bottom insets updated.
    InsetsChanged {
        safe_area: Insets,
        keyboard_bottom: f32,
    },
    /// `UITraitCollection.userInterfaceStyle` or darker system colors changed.
    ColorSchemeChanged(ColorScheme),
}

type WakeFn = Arc<dyn Fn() + Send + Sync>;

#[derive(Default)]
struct IosState {
    wake: Option<WakeFn>,
    inbox: Vec<IosInboundEvent>,
}

fn ios_state() -> &'static Mutex<IosState> {
    static STATE: OnceLock<Mutex<IosState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(IosState::default()))
}

const MAX_INBOX_EVENTS: usize = 512;

/// Registers a wake callback invoked whenever `VellumIosBridge.m` pushes an inbound event.
pub fn set_wake_callback(wake: Option<WakeFn>) {
    if let Ok(mut guard) = ios_state().lock() {
        guard.wake = wake;
    }
}

/// Pushes an inbound iOS event into the queue and wakes the event loop if registered.
pub fn push_event(event: IosInboundEvent) {
    let wake = if let Ok(mut guard) = ios_state().lock() {
        if guard.inbox.len() >= MAX_INBOX_EVENTS {
            guard.inbox.remove(0);
        }
        guard.inbox.push(event);
        guard.wake.clone()
    } else {
        None
    };
    if let Some(w) = wake {
        w();
    }
}

/// Drains all queued [`IosInboundEvent`] items in FIFO order.
pub fn drain_events() -> Vec<IosInboundEvent> {
    ios_state()
        .lock()
        .ok()
        .map(|mut g| std::mem::take(&mut g.inbox))
        .unwrap_or_default()
}

/// Converts a numeric color-scheme code from `VellumIosBridge.m` (`0 = Dark, 1 = Light, 2 = HighContrast`).
pub const fn color_scheme_from_code(code: i32) -> ColorScheme {
    match code {
        1 => ColorScheme::Light,
        2 => ColorScheme::HighContrast,
        _ => ColorScheme::Dark,
    }
}

/// Updates shared atomic insets and queues an [`IosInboundEvent::InsetsChanged`] notification.
pub fn on_insets_changed(top: f32, right: f32, bottom: f32, left: f32, keyboard_bottom: f32) {
    let safe_area = Insets::new(top, right, bottom, left);
    set_safe_area_insets(safe_area);
    set_keyboard_inset_bottom(keyboard_bottom);
    push_event(IosInboundEvent::InsetsChanged {
        safe_area,
        keyboard_bottom: keyboard_bottom.max(0.0),
    });
}

/// Queues an [`IosInboundEvent::SoftInputText`] event.
pub fn on_text_changed(text: String, cursor_utf16: usize) {
    push_event(IosInboundEvent::SoftInputText { text, cursor_utf16 });
}

/// Queues an [`IosInboundEvent::SoftInputSubmit`] event.
pub fn on_text_submitted() {
    push_event(IosInboundEvent::SoftInputSubmit);
}

/// Queues an [`IosInboundEvent::FilesPicked`] event and completes any pending dialog callback.
pub fn on_files_picked(paths: Vec<PathBuf>) {
    #[cfg(all(feature = "dialogs", feature = "ios", target_os = "ios"))]
    ffi::complete_pending_files(paths.clone());
    push_event(IosInboundEvent::FilesPicked(paths));
}

/// Queues an [`IosInboundEvent::FolderPicked`] event and completes any pending folder callback.
pub fn on_folder_picked(folder: Option<PathBuf>) {
    #[cfg(all(feature = "dialogs", feature = "ios", target_os = "ios"))]
    ffi::complete_pending_folder(folder.clone());
    push_event(IosInboundEvent::FolderPicked(folder));
}

/// Queues an [`IosInboundEvent::ColorSchemeChanged`] event.
pub fn on_color_scheme_changed(code: i32) {
    push_event(IosInboundEvent::ColorSchemeChanged(
        color_scheme_from_code(code),
    ));
}

#[cfg(all(feature = "ios", target_os = "ios"))]
mod ffi {
    use super::*;
    use crate::PlatformError;
    #[cfg(feature = "clipboard")]
    use crate::clipboard::ClipboardImage;
    #[cfg(feature = "dialogs")]
    use crate::dialogs::FileFilter;
    use crate::mobile::{HapticKind, SoftInputMode};
    #[cfg(feature = "notifications")]
    use crate::notifications::NotificationRequest;
    use crate::prefs::{DeviceFormFactor, set_device_form_factor};
    use objc2_foundation::NSString;
    use objc2_ui_kit::UIPasteboard;
    use std::ffi::{CStr, CString, c_char, c_void};

    unsafe extern "C" {
        fn vellum_ios_attach_window(ui_view: *mut c_void, ui_vc: *mut c_void);
        fn vellum_ios_haptic(kind: i32);
        fn vellum_ios_show_soft_keyboard(mode: i32);
        fn vellum_ios_sync_soft_keyboard_state(text: *const c_char, cursor_utf16: i32, mode: i32);
        fn vellum_ios_hide_soft_keyboard();
        fn vellum_ios_clipboard_get_image_png(out_len: *mut usize) -> *mut u8;
        fn vellum_ios_clipboard_set_image_png(data: *const u8, len: usize) -> u8;
        fn vellum_ios_pick_document(
            cache_dir: *const c_char,
            extensions_csv: *const c_char,
            allow_multiple: u8,
        );
        fn vellum_ios_pick_folder();
        fn vellum_ios_send_notification(
            id: *const c_char,
            tag: *const c_char,
            title: *const c_char,
            body: *const c_char,
            silent: u8,
        );
        fn vellum_ios_clear_notifications(tag: *const c_char);
        fn vellum_ios_is_reduced_motion() -> u8;
        fn vellum_ios_color_scheme() -> i32;
        fn vellum_ios_open_url(url: *const c_char) -> u8;
        fn vellum_ios_local_timezone() -> *mut c_char;
        fn vellum_ios_device_label() -> *mut c_char;
        fn vellum_ios_is_tablet() -> u8;
        fn vellum_ios_free_string(ptr: *mut c_char);
        fn vellum_ios_free_bytes(ptr: *mut u8);
    }

    #[cfg(feature = "dialogs")]
    type SingleFileCb = Box<dyn FnOnce(Result<Option<PathBuf>, PlatformError>) + Send + 'static>;
    #[cfg(feature = "dialogs")]
    type MultiFileCb = Box<dyn FnOnce(Result<Vec<PathBuf>, PlatformError>) + Send + 'static>;

    #[cfg(feature = "dialogs")]
    #[derive(Default)]
    struct PendingDialogs {
        pick_file: Option<SingleFileCb>,
        pick_files: Option<MultiFileCb>,
        pick_folder: Option<SingleFileCb>,
    }

    #[cfg(feature = "dialogs")]
    fn pending_dialogs() -> &'static Mutex<PendingDialogs> {
        static PENDING: OnceLock<Mutex<PendingDialogs>> = OnceLock::new();
        PENDING.get_or_init(|| Mutex::new(PendingDialogs::default()))
    }

    #[cfg(feature = "dialogs")]
    pub(super) fn complete_pending_files(paths: Vec<PathBuf>) {
        let (single, multi) = if let Ok(mut guard) = pending_dialogs().lock() {
            (guard.pick_file.take(), guard.pick_files.take())
        } else {
            (None, None)
        };
        if let Some(cb) = single {
            cb(Ok(paths.first().cloned()));
        }
        if let Some(cb) = multi {
            cb(Ok(paths));
        }
    }

    #[cfg(feature = "dialogs")]
    pub(super) fn complete_pending_folder(folder: Option<PathBuf>) {
        if let Ok(mut guard) = pending_dialogs().lock()
            && let Some(cb) = guard.pick_folder.take()
        {
            cb(Ok(folder));
        }
    }

    fn take_owned_cstr(ptr: *mut c_char) -> Option<String> {
        if ptr.is_null() {
            return None;
        }
        // SAFETY: `ptr` was allocated via `strdup` in `VellumIosBridge.m` and freed immediately below.
        let s = unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned();
        unsafe { vellum_ios_free_string(ptr) };
        (!s.is_empty()).then_some(s)
    }

    fn borrowed_cstr(ptr: *const c_char) -> String {
        if ptr.is_null() {
            return String::new();
        }
        // SAFETY: `VellumIosBridge.m` passes valid NUL-terminated UTF-8 strings for the call duration.
        unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned()
    }

    /// Attaches `VellumIosBridge.m` observers and hidden `UITextField` to the host `UIView`/`UIViewController`.
    ///
    /// # Safety
    /// `ui_view` and `ui_vc` must be valid live Objective-C `UIView` and `UIViewController` pointers
    /// (or null for `ui_vc`), invoked on the iOS main thread.
    pub unsafe fn attach_window(ui_view: *mut c_void, ui_vc: *mut c_void) {
        unsafe { vellum_ios_attach_window(ui_view, ui_vc) };
        let form = if is_tablet() {
            DeviceFormFactor::Tablet
        } else {
            DeviceFormFactor::Phone
        };
        set_device_form_factor(form);
    }

    pub fn perform_haptic(kind: HapticKind) {
        // SAFETY: Dispatches UIKit feedback generators on the main queue.
        unsafe { vellum_ios_haptic(kind as i32) };
    }

    pub fn show_soft_keyboard(mode: SoftInputMode) {
        // SAFETY: Focuses the hidden `UITextField` on the main queue.
        unsafe { vellum_ios_show_soft_keyboard(mode as i32) };
    }

    pub fn sync_soft_keyboard_state(text: &str, cursor_utf16: usize, mode: SoftInputMode) {
        let Ok(c_text) = CString::new(text) else {
            return;
        };
        let cursor = cursor_utf16.min(i32::MAX as usize) as i32;
        // SAFETY: Copies UTF-8 text into `NSString` before main-queue dispatch.
        unsafe { vellum_ios_sync_soft_keyboard_state(c_text.as_ptr(), cursor, mode as i32) };
    }

    pub fn hide_soft_keyboard() {
        // SAFETY: Resigns first responder on the main queue.
        unsafe { vellum_ios_hide_soft_keyboard() };
    }

    pub fn is_reduced_motion() -> bool {
        // SAFETY: Calls `UIAccessibilityIsReduceMotionEnabled()`.
        unsafe { vellum_ios_is_reduced_motion() != 0 }
    }

    pub fn system_color_scheme() -> ColorScheme {
        // SAFETY: Reads active window trait collection / accessibility contrast flag.
        color_scheme_from_code(unsafe { vellum_ios_color_scheme() })
    }

    pub fn local_iana_timezone() -> Option<String> {
        // SAFETY: Returns `strdup`'d `NSTimeZone.localTimeZone.name` freed by `take_owned_cstr`.
        take_owned_cstr(unsafe { vellum_ios_local_timezone() })
    }

    pub fn device_label() -> Option<String> {
        // SAFETY: Returns `strdup`'d device model label freed by `take_owned_cstr`.
        take_owned_cstr(unsafe { vellum_ios_device_label() })
    }

    pub fn is_tablet() -> bool {
        // SAFETY: Queries `UIDevice.currentDevice.userInterfaceIdiom`.
        unsafe { vellum_ios_is_tablet() != 0 }
    }

    pub fn open_url(url: &str) -> Result<(), PlatformError> {
        let c_url = CString::new(url)
            .map_err(|_| PlatformError::InvalidInput("URL contains interior NUL byte".into()))?;
        // SAFETY: Copies URL into `NSString` and calls `UIApplication.openURL:options:completionHandler:`.
        let ok = unsafe { vellum_ios_open_url(c_url.as_ptr()) != 0 };
        if ok {
            Ok(())
        } else {
            Err(PlatformError::Backend("iOS openURL rejected URL".into()))
        }
    }

    #[cfg(feature = "clipboard")]
    pub fn get_clipboard_text() -> Option<String> {
        // SAFETY: `UIPasteboard.generalPasteboard` returns the shared system pasteboard.
        let pb = unsafe { UIPasteboard::generalPasteboard() };
        let ns = unsafe { pb.string() }?;
        let text = ns.to_string();
        (!text.is_empty()).then_some(text)
    }

    #[cfg(feature = "clipboard")]
    pub fn set_clipboard_text(text: &str) -> Result<(), PlatformError> {
        // SAFETY: `UIPasteboard.generalPasteboard` accepts an `NSString`.
        let pb = unsafe { UIPasteboard::generalPasteboard() };
        let ns = NSString::from_str(text);
        unsafe { pb.setString(Some(&ns)) };
        Ok(())
    }

    #[cfg(feature = "clipboard")]
    pub fn get_clipboard_image() -> Option<ClipboardImage> {
        let mut len: usize = 0;
        // SAFETY: Returns `malloc`'d PNG buffer of `len` bytes freed via `vellum_ios_free_bytes`.
        let ptr = unsafe { vellum_ios_clipboard_get_image_png(&mut len) };
        if ptr.is_null() || len == 0 {
            if !ptr.is_null() {
                unsafe { vellum_ios_free_bytes(ptr) };
            }
            return None;
        }
        let png = unsafe { std::slice::from_raw_parts(ptr, len) }.to_vec();
        unsafe { vellum_ios_free_bytes(ptr) };
        ClipboardImage::from_png(&png).ok()
    }

    #[cfg(feature = "clipboard")]
    pub fn set_clipboard_image(image: &ClipboardImage) -> Result<(), PlatformError> {
        let png = image.to_png()?;
        // SAFETY: Valid slice pointer and byte length passed synchronously to `UIPasteboard`.
        let ok = unsafe { vellum_ios_clipboard_set_image_png(png.as_ptr(), png.len()) != 0 };
        if ok {
            Ok(())
        } else {
            Err(PlatformError::Backend(
                "iOS UIPasteboard image write failed".into(),
            ))
        }
    }

    #[cfg(feature = "dialogs")]
    fn filters_to_ext_csv(filters: &[FileFilter]) -> String {
        let mut exts = Vec::new();
        for f in filters {
            for ext in &f.extensions {
                let clean = ext.trim().trim_start_matches('.').to_ascii_lowercase();
                if !clean.is_empty() {
                    exts.push(clean);
                }
            }
        }
        exts.join(",")
    }

    #[cfg(feature = "dialogs")]
    fn stage_cache_dir() -> PathBuf {
        let base = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let dir = base.join("Library").join("Caches").join("vellum-picks");
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    #[cfg(feature = "dialogs")]
    pub fn pick_file_async<F>(filters: &[FileFilter], on_done: F)
    where
        F: FnOnce(Result<Option<PathBuf>, PlatformError>) + Send + 'static,
    {
        if let Ok(mut guard) = pending_dialogs().lock() {
            guard.pick_file = Some(Box::new(on_done));
        }
        let cache = stage_cache_dir();
        let csv = filters_to_ext_csv(filters);
        let (Ok(c_dir), Ok(c_ext)) = (
            CString::new(cache.to_string_lossy().as_ref()),
            CString::new(csv),
        ) else {
            return;
        };
        // SAFETY: Presents `UIDocumentPickerViewController` on the main thread.
        unsafe { vellum_ios_pick_document(c_dir.as_ptr(), c_ext.as_ptr(), 0) };
    }

    #[cfg(feature = "dialogs")]
    pub fn pick_files_async<F>(filters: &[FileFilter], on_done: F)
    where
        F: FnOnce(Result<Vec<PathBuf>, PlatformError>) + Send + 'static,
    {
        if let Ok(mut guard) = pending_dialogs().lock() {
            guard.pick_files = Some(Box::new(on_done));
        }
        let cache = stage_cache_dir();
        let csv = filters_to_ext_csv(filters);
        let (Ok(c_dir), Ok(c_ext)) = (
            CString::new(cache.to_string_lossy().as_ref()),
            CString::new(csv),
        ) else {
            return;
        };
        // SAFETY: Presents multi-select `UIDocumentPickerViewController` on the main thread.
        unsafe { vellum_ios_pick_document(c_dir.as_ptr(), c_ext.as_ptr(), 1) };
    }

    #[cfg(feature = "dialogs")]
    pub fn pick_folder_async<F>(on_done: F)
    where
        F: FnOnce(Result<Option<PathBuf>, PlatformError>) + Send + 'static,
    {
        if let Ok(mut guard) = pending_dialogs().lock() {
            guard.pick_folder = Some(Box::new(on_done));
        }
        // SAFETY: Presents folder-mode `UIDocumentPickerViewController` on the main thread.
        unsafe { vellum_ios_pick_folder() };
    }

    #[cfg(feature = "notifications")]
    pub fn send_notification(req: &NotificationRequest) -> Result<(), PlatformError> {
        let id = CString::new(req.id.as_deref().unwrap_or(""))
            .map_err(|_| PlatformError::InvalidInput("notification id contains NUL".into()))?;
        let tag = CString::new(req.tag.as_deref().unwrap_or(""))
            .map_err(|_| PlatformError::InvalidInput("notification tag contains NUL".into()))?;
        let title = CString::new(req.title.as_str())
            .map_err(|_| PlatformError::InvalidInput("notification title contains NUL".into()))?;
        let body = CString::new(req.body.as_str())
            .map_err(|_| PlatformError::InvalidInput("notification body contains NUL".into()))?;
        // SAFETY: Copies all C strings to `NSString` and schedules `UNNotificationRequest`.
        unsafe {
            vellum_ios_send_notification(
                id.as_ptr(),
                tag.as_ptr(),
                title.as_ptr(),
                body.as_ptr(),
                u8::from(req.silent),
            );
        }
        Ok(())
    }

    #[cfg(feature = "notifications")]
    pub fn clear_notifications(tag: Option<&str>) -> Result<(), PlatformError> {
        let c_tag = CString::new(tag.unwrap_or(""))
            .map_err(|_| PlatformError::InvalidInput("notification tag contains NUL".into()))?;
        // SAFETY: Clears matching delivered notifications on the main queue.
        unsafe { vellum_ios_clear_notifications(c_tag.as_ptr()) };
        Ok(())
    }

    // ── Exported C callbacks invoked by `platform/ios/VellumIosBridge.m` ──

    #[unsafe(no_mangle)]
    pub extern "C" fn vellum_ios_on_insets_changed(
        top: f32,
        right: f32,
        bottom: f32,
        left: f32,
        keyboard_bottom: f32,
    ) {
        on_insets_changed(top, right, bottom, left, keyboard_bottom);
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn vellum_ios_on_text_changed(text: *const c_char, cursor_utf16: i32) {
        on_text_changed(borrowed_cstr(text), cursor_utf16.max(0) as usize);
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn vellum_ios_on_text_submitted() {
        on_text_submitted();
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn vellum_ios_on_files_picked(paths_newline: *const c_char) {
        let raw = borrowed_cstr(paths_newline);
        let paths = raw
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .collect();
        on_files_picked(paths);
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn vellum_ios_on_folder_picked(path: *const c_char) {
        let raw = borrowed_cstr(path);
        let trimmed = raw.trim();
        on_folder_picked((!trimmed.is_empty()).then(|| PathBuf::from(trimmed)));
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn vellum_ios_on_color_scheme_changed(code: i32) {
        on_color_scheme_changed(code);
    }
}

#[cfg(all(feature = "ios", target_os = "ios"))]
pub use ffi::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ios_inbound_event_queue_and_color_scheme_mapping() {
        let _ = drain_events();
        assert_eq!(color_scheme_from_code(0), ColorScheme::Dark);
        assert_eq!(color_scheme_from_code(1), ColorScheme::Light);
        assert_eq!(color_scheme_from_code(2), ColorScheme::HighContrast);
        assert_eq!(color_scheme_from_code(99), ColorScheme::Dark);

        on_text_changed("vellum".into(), 6);
        on_text_submitted();
        on_files_picked(vec![PathBuf::from("/tmp/doc.pdf")]);
        on_folder_picked(Some(PathBuf::from("/tmp/export")));
        on_color_scheme_changed(2);

        let events = drain_events();
        assert_eq!(events.len(), 5);
        assert_eq!(
            events[0],
            IosInboundEvent::SoftInputText {
                text: "vellum".into(),
                cursor_utf16: 6,
            }
        );
        assert_eq!(events[1], IosInboundEvent::SoftInputSubmit);
        assert_eq!(
            events[2],
            IosInboundEvent::FilesPicked(vec![PathBuf::from("/tmp/doc.pdf")])
        );
        assert_eq!(
            events[3],
            IosInboundEvent::FolderPicked(Some(PathBuf::from("/tmp/export")))
        );
        assert_eq!(
            events[4],
            IosInboundEvent::ColorSchemeChanged(ColorScheme::HighContrast)
        );
        assert!(drain_events().is_empty());
    }
}
