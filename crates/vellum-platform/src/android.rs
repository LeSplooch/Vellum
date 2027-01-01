//! Generic, package-agnostic Android JNI bridge helpers paired with `platform/android/VellumBridge.kt`.
//!
//! No application package name or class name is hardcoded anywhere in this crate. Callers pass an
//! [`AndroidBridgeConfig`] specifying their own bridge class (e.g. `"com.example.myapp.VellumBridge"`
//! or `"com.example.myapp.MainActivity"`), and [`init`] dynamically binds all native callbacks via
//! JNI `RegisterNatives`.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use crate::ColorScheme;
use crate::mobile::{Insets, set_keyboard_inset_bottom, set_safe_area_insets};

/// Configuration describing the Android Kotlin/Java bridge class and application ID.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AndroidBridgeConfig {
    /// Fully qualified Java/Kotlin class name hosting the `VellumBridge` methods and `external fun`
    /// native callbacks (dot or slash separated, e.g. `"com.example.app.VellumBridge"`).
    pub bridge_class: String,
    /// Optional method name on the host `Activity` returning the bridge instance (e.g. `"getVellumBridge"`).
    /// When `None`, bridge methods are invoked directly on the `Activity` instance itself.
    pub activity_bridge_getter: Option<String>,
    /// Logical application identifier used to scope app data/cache subdirectories.
    pub app_id: String,
}

impl AndroidBridgeConfig {
    /// Creates a new configuration targeting `bridge_class` and `app_id`.
    pub fn new(bridge_class: impl Into<String>, app_id: impl Into<String>) -> Self {
        Self {
            bridge_class: bridge_class.into(),
            activity_bridge_getter: None,
            app_id: app_id.into(),
        }
    }

    /// Configures a getter method on the `Activity` returning the `VellumBridge` instance.
    pub fn with_activity_bridge_getter(mut self, getter: impl Into<String>) -> Self {
        self.activity_bridge_getter = Some(getter.into());
        self
    }

    /// Returns the JNI internal slash-separated class path (e.g. `"com/example/app/VellumBridge"`).
    pub fn jni_internal_class_name(&self) -> String {
        self.bridge_class.trim().replace('.', "/")
    }

    /// Returns the JNI object type descriptor (e.g. `"Lcom/example/app/VellumBridge;"`).
    pub fn jni_class_descriptor(&self) -> String {
        format!("L{};", self.jni_internal_class_name())
    }

    /// Computes the standard JNI exported C symbol name for `method_name` on this bridge class.
    pub fn jni_symbol_name(&self, method_name: &str) -> String {
        let mut out = String::from("Java_");
        for ch in self.bridge_class.trim().chars() {
            match ch {
                '.' | '/' => out.push('_'),
                '_' => out.push_str("_1"),
                ';' => out.push_str("_2"),
                '[' => out.push_str("_3"),
                other => out.push(other),
            }
        }
        out.push('_');
        for ch in method_name.chars() {
            match ch {
                '_' => out.push_str("_1"),
                ';' => out.push_str("_2"),
                '[' => out.push_str("_3"),
                other => out.push(other),
            }
        }
        out
    }
}

/// Inbound events delivered from `VellumBridge.kt` to the Rust application loop.
#[derive(Debug, Clone, PartialEq)]
pub enum AndroidInboundEvent {
    /// System back gesture / hardware back button pressed.
    BackPressed,
    /// Soft keyboard text or cursor selection changed.
    SoftInputText {
        text: String,
        cursor_utf16: usize,
        selection_end_utf16: usize,
    },
    /// Soft keyboard IME action key (Send / Done / Search / Go) pressed.
    SoftInputSubmit,
    /// One or more files selected via Storage Access Framework.
    FilesPicked(Vec<PathBuf>),
    /// Directory selected via Storage Access Framework (`None` if cancelled).
    FolderPicked(Option<PathBuf>),
    /// Save destination created via Storage Access Framework (`None` if cancelled).
    FileSaved(Option<PathBuf>),
    /// Safe-area and IME insets changed.
    InsetsChanged {
        safe_area: Insets,
        keyboard_bottom: f32,
    },
    /// OS dark/light/high-contrast mode changed.
    ColorSchemeChanged(ColorScheme),
    /// Host Activity resumed into foreground.
    LifecycleResumed,
    /// Host Activity paused into background.
    LifecyclePaused,
}

