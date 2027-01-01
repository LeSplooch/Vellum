//! Viewport-clamped popover placement, context menu geometry, and themed modal backdrops.

use serde::{Deserialize, Serialize};
use vellum_core::{Point, Rect, Size};
use vellum_render::{DrawList, IconId};
use vellum_theme::{Elevation, Theme};

use crate::surface::{draw_divider, draw_panel_with_radii};

/// Default context menu width in logical pixels (matching Velvet parity spec).
pub const CONTEXT_MENU_WIDTH: f32 = 188.0;
/// Default context menu item row height in logical pixels.
pub const CONTEXT_MENU_ITEM_HEIGHT: f32 = 34.0;
/// Default inner padding around context menu item rows in logical pixels.
pub const CONTEXT_MENU_PADDING: f32 = 6.0;
/// Default context menu corner radius in logical pixels.
pub const CONTEXT_MENU_RADIUS: f32 = 16.0;
/// Vertical height reserved for a menu separator between groups.
pub const CONTEXT_MENU_SEPARATOR_HEIGHT: f32 = 9.0;
/// Default viewport safety margin when clamping context menus to screen edges.
pub const CONTEXT_MENU_VIEWPORT_MARGIN: f32 = 8.0;

/// Draws a full-alpha themed modal backdrop covering `viewport` using `theme.surfaces.overlay`.
pub fn draw_modal_backdrop(dl: &mut DrawList, theme: &Theme, viewport: Rect) {
    draw_modal_backdrop_alpha(dl, theme, viewport, 1.0);
}

/// Draws a themed modal backdrop covering `viewport` scaled by `alpha` (`0.0..=1.0`).
pub fn draw_modal_backdrop_alpha(dl: &mut DrawList, theme: &Theme, viewport: Rect, alpha: f32) {
    let a = alpha.clamp(0.0, 1.0);
    if viewport.is_empty() || a <= 0.001 {
        return;
    }
    let col = theme.surfaces.overlay.top.mul_alpha(a);
    dl.rect(viewport, col);
}

/// Preferred anchor-relative placement for a floating popover, menu, or tooltip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum PopoverPlacement {
    #[default]
    BottomStart,
    BottomEnd,
    TopStart,
    TopEnd,
    Right,
    Left,
}

/// Positions a popover of `size` relative to `anchor`, automatically flipping across the primary
/// axis when it would overflow `viewport` (inset by `margin`), then clamping strictly within margins.
pub fn clamp_popover_rect(
    anchor: Rect,
    size: Size,
    viewport: Rect,
    margin: f32,
    preferred: PopoverPlacement,
) -> Rect {
    clamp_popover_rect_with_offset(anchor, size, viewport, margin, 4.0, preferred)
}

/// Same as [`clamp_popover_rect`] with an explicit separation `offset` between `anchor` and popover.
pub fn clamp_popover_rect_with_offset(
    anchor: Rect,
    size: Size,
    viewport: Rect,
    margin: f32,
    offset: f32,
    preferred: PopoverPlacement,
) -> Rect {
    let m = margin.max(0.0);
    let gap = offset.max(0.0);
    let w = size.width.max(0.0);
    let h = size.height.max(0.0);

    let min_x = viewport.x + m;
    let max_x = (viewport.right() - m - w).max(min_x);
    let min_y = viewport.y + m;
    let max_y = (viewport.bottom() - m - h).max(min_y);

    let avail_below = (viewport.bottom() - m) - (anchor.bottom() + gap);
    let avail_above = (anchor.y - gap) - (viewport.y + m);
    let avail_right = (viewport.right() - m) - (anchor.right() + gap);
    let avail_left = (anchor.x - gap) - (viewport.x + m);

    let (raw_x, raw_y) = match preferred {
        PopoverPlacement::BottomStart => {
            let y = if avail_below >= h || avail_below >= avail_above {
                anchor.bottom() + gap
            } else {
                anchor.y - gap - h
            };
            let x = if anchor.x + w <= viewport.right() - m {
                anchor.x
            } else if anchor.right() - w >= min_x {
                anchor.right() - w
            } else {
                anchor.x
            };
            (x, y)
        }
        PopoverPlacement::BottomEnd => {
            let y = if avail_below >= h || avail_below >= avail_above {
                anchor.bottom() + gap
            } else {
                anchor.y - gap - h
            };
            let end_x = anchor.right() - w;
            let x = if end_x >= min_x {
                end_x
            } else if anchor.x + w <= viewport.right() - m {
                anchor.x
            } else {
                end_x
            };
            (x, y)
        }
        PopoverPlacement::TopStart => {
            let y = if avail_above >= h || avail_above >= avail_below {
                anchor.y - gap - h
            } else {
                anchor.bottom() + gap
            };
            let x = if anchor.x + w <= viewport.right() - m {
                anchor.x
            } else if anchor.right() - w >= min_x {
                anchor.right() - w
            } else {
                anchor.x
            };
            (x, y)
        }
        PopoverPlacement::TopEnd => {
            let y = if avail_above >= h || avail_above >= avail_below {
                anchor.y - gap - h
            } else {
                anchor.bottom() + gap
            };
            let end_x = anchor.right() - w;
            let x = if end_x >= min_x {
                end_x
            } else if anchor.x + w <= viewport.right() - m {
                anchor.x
            } else {
                end_x
            };
            (x, y)
        }
        PopoverPlacement::Right => {
            let x = if avail_right >= w || avail_right >= avail_left {
                anchor.right() + gap
            } else {
                anchor.x - gap - w
            };
            (x, anchor.y)
        }
        PopoverPlacement::Left => {
            let x = if avail_left >= w || avail_left >= avail_right {
                anchor.x - gap - w
            } else {
                anchor.right() + gap
            };
            (x, anchor.y)
        }
    };

    Rect::new(raw_x.clamp(min_x, max_x), raw_y.clamp(min_y, max_y), w, h)
}

