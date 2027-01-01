//! Cross-platform OS integration bridges for Vellum.
//!
//! Provides unified, zero-branding, feature-gated bindings for:
//! - Clipboard text, RGBA images, and file URI lists (`clipboard`)
//! - Native file/folder pickers and save dialogs (`dialogs`)
//! - OS shell URL/folder opening and standard application directories (`shell`)
//! - Native OS notifications (`notifications`)
//! - System tray icon and menu (`tray`)
//! - Mobile haptics, soft keyboard IME, safe-area and keyboard insets (`mobile`)
//! - OS preferences, reduced motion, color scheme, timezone, and device metadata (`prefs`)
//! - Optional isolated WebView host (`webview`)
//! - Generic, parameterized mobile native bridges (`android`, `ios`)

use std::fmt;

pub mod android;
pub mod clipboard;
pub mod dialogs;
pub mod ios;
pub mod mobile;
pub mod notifications;
pub mod prefs;
pub mod shell;
pub mod tray;
pub mod webview;

pub use vellum_core::ColorScheme;

/// Unified error type returned by `vellum-platform` operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlatformError {
    /// The operation is unsupported on the current target platform or Cargo feature set.
    Unsupported(&'static str),
    /// A caller-supplied argument failed validation.
    InvalidInput(String),
    /// The user cancelled an interactive OS dialog.
    Cancelled,
    /// An underlying platform backend or OS API returned an error.
    Backend(String),
    /// A filesystem or process I/O error occurred.
    Io(String),
}

impl fmt::Display for PlatformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(msg) => write!(f, "unsupported platform operation: {msg}"),
            Self::InvalidInput(msg) => write!(f, "invalid input: {msg}"),
            Self::Cancelled => write!(f, "operation cancelled"),
            Self::Backend(msg) => write!(f, "platform backend error: {msg}"),
            Self::Io(msg) => write!(f, "I/O error: {msg}"),
        }
    }
}

impl std::error::Error for PlatformError {}

impl From<std::io::Error> for PlatformError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err.to_string())
    }
}

pub use clipboard::{
    ClipboardImage, clipboard_get_files, clipboard_get_image, clipboard_get_text,
    clipboard_set_image, clipboard_set_text, parse_file_uri_list,
};
pub use dialogs::{
    FileFilter, pick_file, pick_file_async, pick_files, pick_files_async, pick_folder,
    pick_folder_async, save_file, save_file_async,
};
pub use mobile::{
    HapticKind, Insets, SoftInputMode, haptic, hide_soft_keyboard, keyboard_inset_bottom,
    request_move_to_back, safe_area_insets, set_insets_wake_callback, set_keyboard_inset_bottom,
    set_safe_area_insets, show_soft_keyboard, sync_soft_keyboard_state,
};
pub use notifications::{NotificationRequest, clear_notifications, send_notification};
pub use prefs::{
    DeviceFormFactor, default_device_label, device_form_factor, is_system_reduced_motion,
    local_iana_timezone, set_device_form_factor, system_color_scheme,
};
pub use shell::{AppDirs, app_dirs, open_folder, open_url};
pub use tray::{TrayConfig, TrayEvent, TrayHandle, TrayIconRgba, TrayMenuItem, spawn_tray};
pub use webview::{WebViewHostConfig, run_webview_host};
