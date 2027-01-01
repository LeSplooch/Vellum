//! Translation helpers converting `winit` window, pointer, scroll, touch, keyboard/IME,
//! drag-and-drop, and OS theme events into `vellum_core::UiEvent`.
//!
//! Preserves critical international keyboard edge cases:
//! - Dead-key + Space sequences (`~`, `^`, `` ` ``, `´`, `¨`) on Nordic/French/Windows layouts.
//! - French AZERTY AltGr characters (`@`, `#`, `€`, `{`, `}`, `[`, `]`, `\`, `|`) where Windows
//!   reports `ctrl + alt` simultaneously alongside printable `key_ev.text`.
//! - iOS `UIKeyInput::insertText` emitting `"\n"` / `"\r"` / `"\t"` as `Key::Character`.

use vellum_core::{
    ColorScheme, CursorKind, Key as VellumKey, Modifiers, MouseButton as VellumMouseButton,
    NamedKey as VellumNamedKey, Point, Size, UiEvent,
};
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{
    ElementState, Ime, KeyEvent, MouseButton as WinitMouseButton, MouseScrollDelta, Touch,
    TouchPhase, WindowEvent,
};
use winit::keyboard::{Key as WinitKey, ModifiersState, NamedKey as WinitNamedKey};
use winit::window::{CursorIcon, Theme as WinitTheme};

/// Default logical pixels scrolled per mouse-wheel line delta.
pub const LINE_SCROLL_PX: f32 = 38.0;

/// Per-window context required when translating raw `winit::event::WindowEvent`s.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowEventTranslationCtx {
    pub scale_factor: f32,
    pub pointer_x: f32,
    pub pointer_y: f32,
    pub mods: Modifiers,
}

impl Default for WindowEventTranslationCtx {
    fn default() -> Self {
        Self {
            scale_factor: 1.0,
            pointer_x: 0.0,
            pointer_y: 0.0,
            mods: Modifiers::NONE,
        }
    }
}

impl WindowEventTranslationCtx {
    /// Returns a safe positive scale factor (`>= 0.5`).
    pub fn safe_scale(self) -> f32 {
        if self.scale_factor.is_finite() && self.scale_factor > 0.0 {
            self.scale_factor.max(0.5)
        } else {
            1.0
        }
    }
}

/// Converts a physical window coordinate into logical dp using `scale_factor`.
pub fn scale_physical_position(pos: PhysicalPosition<f64>, scale_factor: f32) -> Point {
    let s = safe_scale(scale_factor);
    Point::new(pos.x as f32 / s, pos.y as f32 / s)
}

/// Converts a physical window size into logical dp using `scale_factor`.
pub fn scale_physical_size(phys: PhysicalSize<u32>, scale_factor: f32) -> Size {
    let s = safe_scale(scale_factor);
    Size::new(phys.width as f32 / s, phys.height as f32 / s)
}

/// Converts `winit` modifier state flags to [`vellum_core::Modifiers`].
pub fn map_modifiers(state: ModifiersState) -> Modifiers {
    Modifiers {
        ctrl: state.control_key(),
        shift: state.shift_key(),
        alt: state.alt_key(),
        logo: state.super_key(),
    }
}

/// Converts `winit` mouse buttons to [`vellum_core::MouseButton`].
pub const fn map_mouse_button(button: WinitMouseButton) -> Option<VellumMouseButton> {
    match button {
        WinitMouseButton::Left => Some(VellumMouseButton::Left),
        WinitMouseButton::Right => Some(VellumMouseButton::Right),
        WinitMouseButton::Middle => Some(VellumMouseButton::Middle),
        WinitMouseButton::Back => Some(VellumMouseButton::Back),
        WinitMouseButton::Forward => Some(VellumMouseButton::Forward),
        WinitMouseButton::Other(_) => None,
    }
}

