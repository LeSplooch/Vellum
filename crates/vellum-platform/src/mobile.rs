//! Mobile tactile feedback, soft keyboard IME state, and lock-free safe-area/keyboard insets.
//!
//! Always compiled across all targets: desktop and WASM provide clean no-ops for mobile-only
//! operations while still maintaining atomic inset state for responsive testing and embedding.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// Semantic tactile haptic feedback kinds mapped to native mobile haptic APIs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[repr(i32)]
pub enum HapticKind {
    /// Light button/interaction tap.
    Tap = 0,
    /// Heavy confirmation or long-press impact.
    Heavy = 1,
    /// Positive completion / confirmation notification.
    Confirm = 2,
    /// Negative / error / rejection notification.
    Reject = 3,
    /// Subtle picker/toggle selection tick.
    Selection = 4,
}

/// Soft keyboard input presets mapped to Android `InputType` + `EditorInfo` and iOS `UITextInputTraits`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize)]
#[repr(i32)]
pub enum SoftInputMode {
    /// General single-line or standard text input.
    #[default]
    Text = 0,
    /// Multiline chat/messaging input with sentence capitalization and Send action.
    Chat = 1,
    /// Monospace / code / OTP entry with autocorrect disabled.
    Code = 2,
    /// Secure password entry.
    Password = 3,
    /// URL keyboard layout with autocorrect disabled.
    Url = 4,
    /// Search keyboard layout with Search action key.
    Search = 5,
    /// Numeric keypad layout.
    Numeric = 6,
}

/// Screen edge insets in physical or logical pixels reported by the host platform.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct Insets {
    /// Top inset (status bar / notch / Dynamic Island).
    pub top: f32,
    /// Right edge inset (cutout / landscape navigation bar).
    pub right: f32,
    /// Bottom inset (home indicator / gesture navigation bar).
    pub bottom: f32,
    /// Left edge inset (cutout / landscape navigation bar).
    pub left: f32,
}

impl Insets {
    /// Zero insets on all four edges.
    pub const ZERO: Self = Self {
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
        left: 0.0,
    };

    /// Constructs edge insets with sanitized finite non-negative values.
    pub fn new(top: f32, right: f32, bottom: f32, left: f32) -> Self {
        Self {
            top: sanitize_inset(top),
            right: sanitize_inset(right),
            bottom: sanitize_inset(bottom),
            left: sanitize_inset(left),
        }
    }

    /// Creates uniform insets on all four edges.
    pub fn uniform(value: f32) -> Self {
        let v = sanitize_inset(value);
        Self {
            top: v,
            right: v,
            bottom: v,
            left: v,
        }
    }

    /// Returns `true` when all four edges are zero.
    pub fn is_zero(&self) -> bool {
        self.top == 0.0 && self.right == 0.0 && self.bottom == 0.0 && self.left == 0.0
    }

    /// Returns the effective bottom occlusion combining the safe-area bottom inset and soft keyboard height.
    pub fn effective_bottom(&self, keyboard_bottom: f32) -> f32 {
        self.bottom.max(sanitize_inset(keyboard_bottom))
    }
}

fn sanitize_inset(v: f32) -> f32 {
    if v.is_finite() && v > 0.0 { v } else { 0.0 }
}

static SAFE_TOP_BITS: AtomicU32 = AtomicU32::new(0);
static SAFE_RIGHT_BITS: AtomicU32 = AtomicU32::new(0);
static SAFE_BOTTOM_BITS: AtomicU32 = AtomicU32::new(0);
static SAFE_LEFT_BITS: AtomicU32 = AtomicU32::new(0);
static KEYBOARD_BOTTOM_BITS: AtomicU32 = AtomicU32::new(0);

type WakeCallback = Arc<dyn Fn() + Send + Sync>;

fn wake_slot() -> &'static Mutex<Option<WakeCallback>> {
    static SLOT: OnceLock<Mutex<Option<WakeCallback>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