/// Declarative item description for a context menu or dropdown menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextMenuItem {
    pub id: String,
    pub label: String,
    pub icon: Option<IconId>,
    pub shortcut: Option<String>,
    pub danger: bool,
    pub disabled: bool,
    pub separator_after: bool,
}

impl ContextMenuItem {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            shortcut: None,
            danger: false,
            disabled: false,
            separator_after: false,
        }
    }

    pub fn with_icon(mut self, icon: impl Into<IconId>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn with_shortcut(mut self, shortcut: impl Into<String>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    pub fn with_danger(mut self, danger: bool) -> Self {
        self.danger = danger;
        self
    }

    pub fn with_disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn with_separator_after(mut self, separator_after: bool) -> Self {
        self.separator_after = separator_after;
        self
    }
}

/// Computes the viewport-clamped container [`Rect`] and per-item row [`Rect`]s for a context menu
/// anchored at `anchor_point` (`w = 188`, `item_h = 34`, `pad = 6`, `r = 16`).
pub fn layout_context_menu(
    anchor_point: Point,
    items: &[ContextMenuItem],
    viewport: Rect,
) -> (Rect, Vec<Rect>) {
    let w = CONTEXT_MENU_WIDTH;
    let item_h = CONTEXT_MENU_ITEM_HEIGHT;
    let pad = CONTEXT_MENU_PADDING;

    let sep_count = items
        .iter()
        .enumerate()
        .filter(|(i, item)| item.separator_after && i + 1 < items.len())
        .count();
    let h = pad * 2.0
        + items.len() as f32 * item_h
        + sep_count as f32 * CONTEXT_MENU_SEPARATOR_HEIGHT;

    let anchor = Rect::new(anchor_point.x, anchor_point.y, 0.0, 0.0);
    let menu_rect = clamp_popover_rect_with_offset(
        anchor,
        Size::new(w, h),
        viewport,
        CONTEXT_MENU_VIEWPORT_MARGIN,
        0.0,
        PopoverPlacement::BottomStart,
    );

    let mut rects = Vec::with_capacity(items.len());
    let mut cy = menu_rect.y + pad;
    let row_w = (menu_rect.w - pad * 2.0).max(0.0);
    for (i, item) in items.iter().enumerate() {
        rects.push(Rect::new(menu_rect.x + pad, cy, row_w, item_h));
        cy += item_h;
        if item.separator_after && i + 1 < items.len() {
            cy += CONTEXT_MENU_SEPARATOR_HEIGHT;
        }
    }

    (menu_rect, rects)
}

/// Draws the pure-SDF context menu surface, hovered row highlight pill, and group separators
/// (text/icon layers are painted on top by higher-level widgets).
pub fn draw_context_menu_surface(
    dl: &mut DrawList,
    theme: &Theme,
    menu_rect: Rect,
    item_rects: &[Rect],
    items: &[ContextMenuItem],
    hovered_idx: Option<usize>,
) {
    let radius = theme.radii.menu.min(CONTEXT_MENU_RADIUS);
    draw_panel_with_radii(
        dl,
        theme,
        menu_rect,
        Elevation::Z3Elevated,
        radius,
        Some(theme.palette.glow_secondary),
    );

    for (i, (item, &ir)) in items.iter().zip(item_rects.iter()).enumerate() {
        if hovered_idx == Some(i) && !item.disabled {
            let hover_fill = if item.danger {
                theme.palette.danger_surface
            } else {
                theme.surfaces.button_hover.top
            };
            let item_r = theme.radii.control.min(10.0);
            dl.round_rect(ir, item_r, hover_fill);
        }
        if item.separator_after && i + 1 < items.len() {
            let sep_rect = Rect::new(
                ir.x + 6.0,
                ir.bottom(),
                (ir.w - 12.0).max(0.0),
                CONTEXT_MENU_SEPARATOR_HEIGHT,
            );
            draw_divider(dl, theme, sep_rect, false);
        }
    }
}