/// Converts `winit::window::Theme` to [`vellum_core::ColorScheme`].
pub const fn map_theme(theme: WinitTheme) -> ColorScheme {
    match theme {
        WinitTheme::Dark => ColorScheme::Dark,
        WinitTheme::Light => ColorScheme::Light,
    }
}

/// Converts [`vellum_core::CursorKind`] to `winit::window::CursorIcon`.
pub const fn map_cursor(cursor: CursorKind) -> CursorIcon {
    match cursor {
        CursorKind::Default => CursorIcon::Default,
        CursorKind::Pointer => CursorIcon::Pointer,
        CursorKind::Text => CursorIcon::Text,
        CursorKind::Grab => CursorIcon::Grab,
        CursorKind::Grabbing => CursorIcon::Grabbing,
        CursorKind::ResizeH => CursorIcon::EwResize,
        CursorKind::ResizeV => CursorIcon::NsResize,
        CursorKind::ResizeNwSe => CursorIcon::NwseResize,
        CursorKind::ResizeNeSw => CursorIcon::NeswResize,
        CursorKind::Crosshair => CursorIcon::Crosshair,
        CursorKind::NotAllowed => CursorIcon::NotAllowed,
        CursorKind::Progress => CursorIcon::Progress,
    }
}

/// Converts `winit`'s `MouseScrollDelta` into logical `(dx, dy)` scroll deltas.
pub fn map_scroll_delta(delta: MouseScrollDelta, scale_factor: f32) -> (f32, f32) {
    let s = safe_scale(scale_factor);
    match delta {
        MouseScrollDelta::LineDelta(lx, ly) => (-lx * LINE_SCROLL_PX, -ly * LINE_SCROLL_PX),
        MouseScrollDelta::PixelDelta(p) => (-(p.x as f32) / s, -(p.y as f32) / s),
    }
}

/// Converts a `winit::event::Touch` into a scale-factor-aware [`UiEvent`].
pub fn map_touch_event(touch: Touch, scale_factor: f32) -> UiEvent {
    let pt = scale_physical_position(touch.location, scale_factor);
    match touch.phase {
        TouchPhase::Started => UiEvent::TouchStart {
            id: touch.id,
            x: pt.x,
            y: pt.y,
        },
        TouchPhase::Moved => UiEvent::TouchMove {
            id: touch.id,
            x: pt.x,
            y: pt.y,
        },
        TouchPhase::Ended => UiEvent::TouchEnd {
            id: touch.id,
            x: pt.x,
            y: pt.y,
        },
        TouchPhase::Cancelled => UiEvent::TouchCancel { id: touch.id },
    }
}

/// Maps a `winit` named key to [`vellum_core::NamedKey`].
pub const fn map_named_key(named: WinitNamedKey) -> Option<VellumNamedKey> {
    match named {
        WinitNamedKey::Enter => Some(VellumNamedKey::Enter),
        WinitNamedKey::Tab => Some(VellumNamedKey::Tab),
        WinitNamedKey::Space => Some(VellumNamedKey::Space),
        WinitNamedKey::Backspace => Some(VellumNamedKey::Backspace),
        WinitNamedKey::Delete => Some(VellumNamedKey::Delete),
        WinitNamedKey::Escape => Some(VellumNamedKey::Escape),
        WinitNamedKey::ArrowUp => Some(VellumNamedKey::ArrowUp),
        WinitNamedKey::ArrowDown => Some(VellumNamedKey::ArrowDown),
        WinitNamedKey::ArrowLeft => Some(VellumNamedKey::ArrowLeft),
        WinitNamedKey::ArrowRight => Some(VellumNamedKey::ArrowRight),
        WinitNamedKey::Home => Some(VellumNamedKey::Home),
        WinitNamedKey::End => Some(VellumNamedKey::End),
        WinitNamedKey::PageUp => Some(VellumNamedKey::PageUp),
        WinitNamedKey::PageDown => Some(VellumNamedKey::PageDown),
        WinitNamedKey::Insert => Some(VellumNamedKey::Insert),
        WinitNamedKey::F1 => Some(VellumNamedKey::F1),
        WinitNamedKey::F2 => Some(VellumNamedKey::F2),
        WinitNamedKey::F3 => Some(VellumNamedKey::F3),
        WinitNamedKey::F4 => Some(VellumNamedKey::F4),
        WinitNamedKey::F5 => Some(VellumNamedKey::F5),
        WinitNamedKey::F6 => Some(VellumNamedKey::F6),
        WinitNamedKey::F7 => Some(VellumNamedKey::F7),
        WinitNamedKey::F8 => Some(VellumNamedKey::F8),
        WinitNamedKey::F9 => Some(VellumNamedKey::F9),
        WinitNamedKey::F10 => Some(VellumNamedKey::F10),
        WinitNamedKey::F11 => Some(VellumNamedKey::F11),
        WinitNamedKey::F12 => Some(VellumNamedKey::F12),
        WinitNamedKey::GoBack => Some(VellumNamedKey::GoBack),
        WinitNamedKey::BrowserBack => Some(VellumNamedKey::BrowserBack),
        _ => None,
    }
}

