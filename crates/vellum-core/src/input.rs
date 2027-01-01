//! Cross-platform input events, key representation, pointer/touch state, and cursor shapes.

use std::collections::HashSet;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::color::ColorScheme;
use crate::geometry::Point;

/// Active keyboard modifier flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Modifiers {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub logo: bool,
}

impl Modifiers {
    pub const NONE: Self = Self {
        ctrl: false,
        shift: false,
        alt: false,
        logo: false,
    };

    pub const fn any(self) -> bool {
        self.ctrl || self.shift || self.alt || self.logo
    }

    pub const fn none(self) -> bool {
        !self.any()
    }

    /// Primary platform shortcut modifier (`logo` on macOS/iOS, `ctrl` elsewhere).
    pub const fn command(self) -> bool {
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            self.logo
        }
        #[cfg(not(any(target_os = "macos", target_os = "ios")))]
        {
            self.ctrl
        }
    }
}

/// Mouse button identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

/// Common named non-character keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NamedKey {
    Enter,
    Tab,
    Space,
    Backspace,
    Delete,
    Escape,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    GoBack,
    BrowserBack,
}

impl NamedKey {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Enter => "Enter",
            Self::Tab => "Tab",
            Self::Space => " ",
            Self::Backspace => "Backspace",
            Self::Delete => "Delete",
            Self::Escape => "Escape",
            Self::ArrowUp => "ArrowUp",
            Self::ArrowDown => "ArrowDown",
            Self::ArrowLeft => "ArrowLeft",
            Self::ArrowRight => "ArrowRight",
            Self::Home => "Home",
            Self::End => "End",
            Self::PageUp => "PageUp",
            Self::PageDown => "PageDown",
            Self::Insert => "Insert",
            Self::F1 => "F1",
            Self::F2 => "F2",
            Self::F3 => "F3",
            Self::F4 => "F4",
            Self::F5 => "F5",
            Self::F6 => "F6",
            Self::F7 => "F7",
            Self::F8 => "F8",
            Self::F9 => "F9",
            Self::F10 => "F10",
            Self::F11 => "F11",
            Self::F12 => "F12",
            Self::GoBack => "GoBack",
            Self::BrowserBack => "BrowserBack",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "Enter" | "\n" | "\r" => Some(Self::Enter),
            "Tab" | "\t" => Some(Self::Tab),
            "Space" | " " => Some(Self::Space),
            "Backspace" => Some(Self::Backspace),
            "Delete" => Some(Self::Delete),
            "Escape" => Some(Self::Escape),
            "ArrowUp" => Some(Self::ArrowUp),
            "ArrowDown" => Some(Self::ArrowDown),
            "ArrowLeft" => Some(Self::ArrowLeft),
            "ArrowRight" => Some(Self::ArrowRight),
            "Home" => Some(Self::Home),
            "End" => Some(Self::End),
            "PageUp" => Some(Self::PageUp),
            "PageDown" => Some(Self::PageDown),
            "Insert" => Some(Self::Insert),
            "F1" => Some(Self::F1),
            "F2" => Some(Self::F2),
            "F3" => Some(Self::F3),
            "F4" => Some(Self::F4),
            "F5" => Some(Self::F5),
            "F6" => Some(Self::F6),
            "F7" => Some(Self::F7),
            "F8" => Some(Self::F8),
            "F9" => Some(Self::F9),
            "F10" => Some(Self::F10),
            "F11" => Some(Self::F11),
            "F12" => Some(Self::F12),
            "GoBack" => Some(Self::GoBack),
            "BrowserBack" => Some(Self::BrowserBack),
            _ => None,
        }
    }
}

/// Platform-independent logical key representation with seamless string comparison
/// (e.g. `key == Key::Named(NamedKey::Escape)` and `key == "Escape"` are both supported).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Key {
    Named(NamedKey),
    Character(String),
    Unidentified(String),
}

