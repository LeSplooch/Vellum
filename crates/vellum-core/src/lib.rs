//! `vellum-core`: foundational geometry, color, responsive viewport, input, focus,
//! and semantic accessibility primitives for the Vellum GPU UI framework.

pub mod a11y;
pub mod color;
pub mod focus;
pub mod geometry;
pub mod input;
pub mod viewport;

pub use a11y::{A11yNode, A11yRole, A11yTree};
pub use color::{Color, ColorParseError, ColorScheme};
pub use focus::{FocusId, FocusManager};
pub use geometry::{CornerRadii, Edges, Point, Rect, Size};
pub use input::{CursorKind, InputState, Key, Modifiers, MouseButton, NamedKey, UiEvent};
pub use viewport::{ViewportBreakpoints, ViewportClass};