/// Maps a `winit` logical key to [`vellum_core::Key`].
pub fn map_logical_key(key: &WinitKey) -> Option<VellumKey> {
    match key {
        WinitKey::Named(named) => map_named_key(*named).map(VellumKey::Named),
        WinitKey::Character(s) => match s.as_str() {
            "\n" | "\r" => Some(VellumKey::Named(VellumNamedKey::Enter)),
            "\t" => Some(VellumKey::Named(VellumNamedKey::Tab)),
            _ => Some(VellumKey::Character(s.to_string())),
        },
        WinitKey::Unidentified(_) | WinitKey::Dead(_) => None,
    }
}

/// Translates a `winit::event::KeyEvent` with active `mods` into a [`UiEvent`].
pub fn translate_key_event(key_ev: &KeyEvent, mods: Modifiers) -> Option<UiEvent> {
    translate_key_input(
        key_ev.state,
        &key_ev.logical_key,
        key_ev.text.as_deref(),
        mods,
    )
}

/// Translates raw keyboard event components into a [`UiEvent`].
///
/// Separated from [`translate_key_event`] so unit tests can exercise every platform quirk
/// deterministically without constructing `winit`'s opaque `KeyEvent` struct.
pub fn translate_key_input(
    state: ElementState,
    logical_key: &WinitKey,
    text: Option<&str>,
    mods: Modifiers,
) -> Option<UiEvent> {
    if state == ElementState::Released {
        return map_logical_key(logical_key).map(|key| UiEvent::KeyUp { key, mods });
    }

    match logical_key {
        WinitKey::Named(WinitNamedKey::GoBack) | WinitKey::Named(WinitNamedKey::BrowserBack) => {
            Some(UiEvent::BackRequested)
        }
        WinitKey::Named(WinitNamedKey::Space) => {
            if mods.logo || (mods.ctrl && !mods.alt) {
                Some(UiEvent::KeyDown {
                    key: VellumKey::Named(VellumNamedKey::Space),
                    mods,
                })
            } else if let Some(txt) = printable_text(text) {
                // Preserves dead-key + Space chars (~, ^, `, ´, ¨) on Nordic/French Windows layouts.
                Some(UiEvent::TextInput {
                    text: txt.to_string(),
                })
            } else if !mods.ctrl && !mods.alt {
                Some(UiEvent::TextInput {
                    text: String::from(" "),
                })
            } else {
                Some(UiEvent::KeyDown {
                    key: VellumKey::Named(VellumNamedKey::Space),
                    mods,
                })
            }
        }
        WinitKey::Named(named) => map_named_key(*named).map(|k| UiEvent::KeyDown {
            key: VellumKey::Named(k),
            mods,
        }),
        WinitKey::Character(s) => {
            if s.as_str() == "\n" || s.as_str() == "\r" {
                // iOS UIKeyInput::insertText emits "\n" for software keyboard Return.
                Some(UiEvent::KeyDown {
                    key: VellumKey::Named(VellumNamedKey::Enter),
                    mods,
                })
            } else if s.as_str() == "\t" {
                Some(UiEvent::KeyDown {
                    key: VellumKey::Named(VellumNamedKey::Tab),
                    mods,
                })
            } else if mods.logo || (mods.ctrl && !mods.alt) {
                Some(UiEvent::KeyDown {
                    key: VellumKey::Character(s.to_string()),
                    mods,
                })
            } else if let Some(txt) = printable_text(text) {
                // Handles normal typing AND French AZERTY AltGr chars (@, #, €, {, }, [, ], \, |)
                // on both Linux Wayland/X11 and Windows (where AltGr reports ctrl+alt).
                Some(UiEvent::TextInput {
                    text: txt.to_string(),
                })
            } else if !mods.ctrl
                && !mods.alt
                && !s.is_empty()
                && !s.chars().any(char::is_control)
            {
                Some(UiEvent::TextInput {
                    text: s.to_string(),
                })
            } else {
                Some(UiEvent::KeyDown {
                    key: VellumKey::Character(s.to_string()),
                    mods,
                })
            }
        }
        WinitKey::Unidentified(_) | WinitKey::Dead(_) => None,
    }
}

