//! Momentum scroll container layout, interactive scrollbar dragging, jump-to-bottom threshold,
//! and 100% theme-driven scrollbar rendering.

use serde::{Deserialize, Serialize};
use vellum_anim::MomentumScroll;
use vellum_core::{Edges, MouseButton, Rect, UiEvent};
use vellum_render::DrawList;
use vellum_theme::Theme;

use crate::surface::draw_surface_style;

/// Default distance from the bottom (in logical dp) beyond which a jump-to-bottom FAB is shown.
pub const DEFAULT_JUMP_FAB_THRESHOLD: f32 = 96.0;

/// Configuration for [`ScrollArea`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ScrollAreaConfig {
    pub show_scrollbar: bool,
    pub scrollbar_width: f32,
    pub scrollbar_min_thumb: f32,
    pub scrollbar_margin: f32,
    pub sticky_to_bottom: bool,
    pub rubber_band: bool,
    pub padding: Edges,
    pub jump_fab_threshold: f32,
}

impl Default for ScrollAreaConfig {
    fn default() -> Self {
        Self {
            show_scrollbar: true,
            scrollbar_width: 6.0,
            scrollbar_min_thumb: 28.0,
            scrollbar_margin: 3.0,
            sticky_to_bottom: false,
            rubber_band: true,
            padding: Edges::ZERO,
            jump_fab_threshold: DEFAULT_JUMP_FAB_THRESHOLD,
        }
    }
}

impl ScrollAreaConfig {
    /// Preset for live feeds and chat transcripts that stay pinned to the bottom on new entries.
    pub fn sticky_bottom() -> Self {
        Self {
            sticky_to_bottom: true,
            ..Self::default()
        }
    }

    pub fn with_sticky_to_bottom(mut self, sticky: bool) -> Self {
        self.sticky_to_bottom = sticky;
        self
    }

    pub fn with_rubber_band(mut self, rubber_band: bool) -> Self {
        self.rubber_band = rubber_band;
        self
    }

    pub fn with_show_scrollbar(mut self, show: bool) -> Self {
        self.show_scrollbar = show;
        self
    }

    pub fn with_scrollbar_width(mut self, width: f32) -> Self {
        self.scrollbar_width = width;
        self
    }

    pub fn with_scrollbar_margin(mut self, margin: f32) -> Self {
        self.scrollbar_margin = margin;
        self
    }

    pub fn with_scrollbar_min_thumb(mut self, min_thumb: f32) -> Self {
        self.scrollbar_min_thumb = min_thumb;
        self
    }

    pub fn with_padding(mut self, padding: Edges) -> Self {
        self.padding = padding;
        self
    }
}

/// Persistent scroll physics and scrollbar pointer-interaction state.
#[derive(Debug, Clone)]
pub struct ScrollAreaState {
    pub scroll: MomentumScroll,
    pub scrollbar_hovered: bool,
    pub scrollbar_dragging: bool,
    pub pointer_inside: bool,
    drag_grab_offset_y: f32,
    active_touch_id: Option<u64>,
    last_touch_y: f32,
    last_touch_delta: f32,
}

impl Default for ScrollAreaState {
    fn default() -> Self {
        Self::top_anchored()
    }
}

impl ScrollAreaState {
    pub fn new() -> Self {
        Self::top_anchored()
    }

    pub fn top_anchored() -> Self {
        Self {
            scroll: MomentumScroll::top_anchored(),
            scrollbar_hovered: false,
            scrollbar_dragging: false,
            pointer_inside: false,
            drag_grab_offset_y: 0.0,
            active_touch_id: None,
            last_touch_y: 0.0,
            last_touch_delta: 0.0,
        }
    }

    pub fn sticky_bottom() -> Self {
        Self {
            scroll: MomentumScroll::sticky_bottom(),
            ..Self::top_anchored()
        }
    }

    pub fn from_config(config: &ScrollAreaConfig) -> Self {
        Self {
            scroll: MomentumScroll::default()
                .with_sticky_to_bottom(config.sticky_to_bottom)
                .with_rubber_band(config.rubber_band),
            ..Self::top_anchored()
        }
    }

    pub fn step(&mut self, dt: f32) -> bool {
        self.scroll.step(dt)
    }

    pub fn scroll_by(&mut self, delta_y: f32) {
        self.scroll.scroll_by(delta_y);
    }

    pub fn scroll_to_bottom(&mut self) {
        self.scroll.scroll_to_bottom();
    }