/// Registers an optional wake callback invoked whenever safe-area or keyboard insets change.
pub fn set_insets_wake_callback(callback: Option<WakeCallback>) {
    if let Ok(mut guard) = wake_slot().lock() {
        *guard = callback;
    }
}

fn notify_insets_changed() {
    let cb = wake_slot().lock().ok().and_then(|g| g.clone());
    if let Some(cb) = cb {
        cb();
    }
}

/// Updates the shared atomic safe-area insets (called by Android JNI / iOS Obj-C bridges).
pub fn set_safe_area_insets(insets: Insets) {
    let clean = Insets::new(insets.top, insets.right, insets.bottom, insets.left);
    let prev_top = SAFE_TOP_BITS.swap(clean.top.to_bits(), Ordering::AcqRel);
    let prev_right = SAFE_RIGHT_BITS.swap(clean.right.to_bits(), Ordering::AcqRel);
    let prev_bottom = SAFE_BOTTOM_BITS.swap(clean.bottom.to_bits(), Ordering::AcqRel);
    let prev_left = SAFE_LEFT_BITS.swap(clean.left.to_bits(), Ordering::AcqRel);

    if prev_top != clean.top.to_bits()
        || prev_right != clean.right.to_bits()
        || prev_bottom != clean.bottom.to_bits()
        || prev_left != clean.left.to_bits()
    {
        notify_insets_changed();
    }
}

/// Updates the shared atomic soft-keyboard bottom inset (called by Android JNI / iOS Obj-C bridges).
pub fn set_keyboard_inset_bottom(bottom: f32) {
    let clean = sanitize_inset(bottom);
    let prev = KEYBOARD_BOTTOM_BITS.swap(clean.to_bits(), Ordering::AcqRel);
    if prev != clean.to_bits() {
        notify_insets_changed();
    }
}

/// Returns the latest safe-area insets reported by the native mobile bridge (zeros on desktop/WASM).
pub fn safe_area_insets() -> Insets {
    Insets {
        top: f32::from_bits(SAFE_TOP_BITS.load(Ordering::Acquire)),
        right: f32::from_bits(SAFE_RIGHT_BITS.load(Ordering::Acquire)),
        bottom: f32::from_bits(SAFE_BOTTOM_BITS.load(Ordering::Acquire)),
        left: f32::from_bits(SAFE_LEFT_BITS.load(Ordering::Acquire)),
    }
}

/// Returns the latest soft-keyboard bottom inset height reported by the native mobile bridge.
pub fn keyboard_inset_bottom() -> f32 {
    f32::from_bits(KEYBOARD_BOTTOM_BITS.load(Ordering::Acquire))
}

/// Triggers native tactile haptic feedback on mobile devices (clean no-op on desktop/WASM).
pub fn haptic(kind: HapticKind) {
    #[cfg(all(feature = "android", target_os = "android"))]
    {
        crate::android::perform_haptic(kind);
    }
    #[cfg(all(feature = "ios", target_os = "ios"))]
    {
        crate::ios::perform_haptic(kind);
    }
    #[cfg(not(any(
        all(feature = "android", target_os = "android"),
        all(feature = "ios", target_os = "ios")
    )))]
    {
        let _ = kind;
    }
}

/// Requests the native soft keyboard to appear configured for `mode` (no-op on desktop/WASM).
pub fn show_soft_keyboard(mode: SoftInputMode) {
    #[cfg(all(feature = "android", target_os = "android"))]
    {
        crate::android::show_soft_keyboard(mode);
    }
    #[cfg(all(feature = "ios", target_os = "ios"))]
    {
        crate::ios::show_soft_keyboard(mode);
    }
    #[cfg(not(any(
        all(feature = "android", target_os = "android"),
        all(feature = "ios", target_os = "ios")
    )))]
    {
        let _ = mode;
    }
}