impl Key {
    pub fn from_name(name: &str) -> Self {
        if let Some(named) = NamedKey::parse(name) {
            Self::Named(named)
        } else if !name.is_empty() && name.chars().count() == 1 {
            Self::Character(name.to_string())
        } else if !name.is_empty() {
            Self::Unidentified(name.to_string())
        } else {
            Self::Unidentified(String::new())
        }
    }

    pub fn as_str(&self) -> &str {
        match self {
            Self::Named(n) => n.as_str(),
            Self::Character(s) | Self::Unidentified(s) => s.as_str(),
        }
    }
}

impl From<NamedKey> for Key {
    fn from(k: NamedKey) -> Self {
        Self::Named(k)
    }
}

impl From<&str> for Key {
    fn from(s: &str) -> Self {
        Self::from_name(s)
    }
}

impl From<String> for Key {
    fn from(s: String) -> Self {
        Self::from_name(&s)
    }
}

impl PartialEq<str> for Key {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}

impl PartialEq<&str> for Key {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

/// Normalized UI event stream emitted by windowing / platform hosts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum UiEvent {
    PointerMove { x: f32, y: f32 },
    PointerDown { x: f32, y: f32, button: MouseButton },
    PointerUp { x: f32, y: f32, button: MouseButton },
    TouchStart { id: u64, x: f32, y: f32 },
    TouchMove { id: u64, x: f32, y: f32 },
    TouchEnd { id: u64, x: f32, y: f32 },
    TouchCancel { id: u64 },
    Scroll { dx: f32, dy: f32 },
    KeyDown { key: Key, mods: Modifiers },
    KeyUp { key: Key, mods: Modifiers },
    TextInput { text: String },
    ImePreedit { text: String },
    ModifiersChanged(Modifiers),
    BackRequested,
    FocusChanged(bool),
    Resized {
        width: f32,
        height: f32,
        scale_factor: f32,
    },
    FileHovered(PathBuf),
    FileDropped(PathBuf),
    FileHoverCancelled,
    ThemeChanged(ColorScheme),
}

/// Cursor shapes requested by widgets and mapped by the platform host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum CursorKind {
    #[default]
    Default,
    Pointer,
    Text,
    Grab,
    Grabbing,
    ResizeH,
    ResizeV,
    ResizeNwSe,
    ResizeNeSw,
    Crosshair,
    NotAllowed,
    Progress,
}

/// Per-window pointer, touch, modifier, and event-queue tracker with configurable pinch-zoom policy.
#[derive(Debug, Default)]
pub struct InputState {
    pub pointer_x: f32,
    pub pointer_y: f32,
    pub pointer_down: bool,
    pub mods: Modifiers,
    pub focused_window: bool,
    pub active_touches: HashSet<u64>,
    /// When `true`, multi-touch pinch gestures (2+ simultaneous touches) are suppressed
    /// until all touches lift. Defaults to `false` so apps can opt in to zoom-locking.
    pub suppress_pinch: bool,
    /// Runtime indicator that a multi-touch gesture is currently suppressed (`suppress_pinch == true`).
    pub pinch_suppressed: bool,
    pub pending_events: Vec<UiEvent>,
}