/// Translates a `winit::event::WindowEvent` into a normalized [`UiEvent`] using `ctx`.
///
/// Lifecycle/control events (`CloseRequested`, `RedrawRequested`, `ScaleFactorChanged`,
/// `Occluded`, etc.) return `None` because the host runner handles them directly.
pub fn translate_window_event(
    event: &WindowEvent,
    ctx: &WindowEventTranslationCtx,
) -> Option<UiEvent> {
    let scale = ctx.safe_scale();
    match event {
        WindowEvent::Resized(phys) => {
            if phys.width == 0 || phys.height == 0 {
                return None;
            }
            let size = scale_physical_size(*phys, scale);
            Some(UiEvent::Resized {
                width: size.width,
                height: size.height,
                scale_factor: scale,
            })
        }
        WindowEvent::Focused(focused) => Some(UiEvent::FocusChanged(*focused)),
        WindowEvent::ModifiersChanged(m) => Some(UiEvent::ModifiersChanged(map_modifiers(m.state()))),
        WindowEvent::CursorMoved { position, .. } => {
            let pt = scale_physical_position(*position, scale);
            Some(UiEvent::PointerMove { x: pt.x, y: pt.y })
        }
        WindowEvent::MouseInput { state, button, .. } => {
            let btn = map_mouse_button(*button)?;
            Some(match state {
                ElementState::Pressed => UiEvent::PointerDown {
                    x: ctx.pointer_x,
                    y: ctx.pointer_y,
                    button: btn,
                },
                ElementState::Released => UiEvent::PointerUp {
                    x: ctx.pointer_x,
                    y: ctx.pointer_y,
                    button: btn,
                },
            })
        }
        WindowEvent::Touch(touch) => Some(map_touch_event(*touch, scale)),
        WindowEvent::MouseWheel { delta, .. } => {
            let (dx, dy) = map_scroll_delta(*delta, scale);
            Some(UiEvent::Scroll { dx, dy })
        }
        WindowEvent::Ime(Ime::Commit(text)) => Some(UiEvent::TextInput { text: text.clone() }),
        WindowEvent::Ime(Ime::Preedit(text, _)) => Some(UiEvent::ImePreedit { text: text.clone() }),
        WindowEvent::KeyboardInput { event, .. } => translate_key_event(event, ctx.mods),
        WindowEvent::HoveredFile(path) => Some(UiEvent::FileHovered(path.clone())),
        WindowEvent::DroppedFile(path) => Some(UiEvent::FileDropped(path.clone())),
        WindowEvent::HoveredFileCancelled => Some(UiEvent::FileHoverCancelled),
        WindowEvent::ThemeChanged(theme) => Some(UiEvent::ThemeChanged(map_theme(*theme))),
        _ => None,
    }
}