    pub fn scroll_to_top(&mut self) {
        self.scroll.reset_top();
    }

    pub fn offset(&self) -> f32 {
        self.scroll.offset
    }

    pub fn max_offset(&self) -> f32 {
        self.scroll.max_offset()
    }

    pub fn distance_from_bottom(&self) -> f32 {
        self.scroll.distance_from_bottom()
    }

    pub fn show_jump_fab(&self) -> bool {
        self.scroll.distance_from_bottom() > DEFAULT_JUMP_FAB_THRESHOLD
    }
}

/// Computed per-frame layout geometry for a [`ScrollArea`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollAreaLayout {
    pub viewport: Rect,
    pub content_rect: Rect,
    pub track_rect: Rect,
    pub thumb_rect: Option<Rect>,
    pub show_jump_fab: bool,
    pub scrollable: bool,
}

/// Stateless layout, event-handling, and scrollbar-rendering operations for scrollable regions.
pub struct ScrollArea;

impl ScrollArea {
    /// Updates `state`'s scroll bounds and computes viewport, content, track, thumb, and FAB flags.
    pub fn layout(
        viewport: Rect,
        content_height: f32,
        config: &ScrollAreaConfig,
        state: &mut ScrollAreaState,
    ) -> ScrollAreaLayout {
        state.scroll.sticky_to_bottom = config.sticky_to_bottom;
        if !config.sticky_to_bottom {
            state.scroll.pinned_to_bottom = false;
        }
        state.scroll.rubber_band = config.rubber_band;
        if !config.rubber_band {
            state.scroll.overscroll = 0.0;
        }

        let content_rect = viewport.inset_edges(config.padding);
        let safe_content_h = content_height.max(0.0);
        state.scroll.update_bounds(safe_content_h, content_rect.h);

        let margin = config.scrollbar_margin.max(0.0);
        let bar_w = config.scrollbar_width.max(2.0).min(viewport.w);
        let track_h = (viewport.h - margin * 2.0).max(0.0);
        let track_rect = Rect::new(
            (viewport.right() - margin - bar_w).max(viewport.x),
            viewport.y + margin,
            bar_w,
            track_h,
        );

        let max_off = state.scroll.max_offset();
        let scrollable = max_off > 0.5 && safe_content_h > content_rect.h + 0.5;
        let thumb_rect = if config.show_scrollbar && scrollable && track_h > 1.0 {
            let visible_ratio = (content_rect.h / safe_content_h.max(1.0)).clamp(0.0, 1.0);
            let min_thumb = config.scrollbar_min_thumb.max(4.0).min(track_h);
            let thumb_h = (track_h * visible_ratio).clamp(min_thumb, track_h);
            let frac = (state.scroll.offset / max_off.max(1e-4)).clamp(0.0, 1.0);
            let thumb_y = track_rect.y + (track_h - thumb_h) * frac;
            Some(Rect::new(track_rect.x, thumb_y, track_rect.w, thumb_h))
        } else {
            None
        };

        let show_jump_fab =
            scrollable && state.scroll.distance_from_bottom() > config.jump_fab_threshold;

        ScrollAreaLayout {
            viewport,
            content_rect,
            track_rect,
            thumb_rect,
            show_jump_fab,
            scrollable,
        }
    }