type WakeFn = Arc<dyn Fn() + Send + Sync>;

#[derive(Default)]
struct SharedState {
    config: Option<AndroidBridgeConfig>,
    files_dir: Option<PathBuf>,
    cache_dir: Option<PathBuf>,
    wake: Option<WakeFn>,
    inbox: Vec<AndroidInboundEvent>,
}

fn shared_state() -> &'static Mutex<SharedState> {
    static STATE: OnceLock<Mutex<SharedState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(SharedState::default()))
}

const MAX_INBOX_EVENTS: usize = 512;

/// Registers a wake callback invoked whenever an inbound Android event is pushed.
pub fn set_wake_callback(wake: Option<WakeFn>) {
    if let Ok(mut guard) = shared_state().lock() {
        guard.wake = wake;
    }
}

/// Returns the active [`AndroidBridgeConfig`] if configured via [`set_bridge_config`] or [`init`].
pub fn bridge_config() -> Option<AndroidBridgeConfig> {
    shared_state()
        .lock()
        .ok()
        .and_then(|g| g.config.clone())
}

/// Stores the bridge configuration (also called automatically by [`init`] on Android).
pub fn set_bridge_config(config: AndroidBridgeConfig) {
    if let Ok(mut guard) = shared_state().lock() {
        guard.config = Some(config);
    }
}

/// Overrides the Android sandbox `(files_dir, cache_dir)` roots used by [`crate::shell::app_dirs`].
pub fn set_sandbox_dirs(files_dir: PathBuf, cache_dir: PathBuf) {
    if let Ok(mut guard) = shared_state().lock() {
        guard.files_dir = Some(files_dir);
        guard.cache_dir = Some(cache_dir);
    }
}

/// Returns the configured Android sandbox `(files_dir, cache_dir)` roots, falling back to temp dirs.
pub fn sandbox_dirs() -> (PathBuf, PathBuf) {
    let fallback = std::env::temp_dir();
    shared_state()
        .lock()
        .ok()
        .map(|g| {
            let files = g
                .files_dir
                .clone()
                .unwrap_or_else(|| fallback.join("files"));
            let cache = g
                .cache_dir
                .clone()
                .unwrap_or_else(|| fallback.join("cache"));
            (files, cache)
        })
        .unwrap_or_else(|| (fallback.join("files"), fallback.join("cache")))
}