fn printable_text(text: Option<&str>) -> Option<&str> {
    text.filter(|t| !t.is_empty() && !t.chars().any(char::is_control))
}

fn safe_scale(scale_factor: f32) -> f32 {
    if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor.max(0.5)
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn dead_key_plus_space_and_plain_space_preserved() {
        // Dead-key ^ + Space on Nordic/French Windows layout supplies text = Some("^")
        assert_eq!(
            translate_key_input(
                ElementState::Pressed,
                &WinitKey::Named(WinitNamedKey::Space),
                Some("^"),
                Modifiers::NONE,
            ),
            Some(UiEvent::TextInput { text: "^".into() })
        );
        // Dead-key ~ via AltGr + Space (ctrl+alt still held)
        let altgr = Modifiers {
            ctrl: true,
            alt: true,
            ..Modifiers::NONE
        };
        assert_eq!(
            translate_key_input(
                ElementState::Pressed,
                &WinitKey::Named(WinitNamedKey::Space),
                Some("~"),
                altgr,
            ),
            Some(UiEvent::TextInput { text: "~".into() })
        );
        // Plain Space with no text falls back to " "
        assert_eq!(
            translate_key_input(
                ElementState::Pressed,
                &WinitKey::Named(WinitNamedKey::Space),
                None,
                Modifiers::NONE,
            ),
            Some(UiEvent::TextInput { text: " ".into() })
        );
        // Ctrl+Space shortcut stays KeyDown instead of inserting whitespace
        let ctrl = Modifiers {
            ctrl: true,
            ..Modifiers::NONE
        };
        assert_eq!(
            translate_key_input(
                ElementState::Pressed,
                &WinitKey::Named(WinitNamedKey::Space),
                Some(" "),
                ctrl,
            ),
            Some(UiEvent::KeyDown {
                key: VellumKey::Named(VellumNamedKey::Space),
                mods: ctrl,
            })
        );
    }

    #[test]
    fn azerty_altgr_shortcuts_and_ios_return_handled_accurately() {
        let altgr = Modifiers {
            ctrl: true,
            alt: true,
            ..Modifiers::NONE
        };
        // Windows AZERTY AltGr + 0 -> '@' with ctrl=true, alt=true
        assert_eq!(
            translate_key_input(
                ElementState::Pressed,
                &WinitKey::Character("@".into()),
                Some("@"),
                altgr,
            ),
            Some(UiEvent::TextInput { text: "@".into() })
        );
        // AltGr + E -> '€'
        assert_eq!(
            translate_key_input(
                ElementState::Pressed,
                &WinitKey::Character("€".into()),
                Some("€"),
                altgr,
            ),
            Some(UiEvent::TextInput { text: "€".into() })
        );

        // Ctrl+C shortcut (ctrl=true, alt=false) emits KeyDown, never TextInput
        let ctrl = Modifiers {
            ctrl: true,
            ..Modifiers::NONE
        };
        assert_eq!(
            translate_key_input(
                ElementState::Pressed,
                &WinitKey::Character("c".into()),
                Some("\u{3}"),
                ctrl,
            ),
            Some(UiEvent::KeyDown {
                key: VellumKey::Character("c".into()),
                mods: ctrl,
            })
        );

        // Cmd+K shortcut (logo=true) emits KeyDown
        let logo = Modifiers {
            logo: true,
            ..Modifiers::NONE
        };
        assert_eq!(
            translate_key_input(
                ElementState::Pressed,
                &WinitKey::Character("k".into()),
                Some("k"),
                logo,
            ),
            Some(UiEvent::KeyDown {
                key: VellumKey::Character("k".into()),
                mods: logo,
            })
        );

        // iOS UIKeyInput::insertText emits "\n" for Return and "\t" for Tab
        assert_eq!(
            translate_key_input(
                ElementState::Pressed,
                &WinitKey::Character("\n".into()),
                Some("\n"),
                Modifiers::NONE,
            ),
            Some(UiEvent::KeyDown {
                key: VellumKey::Named(VellumNamedKey::Enter),
                mods: Modifiers::NONE,
            })
        );
        assert_eq!(
            translate_key_input(
                ElementState::Pressed,
                &WinitKey::Character("\t".into()),
                Some("\t"),
                Modifiers::NONE,
            ),
            Some(UiEvent::KeyDown {
                key: VellumKey::Named(VellumNamedKey::Tab),
                mods: Modifiers::NONE,
            })
        );

        // GoBack / BrowserBack -> BackRequested
        assert_eq!(
            translate_key_input(
                ElementState::Pressed,
                &WinitKey::Named(WinitNamedKey::GoBack),
                None,
                Modifiers::NONE,
            ),
            Some(UiEvent::BackRequested)
        );
        assert_eq!(
            translate_key_input(
                ElementState::Pressed,
                &WinitKey::Named(WinitNamedKey::BrowserBack),
                None,
                Modifiers::NONE,
            ),
            Some(UiEvent::BackRequested)
        );

        // Key release emits KeyUp
        assert_eq!(
            translate_key_input(
                ElementState::Released,
                &WinitKey::Named(WinitNamedKey::Escape),
                None,
                Modifiers::NONE,
            ),
            Some(UiEvent::KeyUp {
                key: VellumKey::Named(VellumNamedKey::Escape),
                mods: Modifiers::NONE,
            })
        );
    }

    #[test]
    fn dnd_theme_ime_scroll_and_scaled_window_events() {
        let ctx = WindowEventTranslationCtx {
            scale_factor: 2.0,
            pointer_x: 120.0,
            pointer_y: 80.0,
            mods: Modifiers::NONE,
        };

        // Native OS file drag-and-drop
        let sample = PathBuf::from("/tmp/vellum-drop.png");
        assert_eq!(
            translate_window_event(&WindowEvent::HoveredFile(sample.clone()), &ctx),
            Some(UiEvent::FileHovered(sample.clone()))
        );
        assert_eq!(
            translate_window_event(&WindowEvent::DroppedFile(sample.clone()), &ctx),
            Some(UiEvent::FileDropped(sample))
        );
        assert_eq!(
            translate_window_event(&WindowEvent::HoveredFileCancelled, &ctx),
            Some(UiEvent::FileHoverCancelled)
        );

        // OS ThemeChanged
        assert_eq!(
            translate_window_event(&WindowEvent::ThemeChanged(WinitTheme::Light), &ctx),
            Some(UiEvent::ThemeChanged(ColorScheme::Light))
        );
        assert_eq!(
            translate_window_event(&WindowEvent::ThemeChanged(WinitTheme::Dark), &ctx),
            Some(UiEvent::ThemeChanged(ColorScheme::Dark))
        );

        // Scale-factor-aware resize (0x0 minimized ignored)
        assert_eq!(
            translate_window_event(&WindowEvent::Resized(PhysicalSize::new(0, 0)), &ctx),
            None
        );
        assert_eq!(
            translate_window_event(&WindowEvent::Resized(PhysicalSize::new(2560, 1520)), &ctx),
            Some(UiEvent::Resized {
                width: 1280.0,
                height: 760.0,
                scale_factor: 2.0,
            })
        );

        // Scale-factor-aware scroll
        assert_eq!(
            map_scroll_delta(MouseScrollDelta::LineDelta(1.0, -2.0), 2.0),
            (-38.0, 76.0)
        );
        assert_eq!(
            map_scroll_delta(
                MouseScrollDelta::PixelDelta(PhysicalPosition::new(40.0, -20.0)),
                2.0
            ),
            (-20.0, 10.0)
        );

        // IME preedit & commit
        assert_eq!(
            translate_window_event(&WindowEvent::Ime(Ime::Preedit("nihon".into(), None)), &ctx),
            Some(UiEvent::ImePreedit {
                text: "nihon".into()
            })
        );
        assert_eq!(
            translate_window_event(&WindowEvent::Ime(Ime::Commit("日本".into())), &ctx),
            Some(UiEvent::TextInput {
                text: "日本".into()
            })
        );

        // Cursor mapping coverage
        assert_eq!(map_cursor(CursorKind::Pointer), CursorIcon::Pointer);
        assert_eq!(map_cursor(CursorKind::Text), CursorIcon::Text);
        assert_eq!(map_cursor(CursorKind::ResizeH), CursorIcon::EwResize);
        assert_eq!(map_cursor(CursorKind::NotAllowed), CursorIcon::NotAllowed);

        // Mouse buttons
        assert_eq!(map_mouse_button(WinitMouseButton::Back), Some(VellumMouseButton::Back));
        assert_eq!(map_mouse_button(WinitMouseButton::Forward), Some(VellumMouseButton::Forward));
        assert_eq!(map_mouse_button(WinitMouseButton::Other(9)), None);

        // Scale-factor-aware pointer, mouse input, touch phases, focus, and modifiers
        let dummy_dev = winit::event::DeviceId::dummy();
        assert_eq!(
            translate_window_event(
                &WindowEvent::CursorMoved {
                    device_id: dummy_dev,
                    position: PhysicalPosition::new(300.0, 150.0),
                },
                &ctx,
            ),
            Some(UiEvent::PointerMove { x: 150.0, y: 75.0 })
        );
        assert_eq!(
            translate_window_event(
                &WindowEvent::MouseInput {
                    device_id: dummy_dev,
                    state: ElementState::Pressed,
                    button: WinitMouseButton::Left,
                },
                &ctx,
            ),
            Some(UiEvent::PointerDown {
                x: 120.0,
                y: 80.0,
                button: VellumMouseButton::Left,
            })
        );
        assert_eq!(
            translate_window_event(
                &WindowEvent::MouseInput {
                    device_id: dummy_dev,
                    state: ElementState::Released,
                    button: WinitMouseButton::Right,
                },
                &ctx,
            ),
            Some(UiEvent::PointerUp {
                x: 120.0,
                y: 80.0,
                button: VellumMouseButton::Right,
            })
        );
        assert_eq!(
            translate_window_event(
                &WindowEvent::Touch(Touch {
                    device_id: dummy_dev,
                    phase: TouchPhase::Started,
                    location: PhysicalPosition::new(400.0, 600.0),
                    force: None,
                    id: 7,
                }),
                &ctx,
            ),
            Some(UiEvent::TouchStart {
                id: 7,
                x: 200.0,
                y: 300.0,
            })
        );
        assert_eq!(
            translate_window_event(
                &WindowEvent::Touch(Touch {
                    device_id: dummy_dev,
                    phase: TouchPhase::Cancelled,
                    location: PhysicalPosition::new(0.0, 0.0),
                    force: None,
                    id: 7,
                }),
                &ctx,
            ),
            Some(UiEvent::TouchCancel { id: 7 })
        );
        assert_eq!(
            translate_window_event(&WindowEvent::Focused(true), &ctx),
            Some(UiEvent::FocusChanged(true))
        );
        let mapped_mods = map_modifiers(ModifiersState::CONTROL | ModifiersState::SHIFT);
        assert!(mapped_mods.ctrl && mapped_mods.shift && !mapped_mods.alt && !mapped_mods.logo);
    }
}
