//! Resizable horizontal & vertical split-pane layout, drag interaction, min-bound enforcement,
//! optional collapse support, and themed grab-handle divider rendering.

use serde::{Deserialize, Serialize};
use vellum_core::{CursorKind, MouseButton, Rect, UiEvent};
use vellum_render::DrawList;
use vellum_theme::Theme;

use crate::surface::theme_hairline_color;

/// Orientation of a [`SplitPane`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum SplitDirection {
    /// Side-by-side panes separated by a vertical draggable divider (`CursorKind::ResizeH`).
    #[default]
    Horizontal,
    /// Stacked top/bottom panes separated by a horizontal draggable divider (`CursorKind::ResizeV`).
    Vertical,
}

/// Configuration for [`SplitPane`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SplitPaneConfig {
    pub direction: SplitDirection,
    pub min_first: f32,
    pub min_second: f32,
    pub divider_thickness: f32,
    pub hit_slop: f32,
    pub collapsible: bool,
}

impl Default for SplitPaneConfig {
    fn default() -> Self {
        Self {
            direction: SplitDirection::Horizontal,
            min_first: 120.0,
            min_second: 120.0,
            divider_thickness: 6.0,
            hit_slop: 3.0,
            collapsible: false,
        }
    }
}

impl SplitPaneConfig {
    pub fn horizontal(min_first: f32, min_second: f32) -> Self {
        Self {
            direction: SplitDirection::Horizontal,
            min_first,
            min_second,
            ..Self::default()
        }
    }

    pub fn vertical(min_first: f32, min_second: f32) -> Self {
        Self {
            direction: SplitDirection::Vertical,
            min_first,
            min_second,
            ..Self::default()
        }
    }

    pub fn with_divider_thickness(mut self, thickness: f32) -> Self {
        self.divider_thickness = thickness.max(1.0);
        self
    }

    pub fn with_collapsible(mut self, collapsible: bool) -> Self {
        self.collapsible = collapsible;
        self
    }
}

/// Persistent interactive state for a [`SplitPane`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SplitPaneState {
    pub ratio: f32,
    pub dragging: bool,
    pub hovered: bool,
    pub collapsed_first: bool,
    pub collapsed_second: bool,
    drag_grab_offset: f32,
}

impl Default for SplitPaneState {
    fn default() -> Self {
        Self::new(0.5)
    }
}

impl SplitPaneState {
    pub fn new(ratio: f32) -> Self {
        Self {
            ratio: ratio.clamp(0.0, 1.0),
            dragging: false,
            hovered: false,
            collapsed_first: false,
            collapsed_second: false,
            drag_grab_offset: 0.0,
        }
    }

    pub fn set_ratio(&mut self, ratio: f32) {
        self.ratio = ratio.clamp(0.0, 1.0);
        self.collapsed_first = false;
        self.collapsed_second = false;
    }
}

/// Computed rectangles for the first pane, draggable divider, and second pane.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplitPaneRects {
    pub first: Rect,
    pub divider: Rect,
    pub second: Rect,
}

/// Stateless layout, event handler, and divider renderer for resizable split panes.
pub struct SplitPane;

impl SplitPane {
    /// Splits `bounds` into `first`, `divider`, and `second` rectangles while strictly honoring
    /// `config.min_first`, `config.min_second`, and optional collapse flags.
    pub fn layout(
        bounds: Rect,
        config: &SplitPaneConfig,
        state: &SplitPaneState,
    ) -> SplitPaneRects {
        let total = match config.direction {
            SplitDirection::Horizontal => bounds.w.max(0.0),
            SplitDirection::Vertical => bounds.h.max(0.0),
        };
        let div_t = config.divider_thickness.max(1.0).min(total);
        let avail = (total - div_t).max(0.0);

        let min_a = config.min_first.max(0.0);
        let min_b = config.min_second.max(0.0);

        let first_len = if config.collapsible && state.collapsed_first {
            0.0
        } else if config.collapsible && state.collapsed_second {
            avail
        } else if min_a + min_b <= avail {
            (avail * state.ratio.clamp(0.0, 1.0)).clamp(min_a, avail - min_b)
        } else if min_a + min_b > 0.0 {
            // Bounds are narrower than min_first + min_second: preserve relative minimum weights.
            avail * (min_a / (min_a + min_b))
        } else {
            avail * state.ratio.clamp(0.0, 1.0)
        };
        let second_len = (avail - first_len).max(0.0);

        match config.direction {
            SplitDirection::Horizontal => SplitPaneRects {
                first: Rect::new(bounds.x, bounds.y, first_len, bounds.h),
                divider: Rect::new(bounds.x + first_len, bounds.y, div_t, bounds.h),
                second: Rect::new(bounds.x + first_len + div_t, bounds.y, second_len, bounds.h),
            },
            SplitDirection::Vertical => SplitPaneRects {
                first: Rect::new(bounds.x, bounds.y, bounds.w, first_len),
                divider: Rect::new(bounds.x, bounds.y + first_len, bounds.w, div_t),
                second: Rect::new(bounds.x, bounds.y + first_len + div_t, bounds.w, second_len),
            },
        }
    }