/// Pushes an inbound event into the Android event queue and invokes any registered wake callback.
pub fn push_event(event: AndroidInboundEvent) {
    let wake = if let Ok(mut guard) = shared_state().lock() {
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

/// Drains all queued [`AndroidInboundEvent`] items in FIFO order.
pub fn drain_events() -> Vec<AndroidInboundEvent> {
    shared_state()
        .lock()
        .ok()
        .map(|mut g| std::mem::take(&mut g.inbox))
        .unwrap_or_default()
}

/// Converts a numeric color-scheme code from Kotlin (`0 = Dark, 1 = Light, 2 = HighContrast`).
pub const fn color_scheme_from_code(code: i32) -> ColorScheme {
    match code {
        1 => ColorScheme::Light,
        2 => ColorScheme::HighContrast,
        _ => ColorScheme::Dark,
    }
}

/// Parses a newline-delimited list of picked file paths from Android JNI callbacks.
pub fn parse_picked_paths(raw: &str) -> Vec<PathBuf> {
    raw.lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// Rust entrypoint for Android back button events.
pub fn on_back_pressed() {
    push_event(AndroidInboundEvent::BackPressed);
}

/// Rust entrypoint for Android safe-area and IME inset updates.
pub fn on_insets_changed(top: f32, right: f32, bottom: f32, left: f32, keyboard_bottom: f32) {
    let safe_area = Insets::new(top, right, bottom, left);
    set_safe_area_insets(safe_area);
    set_keyboard_inset_bottom(keyboard_bottom);
    push_event(AndroidInboundEvent::InsetsChanged {
        safe_area,
        keyboard_bottom: keyboard_bottom.max(0.0),
    });
}

/// Rust entrypoint for Android soft keyboard text/selection changes.
pub fn on_text_changed(text: String, cursor_utf16: usize, selection_end_utf16: usize) {
    push_event(AndroidInboundEvent::SoftInputText {
        text,
        cursor_utf16,
        selection_end_utf16,
    });
}

/// Rust entrypoint for Android IME submit actions.
pub fn on_ime_action() {
    push_event(AndroidInboundEvent::SoftInputSubmit);
}

/// Rust entrypoint for Android SAF file picker completion.
pub fn on_files_picked(paths: Vec<PathBuf>) {
    #[cfg(all(feature = "dialogs", feature = "android", target_os = "android"))]
    jni_runtime::complete_pending_files(paths.clone());
    push_event(AndroidInboundEvent::FilesPicked(paths));
}

/// Rust entrypoint for Android SAF folder picker completion.
pub fn on_folder_picked(folder: Option<PathBuf>) {
    #[cfg(all(feature = "dialogs", feature = "android", target_os = "android"))]
    jni_runtime::complete_pending_folder(folder.clone());
    push_event(AndroidInboundEvent::FolderPicked(folder));
}

/// Rust entrypoint for Android SAF save-file completion.
pub fn on_file_saved(file: Option<PathBuf>) {
    #[cfg(all(feature = "dialogs", feature = "android", target_os = "android"))]
    jni_runtime::complete_pending_save(file.clone());
    push_event(AndroidInboundEvent::FileSaved(file));
}

/// Rust entrypoint for Android OS color-scheme changes.
pub fn on_color_scheme_changed(code: i32) {
    push_event(AndroidInboundEvent::ColorSchemeChanged(
        color_scheme_from_code(code),
    ));
}

/// Rust entrypoint for Android Activity foreground/background lifecycle transitions.
pub fn on_lifecycle_changed(resumed: bool) {
    if resumed {
        push_event(AndroidInboundEvent::LifecycleResumed);
    } else {
        push_event(AndroidInboundEvent::LifecyclePaused);
    }
}

#[cfg(all(feature = "android", target_os = "android"))]
mod jni_runtime {
    use super::*;
    use crate::PlatformError;
    #[cfg(feature = "clipboard")]
    use crate::clipboard::ClipboardImage;
    #[cfg(feature = "dialogs")]
    use crate::dialogs::FileFilter;
    use crate::mobile::{HapticKind, SoftInputMode};
    #[cfg(feature = "notifications")]
    use crate::notifications::NotificationRequest;
    use crate::prefs::{classify_smallest_width_dp, set_device_form_factor};
    use jni::objects::{GlobalRef, JClass, JObject, JString, JValue, JValueOwned};
    use jni::sys::{JNIEnv, jboolean, jfloat, jint, jobject, jstring};
    use jni::{JavaVM, NativeMethod};
    use std::ffi::c_void;

    struct JniBridge {
        vm: JavaVM,
        target: GlobalRef,
    }

    static JNI_BRIDGE: OnceLock<Mutex<Option<JniBridge>>> = OnceLock::new();

    fn bridge_slot() -> &'static Mutex<Option<JniBridge>> {
        JNI_BRIDGE.get_or_init(|| Mutex::new(None))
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
        save_file: Option<SingleFileCb>,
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

    #[cfg(feature = "dialogs")]
    pub(super) fn complete_pending_save(file: Option<PathBuf>) {
        if let Ok(mut guard) = pending_dialogs().lock()
            && let Some(cb) = guard.save_file.take()
        {
            cb(Ok(file));
        }
    }

    fn read_jstring(env: *mut JNIEnv, s: jstring) -> String {
        if env.is_null() || s.is_null() {
            return String::new();
        }
        // SAFETY: ART supplies valid JNIEnv and jstring pointers during native callbacks.
        let Ok(mut e) = (unsafe { jni::JNIEnv::from_raw(env) }) else {
            return String::new();
        };
        // SAFETY: `s` is a live JNI local reference for the duration of this call; we release ownership
        // via `into_raw()` so ART frees the local frame normally.
        let js = unsafe { JString::from_raw(s) };
        let out = e.get_string(&js).map(String::from).unwrap_or_default();
        let _ = js.into_raw();
        out
    }

    extern "system" fn jni_on_back_pressed(_env: *mut JNIEnv, _obj: jobject) {
        on_back_pressed();
    }

    extern "system" fn jni_on_insets_changed(
        _env: *mut JNIEnv,
        _obj: jobject,
        top: jfloat,
        right: jfloat,
        bottom: jfloat,
        left: jfloat,
        keyboard_bottom: jfloat,
    ) {
        on_insets_changed(top, right, bottom, left, keyboard_bottom);
    }

    extern "system" fn jni_on_text_changed(
        env: *mut JNIEnv,
        _obj: jobject,
        text: jstring,
        sel_start: jint,
        sel_end: jint,
    ) {
        on_text_changed(
            read_jstring(env, text),
            sel_start.max(0) as usize,
            sel_end.max(0) as usize,
        );
    }

    extern "system" fn jni_on_ime_action(_env: *mut JNIEnv, _obj: jobject) {
        on_ime_action();
    }

    extern "system" fn jni_on_files_picked(env: *mut JNIEnv, _obj: jobject, paths_newline: jstring) {
        let raw = read_jstring(env, paths_newline);
        on_files_picked(parse_picked_paths(&raw));
    }

    extern "system" fn jni_on_folder_picked(env: *mut JNIEnv, _obj: jobject, path: jstring) {
        let raw = read_jstring(env, path);
        let trimmed = raw.trim();
        on_folder_picked((!trimmed.is_empty()).then(|| PathBuf::from(trimmed)));
    }

    extern "system" fn jni_on_file_saved(env: *mut JNIEnv, _obj: jobject, path: jstring) {
        let raw = read_jstring(env, path);
        let trimmed = raw.trim();
        on_file_saved((!trimmed.is_empty()).then(|| PathBuf::from(trimmed)));
    }

    extern "system" fn jni_on_color_scheme_changed(_env: *mut JNIEnv, _obj: jobject, code: jint) {
        on_color_scheme_changed(code);
    }

    extern "system" fn jni_on_lifecycle_changed(
        _env: *mut JNIEnv,
        _obj: jobject,
        resumed: jboolean,
    ) {
        on_lifecycle_changed(resumed != 0);
    }

    /// Initializes the Android JNI bridge from an `android_activity::AndroidApp` and registers
    /// all `VellumBridge` native callbacks dynamically on `config.bridge_class`.
    pub fn init(
        android_app: &android_activity::AndroidApp,
        config: AndroidBridgeConfig,
    ) -> Result<(), PlatformError> {
        let ndk_sw = android_app
            .config()
            .smallest_screen_width_dp()
            .filter(|&sw| sw > 0);
        set_device_form_factor(classify_smallest_width_dp(ndk_sw));

        let vm_ptr = android_app.vm_as_ptr() as *mut jni::sys::JavaVM;
        let act_ptr = android_app.activity_as_ptr() as jobject;
        if vm_ptr.is_null() || act_ptr.is_null() {
            return Err(PlatformError::Backend(
                "AndroidApp returned null JavaVM or Activity pointer".into(),
            ));
        }

        // SAFETY: Pointers come directly from `android_activity::AndroidApp`.
        let vm = unsafe { JavaVM::from_raw(vm_ptr) }
            .map_err(|e| PlatformError::Backend(format!("JavaVM::from_raw failed: {e}")))?;

        let files_dir = android_app
            .internal_data_path()
            .unwrap_or_else(std::env::temp_dir);

        let (target_ref, cache_dir) = {
            let mut env = vm
                .attach_current_thread()
                .map_err(|e| PlatformError::Backend(format!("JNI attach failed: {e}")))?;
            // SAFETY: `act_ptr` is a live Activity global ref owned by `android-activity`.
            let act_obj = unsafe { JObject::from_raw(act_ptr) };

            let target_obj: JObject<'_> = if let Some(getter) = &config.activity_bridge_getter {
                let sig = format!("(){}", config.jni_class_descriptor());
                let val = env
                    .call_method(&act_obj, getter, &sig, &[])
                    .map_err(|e| PlatformError::Backend(format!("bridge getter failed: {e}")))?;
                let obj = val
                    .l()
                    .map_err(|e| PlatformError::Backend(format!("bridge getter non-object: {e}")))?;
                if obj.is_null() {
                    let _ = act_obj.into_raw();
                    return Err(PlatformError::Backend(
                        "activity bridge getter returned null".into(),
                    ));
                }
                obj
            } else {
                // SAFETY: Re-borrowing raw handle cleanly without dropping `android-activity`'s ref.
                unsafe { JObject::from_raw(act_ptr) }
            };

            let target_ref = env
                .new_global_ref(&target_obj)
                .map_err(|e| PlatformError::Backend(format!("new_global_ref failed: {e}")))?;

            let bridge_class: JClass<'_> = env
                .get_object_class(&target_obj)
                .map_err(|e| PlatformError::Backend(format!("get_object_class failed: {e}")))?;

            let methods = [
                NativeMethod {
                    name: "nativeOnBackPressed".into(),
                    sig: "()V".into(),
                    fn_ptr: jni_on_back_pressed as *mut c_void,
                },
                NativeMethod {
                    name: "nativeOnInsetsChanged".into(),
                    sig: "(FFFFF)V".into(),
                    fn_ptr: jni_on_insets_changed as *mut c_void,
                },
                NativeMethod {
                    name: "nativeOnTextChanged".into(),
                    sig: "(Ljava/lang/String;II)V".into(),
                    fn_ptr: jni_on_text_changed as *mut c_void,
                },
                NativeMethod {
                    name: "nativeOnImeAction".into(),
                    sig: "()V".into(),
                    fn_ptr: jni_on_ime_action as *mut c_void,
                },
                NativeMethod {
                    name: "nativeOnFilesPicked".into(),
                    sig: "(Ljava/lang/String;)V".into(),
                    fn_ptr: jni_on_files_picked as *mut c_void,
                },
                NativeMethod {
                    name: "nativeOnFolderPicked".into(),
                    sig: "(Ljava/lang/String;)V".into(),
                    fn_ptr: jni_on_folder_picked as *mut c_void,
                },
                NativeMethod {
                    name: "nativeOnFileSaved".into(),
                    sig: "(Ljava/lang/String;)V".into(),
                    fn_ptr: jni_on_file_saved as *mut c_void,
                },
                NativeMethod {
                    name: "nativeOnColorSchemeChanged".into(),
                    sig: "(I)V".into(),
                    fn_ptr: jni_on_color_scheme_changed as *mut c_void,
                },
                NativeMethod {
                    name: "nativeOnLifecycleChanged".into(),
                    sig: "(Z)V".into(),
                    fn_ptr: jni_on_lifecycle_changed as *mut c_void,
                },
            ];

            if env.register_native_methods(&bridge_class, &methods).is_err()
                && env.exception_check().unwrap_or(false)
            {
                let _ = env.exception_clear();
            }

            let mut cache_dir = files_dir
                .parent()
                .map(|p| p.join("cache"))
                .unwrap_or_else(|| files_dir.join("cache"));

            if let Ok(val) =
                env.call_method(&target_obj, "getCacheDirPath", "()Ljava/lang/String;", &[])
                && !env.exception_check().unwrap_or(false)
                && let Ok(obj) = val.l()
                && !obj.is_null()
            {
                let jstr = JString::from(obj);
                if let Ok(s) = env.get_string(&jstr) {
                    let raw = String::from(s);
                    if !raw.is_empty() {
                        cache_dir = PathBuf::from(raw);
                    }
                }
            } else if env.exception_check().unwrap_or(false) {
                let _ = env.exception_clear();
            }

            if let Ok(val) = env.call_method(&target_obj, "getSmallestScreenWidthDp", "()I", &[])
                && !env.exception_check().unwrap_or(false)
                && let Ok(sw) = val.i()
                && sw > 0
            {
                set_device_form_factor(classify_smallest_width_dp(Some(sw)));
            } else if env.exception_check().unwrap_or(false) {
                let _ = env.exception_clear();
            }

            if config.activity_bridge_getter.is_none() {
                let _ = target_obj.into_raw();
            }
            let _ = act_obj.into_raw();
            (target_ref, cache_dir)
        };

        set_bridge_config(config);
        set_sandbox_dirs(files_dir, cache_dir);

        if let Ok(mut guard) = bridge_slot().lock() {
            *guard = Some(JniBridge {
                vm,
                target: target_ref,
            });
        }
        Ok(())
    }

    /// Executes `f` with an attached JNI environment and the registered bridge object.
    pub fn with_bridge<R>(
        f: impl FnOnce(&mut jni::AttachGuard<'_>, &JObject<'_>) -> Option<R>,
    ) -> Option<R> {
        let (vm_ptr, target_ref) = {
            let guard = bridge_slot().lock().ok()?;
            let bridge = guard.as_ref()?;
            (bridge.vm.get_java_vm_pointer(), bridge.target.clone())
        };
        // SAFETY: `vm_ptr` remains valid for the entire Android process lifetime.
        let vm = unsafe { JavaVM::from_raw(vm_ptr) }.ok()?;
        let mut env = vm.attach_current_thread().ok()?;
        let res = f(&mut env, target_ref.as_obj());
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
            return None;
        }
        res
    }

    pub fn call_void<F>(name: &str, sig: &str, build_args: F) -> Result<(), PlatformError>
    where
        F: for<'local> FnOnce(&mut jni::AttachGuard<'local>) -> Option<Vec<JValueOwned<'local>>>,
    {
        with_bridge(|env, obj| {
            let owned = build_args(env)?;
            let borrowed: Vec<JValue<'_, '_>> = owned.iter().map(|v| v.borrow()).collect();
            env.call_method(obj, name, sig, &borrowed).ok()?;
            Some(())
        })
        .ok_or_else(|| PlatformError::Backend(format!("Android JNI call `{name}` failed")))
    }

    pub fn call_bool(name: &str) -> bool {
        with_bridge(|env, obj| {
            let val = env.call_method(obj, name, "()Z", &[]).ok()?;
            val.z().ok()
        })
        .unwrap_or(false)
    }

    pub fn call_int(name: &str) -> Option<i32> {
        with_bridge(|env, obj| {
            let val = env.call_method(obj, name, "()I", &[]).ok()?;
            val.i().ok()
        })
    }

    pub fn call_string(name: &str) -> Option<String> {
        with_bridge(|env, obj| {
            let val = env
                .call_method(obj, name, "()Ljava/lang/String;", &[])
                .ok()?;
            let obj = val.l().ok()?;
            if obj.is_null() {
                return None;
            }
            let jstr = JString::from(obj);
            env.get_string(&jstr).ok().map(String::from)
        })
    }

    pub fn perform_haptic(kind: HapticKind) {
        let _ = call_void("performHaptic", "(I)V", |_| {
            Some(vec![JValueOwned::Int(kind as i32)])
        });
    }

    pub fn show_soft_keyboard(mode: SoftInputMode) {
        let _ = call_void("showSoftKeyboard", "(I)V", |_| {
            Some(vec![JValueOwned::Int(mode as i32)])
        });
    }

    pub fn sync_soft_keyboard_state(text: &str, cursor_utf16: usize, mode: SoftInputMode) {
        let text = text.to_string();
        let cursor = cursor_utf16.min(i32::MAX as usize) as i32;
        let _ = call_void(
            "syncSoftKeyboardState",
            "(Ljava/lang/String;II)V",
            |env| {
                let js = env.new_string(&text).ok()?;
                Some(vec![
                    JValueOwned::Object(js.into()),
                    JValueOwned::Int(cursor),
                    JValueOwned::Int(mode as i32),
                ])
            },
        );
    }

    pub fn hide_soft_keyboard() {
        let _ = call_void("hideSoftKeyboard", "()V", |_| Some(Vec::new()));
    }

    pub fn request_move_to_back() {
        let _ = call_void("moveToBack", "()V", |_| Some(Vec::new()));
    }

    pub fn is_reduced_motion() -> bool {
        call_bool("isReducedMotion")
    }

    pub fn system_color_scheme() -> ColorScheme {
        call_int("getSystemColorScheme")
            .map(color_scheme_from_code)
            .unwrap_or(ColorScheme::Dark)
    }

    pub fn local_iana_timezone() -> Option<String> {
        call_string("getIanaTimezone").filter(|s| !s.trim().is_empty())
    }

    pub fn device_label() -> Option<String> {
        call_string("getDeviceLabel").filter(|s| !s.trim().is_empty())
    }

    pub fn open_url(url: &str) -> Result<(), PlatformError> {
        let u = url.to_string();
        call_void("openUrl", "(Ljava/lang/String;)V", |env| {
            let js = env.new_string(&u).ok()?;
            Some(vec![JValueOwned::Object(js.into())])
        })
    }

    #[cfg(feature = "clipboard")]
    pub fn get_clipboard_text() -> Option<String> {
        call_string("getClipboardText").filter(|s| !s.is_empty())
    }

    #[cfg(feature = "clipboard")]
    pub fn set_clipboard_text(text: &str) -> Result<(), PlatformError> {
        let t = text.to_string();
        call_void("setClipboardText", "(Ljava/lang/String;)V", |env| {
            let js = env.new_string(&t).ok()?;
            Some(vec![JValueOwned::Object(js.into())])
        })
    }

    #[cfg(feature = "clipboard")]
    pub fn get_clipboard_image() -> Option<ClipboardImage> {
        let path = call_string("getClipboardImagePath")?;
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return None;
        }
        let bytes = std::fs::read(trimmed).ok()?;
        let _ = std::fs::remove_file(trimmed);
        ClipboardImage::from_png(&bytes).ok()
    }

    #[cfg(feature = "clipboard")]
    pub fn set_clipboard_image(image: &ClipboardImage) -> Result<(), PlatformError> {
        let png = image.to_png()?;
        let (_, cache_dir) = sandbox_dirs();
        let _ = std::fs::create_dir_all(&cache_dir);
        let stage_path = cache_dir.join("vellum-clipboard.png");
        std::fs::write(&stage_path, &png)?;
        let path_str = stage_path.to_string_lossy().to_string();
        call_void("setClipboardImagePath", "(Ljava/lang/String;)V", |env| {
            let js = env.new_string(&path_str).ok()?;
            Some(vec![JValueOwned::Object(js.into())])
        })
    }

    #[cfg(feature = "clipboard")]
    pub fn get_clipboard_files() -> Vec<PathBuf> {
        call_string("getClipboardFiles")
            .map(|raw| parse_picked_paths(&raw))
            .unwrap_or_default()
    }

    #[cfg(feature = "dialogs")]
    fn filters_to_mime_csv(filters: &[FileFilter]) -> String {
        let mut exts = Vec::new();
        for f in filters {
            for ext in &f.extensions {
                let lower = ext.trim().trim_start_matches('.').to_ascii_lowercase();
                if !lower.is_empty() {
                    exts.push(lower);
                }
            }
        }
        if exts.is_empty() {
            "*/*".into()
        } else {
            exts.join(",")
        }
    }

    #[cfg(feature = "dialogs")]
    pub fn pick_file_async<F>(filters: &[FileFilter], on_done: F)
    where
        F: FnOnce(Result<Option<PathBuf>, PlatformError>) + Send + 'static,
    {
        if let Ok(mut guard) = pending_dialogs().lock() {
            guard.pick_file = Some(Box::new(on_done));
        }
        let exts = filters_to_mime_csv(filters);
        if let Err(err) = call_void("pickFile", "(Ljava/lang/String;Z)V", |env| {
            let js = env.new_string(&exts).ok()?;
            Some(vec![JValueOwned::Object(js.into()), JValueOwned::Bool(0)])
        }) && let Ok(mut guard) = pending_dialogs().lock()
            && let Some(cb) = guard.pick_file.take()
        {
            cb(Err(err));
        }
    }

    #[cfg(feature = "dialogs")]
    pub fn pick_files_async<F>(filters: &[FileFilter], on_done: F)
    where
        F: FnOnce(Result<Vec<PathBuf>, PlatformError>) + Send + 'static,
    {
        if let Ok(mut guard) = pending_dialogs().lock() {
            guard.pick_files = Some(Box::new(on_done));
        }
        let exts = filters_to_mime_csv(filters);
        if let Err(err) = call_void("pickFile", "(Ljava/lang/String;Z)V", |env| {
            let js = env.new_string(&exts).ok()?;
            Some(vec![JValueOwned::Object(js.into()), JValueOwned::Bool(1)])
        }) && let Ok(mut guard) = pending_dialogs().lock()
            && let Some(cb) = guard.pick_files.take()
        {
            cb(Err(err));
        }
    }

    #[cfg(feature = "dialogs")]
    pub fn pick_folder_async<F>(on_done: F)
    where
        F: FnOnce(Result<Option<PathBuf>, PlatformError>) + Send + 'static,
    {
        if let Ok(mut guard) = pending_dialogs().lock() {
            guard.pick_folder = Some(Box::new(on_done));
        }
        if let Err(err) = call_void("pickFolder", "()V", |_| Some(Vec::new()))
            && let Ok(mut guard) = pending_dialogs().lock()
            && let Some(cb) = guard.pick_folder.take()
        {
            cb(Err(err));
        }
    }

    #[cfg(feature = "dialogs")]
    pub fn save_file_async<F>(default_name: Option<&str>, filters: &[FileFilter], on_done: F)
    where
        F: FnOnce(Result<Option<PathBuf>, PlatformError>) + Send + 'static,
    {
        if let Ok(mut guard) = pending_dialogs().lock() {
            guard.save_file = Some(Box::new(on_done));
        }
        let name = default_name.unwrap_or("untitled").to_string();
        let exts = filters_to_mime_csv(filters);
        if let Err(err) = call_void(
            "saveFile",
            "(Ljava/lang/String;Ljava/lang/String;)V",
            |env| {
                let jn = env.new_string(&name).ok()?;
                let je = env.new_string(&exts).ok()?;
                Some(vec![
                    JValueOwned::Object(jn.into()),
                    JValueOwned::Object(je.into()),
                ])
            },
        ) && let Ok(mut guard) = pending_dialogs().lock()
            && let Some(cb) = guard.save_file.take()
        {
            cb(Err(err));
        }
    }

    #[cfg(feature = "notifications")]
    pub fn send_notification(req: &NotificationRequest) -> Result<(), PlatformError> {
        let id = req.id.clone().unwrap_or_default();
        let tag = req.tag.clone().unwrap_or_default();
        let title = req.title.clone();
        let body = req.body.clone();
        let silent = req.silent;
        call_void(
            "postNotification",
            "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Z)V",
            |env| {
                let jid = env.new_string(&id).ok()?;
                let jtag = env.new_string(&tag).ok()?;
                let jtitle = env.new_string(&title).ok()?;
                let jbody = env.new_string(&body).ok()?;
                Some(vec![
                    JValueOwned::Object(jid.into()),
                    JValueOwned::Object(jtag.into()),
                    JValueOwned::Object(jtitle.into()),
                    JValueOwned::Object(jbody.into()),
                    JValueOwned::Bool(u8::from(silent)),
                ])
            },
        )
    }

    #[cfg(feature = "notifications")]
    pub fn clear_notifications(tag: Option<&str>) -> Result<(), PlatformError> {
        let tag = tag.unwrap_or("").to_string();
        call_void("clearNotifications", "(Ljava/lang/String;)V", |env| {
            let jt = env.new_string(&tag).ok()?;
            Some(vec![JValueOwned::Object(jt.into())])
        })
    }
}