impl InputState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_suppress_pinch(mut self, suppress_pinch: bool) -> Self {
        self.set_suppress_pinch(suppress_pinch);
        self
    }

    pub fn set_suppress_pinch(&mut self, suppress_pinch: bool) {
        self.suppress_pinch = suppress_pinch;
        if !suppress_pinch {
            self.pinch_suppressed = false;
        }
    }

    pub const fn pointer_pos(&self) -> Point {
        Point::new(self.pointer_x, self.pointer_y)
    }

    pub fn push(&mut self, ev: UiEvent) {
        match &ev {
            UiEvent::PointerMove { x, y } => {
                self.pointer_x = *x;
                self.pointer_y = *y;
            }
            UiEvent::PointerDown { x, y, button } => {
                self.pointer_x = *x;
                self.pointer_y = *y;
                if *button == MouseButton::Left {
                    self.pointer_down = true;
                }
            }
            UiEvent::PointerUp { x, y, button } => {
                self.pointer_x = *x;
                self.pointer_y = *y;
                if *button == MouseButton::Left {
                    self.pointer_down = false;
                }
            }
            UiEvent::TouchStart { id, x, y } => {
                self.active_touches.insert(*id);
                if self.active_touches.len() > 1 {
                    if self.suppress_pinch {
                        self.pinch_suppressed = true;
                        return;
                    }
                    self.pinch_suppressed = false;
                } else {
                    self.pinch_suppressed = false;
                    self.pointer_x = *x;
                    self.pointer_y = *y;
                    self.pointer_down = true;
                }
            }
            UiEvent::TouchMove { id, x, y } => {
                if self.suppress_pinch && (self.pinch_suppressed || self.active_touches.len() > 1) {
                    return;
                }
                if self.active_touches.contains(id) && self.active_touches.len() == 1 {
                    self.pointer_x = *x;
                    self.pointer_y = *y;
                }
            }
            UiEvent::TouchEnd { id, .. } | UiEvent::TouchCancel { id } => {
                self.active_touches.remove(id);
                if self.active_touches.is_empty() {
                    self.pinch_suppressed = false;
                    self.pointer_down = false;
                }
            }
            UiEvent::ModifiersChanged(m) => self.mods = *m,
            UiEvent::FocusChanged(f) => self.focused_window = *f,
            _ => {}
        }
        self.pending_events.push(ev);
    }

    pub fn drain(&mut self) -> Vec<UiEvent> {
        std::mem::take(&mut self.pending_events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinch_zoom_policy_toggle() {
        // Default: multi-touch passes through.
        let mut open = InputState::new();
        assert!(!open.suppress_pinch);
        open.push(UiEvent::TouchStart { id: 1, x: 10.0, y: 20.0 });
        open.push(UiEvent::TouchStart { id: 2, x: 50.0, y: 60.0 });
        open.push(UiEvent::TouchMove { id: 2, x: 70.0, y: 80.0 });
        assert!(!open.pinch_suppressed);
        assert_eq!(open.drain().len(), 3);

        // Opt-in zoom lock: second touch and subsequent moves are suppressed until all fingers lift.
        let mut locked = InputState::new().with_suppress_pinch(true);
        locked.push(UiEvent::TouchStart { id: 1, x: 10.0, y: 20.0 });
        locked.push(UiEvent::TouchStart { id: 2, x: 50.0, y: 60.0 });
        locked.push(UiEvent::TouchMove { id: 1, x: 15.0, y: 25.0 });
        assert!(locked.pinch_suppressed);
        assert_eq!(locked.drain().len(), 1);

        locked.push(UiEvent::TouchEnd { id: 2, x: 50.0, y: 60.0 });
        // Still suppressed while first finger remains down after pinch began.
        assert!(locked.pinch_suppressed);
        locked.push(UiEvent::TouchEnd { id: 1, x: 15.0, y: 25.0 });
        assert!(!locked.pinch_suppressed);
        assert!(!locked.pointer_down);
    }

    #[test]
    fn key_string_and_named_interop() {
        let esc = Key::from("Escape");
        assert_eq!(esc, Key::Named(NamedKey::Escape));
        assert_eq!(esc, "Escape");
        assert_eq!(esc.as_str(), "Escape");

        let ch = Key::from("k");
        assert_eq!(ch, Key::Character("k".into()));
        assert_eq!(ch, "k");

        let ev = UiEvent::FileDropped(PathBuf::from("/tmp/sample.png"));
        let theme_ev = UiEvent::ThemeChanged(ColorScheme::Light);
        let mut state = InputState::new();
        state.push(ev.clone());
        state.push(theme_ev.clone());
        assert_eq!(state.drain(), vec![ev, theme_ev]);
    }
}
