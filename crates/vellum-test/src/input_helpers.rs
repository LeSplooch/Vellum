//! Synthetic [`vellum_core::UiEvent`] script builder and standalone input event generators
//! for deterministic headless UI testing.

use std::path::PathBuf;

use vellum_core::{ColorScheme, Key, Modifiers, MouseButton, Point, UiEvent};

/// Moves the pointer to logical coordinates `(x, y)`.
pub fn move_to(x: f32, y: f32) -> Vec<UiEvent> {
    vec![UiEvent::PointerMove { x, y }]
}

/// Moves the pointer to `(x, y)` and performs a left mouse button press + release.
pub fn click(x: f32, y: f32) -> Vec<UiEvent> {
    vec![
        UiEvent::PointerMove { x, y },
        UiEvent::PointerDown {
            x,
            y,
            button: MouseButton::Left,
        },
        UiEvent::PointerUp {
            x,
            y,
            button: MouseButton::Left,
        },
    ]
}

/// Moves the pointer to `(x, y)` and performs a right mouse button press + release.
pub fn right_click(x: f32, y: f32) -> Vec<UiEvent> {
    vec![
        UiEvent::PointerMove { x, y },
        UiEvent::PointerDown {
            x,
            y,
            button: MouseButton::Right,
        },
        UiEvent::PointerUp {
            x,
            y,
            button: MouseButton::Right,
        },
    ]
}

/// Moves the pointer to `(x, y)` and performs two consecutive left clicks.
pub fn double_click(x: f32, y: f32) -> Vec<UiEvent> {
    vec![
        UiEvent::PointerMove { x, y },
        UiEvent::PointerDown {
            x,
            y,
            button: MouseButton::Left,
        },
        UiEvent::PointerUp {
            x,
            y,
            button: MouseButton::Left,
        },
        UiEvent::PointerDown {
            x,
            y,
            button: MouseButton::Left,
        },
        UiEvent::PointerUp {
            x,
            y,
            button: MouseButton::Left,
        },
    ]
}

/// Drags with the left mouse button from `from` to `to` across `steps.max(1)` interpolated moves.
pub fn drag(from: impl Into<Point>, to: impl Into<Point>, steps: usize) -> Vec<UiEvent> {
    let start = from.into();
    let end = to.into();
    let steps = steps.max(1);
    let mut events = Vec::with_capacity(steps + 3);
    events.push(UiEvent::PointerMove {
        x: start.x,
        y: start.y,
    });
    events.push(UiEvent::PointerDown {
        x: start.x,
        y: start.y,
        button: MouseButton::Left,
    });
    for step in 1..=steps {
        let t = step as f32 / steps as f32;
        let pt = start.lerp(end, t);
        events.push(UiEvent::PointerMove { x: pt.x, y: pt.y });
    }
    events.push(UiEvent::PointerUp {
        x: end.x,
        y: end.y,
        button: MouseButton::Left,
    });
    events
}

/// Emits a scroll wheel / trackpad delta `(dx, dy)` in logical pixels.
pub fn scroll(dx: f32, dy: f32) -> Vec<UiEvent> {
    vec![UiEvent::Scroll { dx, dy }]
}

/// Emits a committed [`UiEvent::TextInput`] event for `text` (empty if `text` is empty).
pub fn type_text(text: &str) -> Vec<UiEvent> {
    if text.is_empty() {
        Vec::new()
    } else {
        vec![UiEvent::TextInput {
            text: text.to_string(),
        }]
    }
}

/// Emits a key press (`KeyDown` followed by `KeyUp`), bracketing with `ModifiersChanged`
/// when `mods.any()` so [`vellum_core::InputState::mods`] stays synchronized.
pub fn press_key(key: impl Into<Key>, mods: Modifiers) -> Vec<UiEvent> {
    let key = key.into();
    if mods.any() {
        vec![
            UiEvent::ModifiersChanged(mods),
            UiEvent::KeyDown {
                key: key.clone(),
                mods,
            },
            UiEvent::KeyUp { key, mods },
            UiEvent::ModifiersChanged(Modifiers::NONE),
        ]
    } else {
        vec![
            UiEvent::KeyDown {
                key: key.clone(),
                mods,
            },
            UiEvent::KeyUp { key, mods },
        ]
    }
}

/// Emits a native file drop event for `path`.
pub fn drop_file(path: impl Into<PathBuf>) -> Vec<UiEvent> {
    vec![UiEvent::FileDropped(path.into())]
}