#[cfg(all(feature = "android", target_os = "android"))]
pub use jni_runtime::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_bridge_config_generates_generic_jni_paths_and_symbols() {
        let cfg = AndroidBridgeConfig::new("com.acme.studio.VellumBridge", "acme-studio")
            .with_activity_bridge_getter("getVellumBridge");
        assert_eq!(cfg.jni_internal_class_name(), "com/acme/studio/VellumBridge");
        assert_eq!(cfg.jni_class_descriptor(), "Lcom/acme/studio/VellumBridge;");
        assert_eq!(
            cfg.jni_symbol_name("nativeOnInsetsChanged"),
            "Java_com_acme_studio_VellumBridge_nativeOnInsetsChanged"
        );
        assert_eq!(
            AndroidBridgeConfig::new("org.my_org.Main_Activity", "app")
                .jni_symbol_name("native_cb"),
            "Java_org_my_1org_Main_1Activity_native_1cb"
        );
    }

    #[test]
    fn android_inbound_events_and_path_parsing() {
        let _ = drain_events();
        on_back_pressed();
        on_text_changed("hello".into(), 5, 5);
        on_ime_action();
        on_color_scheme_changed(1);
        on_lifecycle_changed(true);
        on_lifecycle_changed(false);

        let events = drain_events();
        assert_eq!(events.len(), 6);
        assert_eq!(events[0], AndroidInboundEvent::BackPressed);
        assert_eq!(
            events[1],
            AndroidInboundEvent::SoftInputText {
                text: "hello".into(),
                cursor_utf16: 5,
                selection_end_utf16: 5,
            }
        );
        assert_eq!(events[2], AndroidInboundEvent::SoftInputSubmit);
        assert_eq!(
            events[3],
            AndroidInboundEvent::ColorSchemeChanged(ColorScheme::Light)
        );
        assert_eq!(events[4], AndroidInboundEvent::LifecycleResumed);
        assert_eq!(events[5], AndroidInboundEvent::LifecyclePaused);
        assert!(drain_events().is_empty());

        assert_eq!(
            parse_picked_paths(" /cache/a.png \n\n/cache/b.pdf\n"),
            vec![PathBuf::from("/cache/a.png"), PathBuf::from("/cache/b.pdf")]
        );
    }
}