    /// Processes pointer hover and drag events against the divider, enforcing min bounds and
    /// returning the appropriate [`CursorKind`] (`ResizeH`, `ResizeV`, or `Default`).
    pub fn handle_event(
        event: &UiEvent,
        bounds: Rect,
        config: &SplitPaneConfig,
        state: &mut SplitPaneState,
    ) -> CursorKind {
        let rects = Self::layout(bounds, config, state);
        let slop = config.hit_slop.max(0.0);
        let hit_rect = match config.direction {
            SplitDirection::Horizontal => rects.divider.inset_xy(-slop, 0.0),
            SplitDirection::Vertical => rects.divider.inset_xy(0.0, -slop),
        };

        let resize_cursor = match config.direction {
            SplitDirection::Horizontal => CursorKind::ResizeH,
            SplitDirection::Vertical => CursorKind::ResizeV,
        };

        match event {
            UiEvent::PointerMove { x, y } => {
                state.hovered = hit_rect.contains(*x, *y);
                if state.dragging {
                    let (origin, total, pointer_axis) = match config.direction {
                        SplitDirection::Horizontal => (bounds.x, bounds.w.max(0.0), *x),
                        SplitDirection::Vertical => (bounds.y, bounds.h.max(0.0), *y),
                    };
                    let div_t = config.divider_thickness.max(1.0).min(total);
                    let avail = (total - div_t).max(0.0);
                    if avail > 0.0 {
                        let raw_first = pointer_axis - origin - state.drag_grab_offset;
                        let min_a = config.min_first.max(0.0);
                        let min_b = config.min_second.max(0.0);

                        if config.collapsible && min_a > 0.0 && raw_first < min_a * 0.5 {
                            state.collapsed_first = true;
                            state.collapsed_second = false;
                            state.ratio = 0.0;
                        } else if config.collapsible
                            && min_b > 0.0
                            && (avail - raw_first) < min_b * 0.5
                        {
                            state.collapsed_first = false;
                            state.collapsed_second = true;
                            state.ratio = 1.0;
                        } else {
                            state.collapsed_first = false;
                            state.collapsed_second = false;
                            let clamped = if min_a + min_b <= avail {
                                raw_first.clamp(min_a, avail - min_b)
                            } else {
                                raw_first.clamp(0.0, avail)
                            };
                            state.ratio = (clamped / avail).clamp(0.0, 1.0);
                        }
                    }
                }
            }
            UiEvent::PointerDown {
                x,
                y,
                button: MouseButton::Left,
            } => {
                if hit_rect.contains(*x, *y) {
                    state.dragging = true;
                    state.hovered = true;
                    state.drag_grab_offset = match config.direction {
                        SplitDirection::Horizontal => *x - rects.divider.x,
                        SplitDirection::Vertical => *y - rects.divider.y,
                    };
                }
            }
            UiEvent::PointerUp {
                x,
                y,
                button: MouseButton::Left,
            } => {
                state.dragging = false;
                state.hovered = hit_rect.contains(*x, *y);
            }
            _ => {}
        }

        if state.dragging || state.hovered {
            resize_cursor
        } else {
            CursorKind::Default
        }
    }

    /// Renders a themed split-pane divider hairline and centered tactile grab handle.
    pub fn draw_divider(
        dl: &mut DrawList,
        theme: &Theme,
        rects: SplitPaneRects,
        state: &SplitPaneState,
    ) {
        let div = rects.divider;
        if div.is_empty() {
            return;
        }
        let vertical_bar = div.h >= div.w;

        let line_color = if state.dragging {
            theme.palette.primary
        } else if state.hovered {
            theme.palette.primary.lerp(theme.palette.ink_muted, 0.4)
        } else {
            theme_hairline_color(theme)
        };

        let line_thickness: f32 = if state.dragging || state.hovered {
            2.0
        } else if theme.scheme.is_high_contrast() {
            1.5
        } else {
            1.0
        };

        let line_rect = if vertical_bar {
            let t = line_thickness.min(div.w);
            Rect::new(div.x + (div.w - t) * 0.5, div.y, t, div.h)
        } else {
            let t = line_thickness.min(div.h);
            Rect::new(div.x, div.y + (div.h - t) * 0.5, div.w, t)
        };
        dl.rect(line_rect, line_color);

        // Centered tactile pill grip handle
        let handle_color = if state.dragging {
            theme.palette.primary
        } else if state.hovered {
            theme.surfaces.scrollbar_thumb_hover.top
        } else {
            theme.surfaces.scrollbar_thumb.top
        };

        let grip_rect = if vertical_bar {
            let gw = (div.w * 0.55).clamp(2.5, 4.0).min(div.w);
            let gh = (div.h * 0.22).clamp(16.0, 36.0).min(div.h);
            Rect::new(
                div.x + (div.w - gw) * 0.5,
                div.y + (div.h - gh) * 0.5,
                gw,
                gh,
            )
        } else {
            let gw = (div.w * 0.22).clamp(16.0, 36.0).min(div.w);
            let gh = (div.h * 0.55).clamp(2.5, 4.0).min(div.h);
            Rect::new(
                div.x + (div.w - gw) * 0.5,
                div.y + (div.h - gh) * 0.5,
                gw,
                gh,
            )
        };
        let grip_r = theme.radii.pill.min(grip_rect.w.min(grip_rect.h) * 0.5);
        dl.round_rect(grip_rect, grip_r, handle_color);
    }
}