/// Emits a native file drag-hover event for `path`.
pub fn hover_file(path: impl Into<PathBuf>) -> Vec<UiEvent> {
    vec![UiEvent::FileHovered(path.into())]
}

/// Emits a native file drag-hover cancellation event.
pub fn cancel_file_hover() -> Vec<UiEvent> {
    vec![UiEvent::FileHoverCancelled]
}

/// Emits an OS/system color scheme change event.
pub fn change_theme(scheme: ColorScheme) -> Vec<UiEvent> {
    vec![UiEvent::ThemeChanged(scheme)]
}

/// Emits a logical window resize event `(w, h)` at scale factor `1.0`.
pub fn resize_event(w: f32, h: f32) -> Vec<UiEvent> {
    resize_event_scaled(w, h, 1.0)
}

/// Emits a logical window resize event `(w, h)` with an explicit `scale_factor`.
pub fn resize_event_scaled(w: f32, h: f32, scale_factor: f32) -> Vec<UiEvent> {
    vec![UiEvent::Resized {
        width: w,
        height: h,
        scale_factor,
    }]
}

/// Fluent builder for composing sequences of synthetic [`UiEvent`]s.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputScript {
    events: Vec<UiEvent>,
}

impl InputScript {
    /// Creates an empty [`InputScript`].
    pub fn new() -> Self {
        Self { events: Vec::new() }
    }

    pub fn move_to(mut self, x: f32, y: f32) -> Self {
        self.events.extend(move_to(x, y));
        self
    }

    pub fn click(mut self, x: f32, y: f32) -> Self {
        self.events.extend(click(x, y));
        self
    }

    pub fn right_click(mut self, x: f32, y: f32) -> Self {
        self.events.extend(right_click(x, y));
        self
    }

    pub fn double_click(mut self, x: f32, y: f32) -> Self {
        self.events.extend(double_click(x, y));
        self
    }

    pub fn drag(mut self, from: impl Into<Point>, to: impl Into<Point>, steps: usize) -> Self {
        self.events.extend(drag(from, to, steps));
        self
    }

    pub fn scroll(mut self, dx: f32, dy: f32) -> Self {
        self.events.extend(scroll(dx, dy));
        self
    }

    pub fn type_text(mut self, text: &str) -> Self {
        self.events.extend(type_text(text));
        self
    }

    pub fn press_key(mut self, key: impl Into<Key>, mods: Modifiers) -> Self {
        self.events.extend(press_key(key, mods));
        self
    }

    pub fn drop_file(mut self, path: impl Into<PathBuf>) -> Self {
        self.events.extend(drop_file(path));
        self
    }

    pub fn hover_file(mut self, path: impl Into<PathBuf>) -> Self {
        self.events.extend(hover_file(path));
        self
    }

    pub fn cancel_file_hover(mut self) -> Self {
        self.events.extend(cancel_file_hover());
        self
    }

    pub fn change_theme(mut self, scheme: ColorScheme) -> Self {
        self.events.extend(change_theme(scheme));
        self
    }

    pub fn resize_event(mut self, w: f32, h: f32) -> Self {
        self.events.extend(resize_event(w, h));
        self
    }

    pub fn resize_event_scaled(mut self, w: f32, h: f32, scale_factor: f32) -> Self {
        self.events.extend(resize_event_scaled(w, h, scale_factor));
        self
    }

    /// Appends a single raw [`UiEvent`].
    pub fn push(mut self, event: UiEvent) -> Self {
        self.events.push(event);
        self
    }

    /// Appends an arbitrary iterator of [`UiEvent`]s.
    pub fn extend(mut self, events: impl IntoIterator<Item = UiEvent>) -> Self {
        self.events.extend(events);
        self
    }

    /// Consumes this builder and returns the accumulated `Vec<UiEvent>`.
    pub fn build(self) -> Vec<UiEvent> {
        self.events
    }

    /// Borrows the accumulated events as a slice.
    #[inline]
    pub fn as_slice(&self) -> &[UiEvent] {
        &self.events
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.events.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }
}

impl From<InputScript> for Vec<UiEvent> {
    fn from(script: InputScript) -> Self {
        script.events
    }
}

impl AsRef<[UiEvent]> for InputScript {
    fn as_ref(&self) -> &[UiEvent] {
        &self.events
    }
}