    /// Processes pointer, wheel, and touch scroll events. Returns `true` if the scroll area consumed the event.
    pub fn handle_event(
        event: &UiEvent,
        layout: &ScrollAreaLayout,
        config: &ScrollAreaConfig,
        state: &mut ScrollAreaState,
    ) -> bool {
        let track_hit = layout.track_rect.inset_xy(-3.0, 0.0);
        match event {
            UiEvent::PointerMove { x, y } => {
                state.pointer_inside = layout.viewport.contains(*x, *y);
                if state.scrollbar_dragging {
                    if let Some(thumb) = layout.thumb_rect {
                        let travel = (layout.track_rect.h - thumb.h).max(1.0);
                        let target_top = *y - state.drag_grab_offset_y;
                        let frac = ((target_top - layout.track_rect.y) / travel).clamp(0.0, 1.0);
                        let max_off = state.scroll.max_offset();
                        state.scroll.cancel_smooth_scroll();
                        state.scroll.velocity = 0.0;
                        state.scroll.overscroll = 0.0;
                        state.scroll.offset = frac * max_off;
                        state.scroll.pinned_to_bottom =
                            config.sticky_to_bottom && state.scroll.is_near_bottom(24.0);
                        return true;
                    }
                    state.scrollbar_dragging = false;
                }
                state.scrollbar_hovered =
                    layout.thumb_rect.is_some() && track_hit.contains(*x, *y);
                false
            }
            UiEvent::PointerDown {
                x,
                y,
                button: MouseButton::Left,
            } => {
                state.pointer_inside = layout.viewport.contains(*x, *y);
                if let Some(thumb) = layout.thumb_rect {
                    let thumb_hit = thumb.inset_xy(-3.0, 0.0);
                    if thumb_hit.contains(*x, *y) {
                        state.scrollbar_dragging = true;
                        state.scrollbar_hovered = true;
                        state.drag_grab_offset_y = *y - thumb.y;
                        state.scroll.cancel_smooth_scroll();
                        state.scroll.velocity = 0.0;
                        return true;
                    }
                    if track_hit.contains(*x, *y) {
                        // Click on track jumps thumb center to pointer and begins dragging.
                        let travel = (layout.track_rect.h - thumb.h).max(1.0);
                        let frac = ((*y - thumb.h * 0.5 - layout.track_rect.y) / travel)
                            .clamp(0.0, 1.0);
                        let max_off = state.scroll.max_offset();
                        state.scroll.cancel_smooth_scroll();
                        state.scroll.velocity = 0.0;
                        state.scroll.overscroll = 0.0;
                        state.scroll.offset = frac * max_off;
                        state.scroll.pinned_to_bottom =
                            config.sticky_to_bottom && state.scroll.is_near_bottom(24.0);
                        state.scrollbar_dragging = true;
                        state.scrollbar_hovered = true;
                        state.drag_grab_offset_y = thumb.h * 0.5;
                        return true;
                    }
                }
                false
            }
            UiEvent::PointerUp {
                button: MouseButton::Left,
                ..
            } => {
                if state.scrollbar_dragging {
                    state.scrollbar_dragging = false;
                    return true;
                }
                false
            }
            UiEvent::Scroll { dy, .. } => {
                if state.pointer_inside && layout.scrollable && dy.abs() > 1e-4 {
                    state.scroll.wheel_scroll(*dy);
                    return true;
                }
                false
            }
            UiEvent::TouchStart { id, x, y } => {
                if layout.viewport.contains(*x, *y) && state.active_touch_id.is_none() {
                    state.active_touch_id = Some(*id);
                    state.last_touch_y = *y;
                    state.last_touch_delta = 0.0;
                    state.scroll.cancel_smooth_scroll();
                    state.scroll.velocity = 0.0;
                    return true;
                }
                false
            }
            UiEvent::TouchMove { id, y, .. } => {
                if state.active_touch_id == Some(*id) {
                    let delta = state.last_touch_y - *y;
                    state.last_touch_y = *y;
                    state.last_touch_delta = delta;
                    if delta.abs() > 1e-4 {
                        state.scroll.scroll_by_touch(delta);
                        return true;
                    }
                }
                false
            }
            UiEvent::TouchEnd { id, .. } => {
                if state.active_touch_id == Some(*id) {
                    state.active_touch_id = None;
                    if state.last_touch_delta.abs() > 2.5 {
                        state.scroll.fling(state.last_touch_delta * 38.0);
                    }
                    state.last_touch_delta = 0.0;
                    return true;
                }
                false
            }
            UiEvent::TouchCancel { id } => {
                if state.active_touch_id == Some(*id) {
                    state.active_touch_id = None;
                    state.last_touch_delta = 0.0;
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    /// Renders the scrollbar track and thumb using `theme.surfaces.scrollbar_*` tokens.
    pub fn draw_scrollbar(
        dl: &mut DrawList,
        theme: &Theme,
        layout: &ScrollAreaLayout,
        state: &ScrollAreaState,
    ) {
        let Some(thumb) = layout.thumb_rect else {
            return;
        };
        let track_r = theme.radii.pill.min(layout.track_rect.w * 0.5);
        draw_surface_style(
            dl,
            &theme.surfaces.scrollbar_track,
            layout.track_rect,
            track_r,
            false,
        );

        let thumb_style = if state.scrollbar_hovered || state.scrollbar_dragging {
            &theme.surfaces.scrollbar_thumb_hover
        } else {
            &theme.surfaces.scrollbar_thumb
        };
        let thumb_r = theme.radii.pill.min(thumb.w * 0.5);
        draw_surface_style(dl, thumb_style, thumb, thumb_r, false);
    }
}