/// Synchronizes the focused text buffer, UTF-16 caret offset, and input mode with the native IME.
pub fn sync_soft_keyboard_state(text: &str, cursor_utf16: usize, mode: SoftInputMode) {
    #[cfg(all(feature = "android", target_os = "android"))]
    {
        crate::android::sync_soft_keyboard_state(text, cursor_utf16, mode);
    }
    #[cfg(all(feature = "ios", target_os = "ios"))]
    {
        crate::ios::sync_soft_keyboard_state(text, cursor_utf16, mode);
    }
    #[cfg(not(any(
        all(feature = "android", target_os = "android"),
        all(feature = "ios", target_os = "ios")
    )))]
    {
        let _ = (text, cursor_utf16, mode);
    }
}

/// Dismisses the native soft keyboard (no-op on desktop/WASM).
pub fn hide_soft_keyboard() {
    #[cfg(all(feature = "android", target_os = "android"))]
    {
        crate::android::hide_soft_keyboard();
    }
    #[cfg(all(feature = "ios", target_os = "ios"))]
    {
        crate::ios::hide_soft_keyboard();
    }
}

/// Moves the current mobile activity/task to the background (Android `moveTaskToBack`; no-op elsewhere).
pub fn request_move_to_back() {
    #[cfg(all(feature = "android", target_os = "android"))]
    {
        crate::android::request_move_to_back();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn insets_atomic_bridge_updates_sanitizes_and_wakes() {
        let wakes = Arc::new(AtomicUsize::new(0));
        let wakes_clone = Arc::clone(&wakes);
        set_insets_wake_callback(Some(Arc::new(move || {
            wakes_clone.fetch_add(1, Ordering::Relaxed);
        })));

        // Reset baseline first
        set_safe_area_insets(Insets::ZERO);
        set_keyboard_inset_bottom(0.0);
        wakes.store(0, Ordering::Relaxed);

        set_safe_area_insets(Insets::new(48.0, -5.0, 34.0, f32::NAN));
        let cur = safe_area_insets();
        assert_eq!(cur, Insets::new(48.0, 0.0, 34.0, 0.0));
        assert_eq!(wakes.load(Ordering::Relaxed), 1);

        // Idempotent update does not trigger redundant wake
        set_safe_area_insets(Insets::new(48.0, 0.0, 34.0, 0.0));
        assert_eq!(wakes.load(Ordering::Relaxed), 1);

        set_keyboard_inset_bottom(312.5);
        assert_eq!(keyboard_inset_bottom(), 312.5);
        assert_eq!(cur.effective_bottom(keyboard_inset_bottom()), 312.5);
        assert_eq!(wakes.load(Ordering::Relaxed), 2);

        set_keyboard_inset_bottom(f32::INFINITY);
        assert_eq!(keyboard_inset_bottom(), 0.0);
        assert_eq!(cur.effective_bottom(keyboard_inset_bottom()), 34.0);

        // Clean up global state
        set_insets_wake_callback(None);
        set_safe_area_insets(Insets::ZERO);
        set_keyboard_inset_bottom(0.0);
    }

    #[test]
    fn mobile_desktop_noops_and_enum_discriminants_are_stable() {
        assert_eq!(HapticKind::Tap as i32, 0);
        assert_eq!(HapticKind::Heavy as i32, 1);
        assert_eq!(HapticKind::Confirm as i32, 2);
        assert_eq!(HapticKind::Reject as i32, 3);
        assert_eq!(HapticKind::Selection as i32, 4);

        assert_eq!(SoftInputMode::Text as i32, 0);
        assert_eq!(SoftInputMode::Chat as i32, 1);
        assert_eq!(SoftInputMode::Code as i32, 2);
        assert_eq!(SoftInputMode::Password as i32, 3);
        assert_eq!(SoftInputMode::Url as i32, 4);
        assert_eq!(SoftInputMode::Search as i32, 5);
        assert_eq!(SoftInputMode::Numeric as i32, 6);

        haptic(HapticKind::Selection);
        show_soft_keyboard(SoftInputMode::Numeric);
        sync_soft_keyboard_state("hello", 5, SoftInputMode::Chat);
        hide_soft_keyboard();
        request_move_to_back();
    }
}
