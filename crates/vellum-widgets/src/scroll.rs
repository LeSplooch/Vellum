//! Momentum scroll container layout, interactive scrollbar dragging, jump-to-bottom threshold,
//! and 100% theme-driven scrollbar rendering.

use serde::{Deserialize, Serialize};
use vellum_anim::MomentumScroll;
use vellum_core::{Edges, MouseButton, Point, Rect, UiEvent};
use vellum_render::DrawList;
use vellum_theme::Theme;

use crate::surface::draw_surface_style;

/// Default distance from the bottom (in logical dp) beyond which a jump-to-bottom FAB is shown.
pub const DEFAULT_JUMP_FAB_THRESHOLD: f32 = 96.0;

/// Default touch drag slop in logical dp separating a clean tap from a scroll drag.
pub const DEFAULT_TOUCH_SLOP: f32 = 8.0;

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

    /// Slim overlay scrollbar preset tuned for narrow mobile viewports so the track
    /// sits unobtrusively along the edge without overlapping card borders.
    pub fn mobile_overlay() -> Self {
        Self {
            scrollbar_width: 5.0,
            scrollbar_margin: 2.0,
            scrollbar_min_thumb: 28.0,
            rubber_band: false,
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

/// Outcome of routing a [`UiEvent`] through [`TouchScrollRouter`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TouchTapResult<T = ()> {
    /// Event was not a touch event, or belonged to a secondary ignored pointer ID.
    Ignored,
    /// Touch gesture began (`TouchStart`) and halted any active momentum on `target`.
    Started { id: u64, pos: Point, target: T },
    /// Active finger moved but remained within touch slop (`<= slop_dp`); not a drag yet.
    Pending { id: u64, pos: Point, target: T },
    /// Active finger exceeded touch slop and scrolled `target` by `delta_y` logical dp.
    Scrolled {
        id: u64,
        pos: Point,
        delta_y: f32,
        target: T,
    },
    /// Active finger lifted after dragging, optionally launching an inertial fling velocity.
    EndedDrag {
        id: u64,
        pos: Point,
        fling_velocity: f32,
        target: T,
    },
    /// Active finger lifted within touch slop — caller should dispatch a clean tap at `pos`.
    Tap { id: u64, pos: Point, target: T },
    /// Active touch was cancelled (`TouchCancel`) without firing a tap or fling.
    Cancelled { id: u64, target: T },
}

impl<T: Copy> TouchTapResult<T> {
    /// Returns `true` when the router recognized and handled the event.
    pub const fn is_consumed(&self) -> bool {
        !matches!(self, Self::Ignored)
    }

    /// Returns the tap position when this result is [`TouchTapResult::Tap`].
    pub const fn tap_pos(&self) -> Option<Point> {
        match *self {
            Self::Tap { pos, .. } => Some(pos),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct ActiveTouchGesture<T> {
    id: u64,
    start: Point,
    last_y: f32,
    smooth_delta_y: f32,
    dragging: bool,
    target: T,
}

/// Platform-agnostic single-finger touch scroll vs. tap router with inertial fling.
///
/// Handles [`UiEvent::TouchStart`], [`UiEvent::TouchMove`], [`UiEvent::TouchEnd`], and
/// [`UiEvent::TouchCancel`] with:
/// - Configurable touch slop (default [`DEFAULT_TOUCH_SLOP`] = `8.0` dp) distinguishing
///   scroll drags from clean taps.
/// - Immediate momentum cancellation on `TouchStart` ("touch to stop fling").
/// - Direct 1:1 [`MomentumScroll::scroll_by_touch`] tracking plus EMA-smoothed delta
///   velocity feeding [`MomentumScroll::fling`] on release.
/// - Multi-touch guard ignoring secondary pointer IDs while a primary gesture is active.
/// - Clean `TouchCancel` abort without firing a stray tap or fling.
///
/// Parameterize `T` with your app's scroll-region enum when routing across multiple
/// scrollable containers, or leave the default `T = ()` for a single [`ScrollAreaState`].
#[derive(Debug, Clone)]
pub struct TouchScrollRouter<T = ()> {
    slop_dp: f32,
    fling_threshold_dp: f32,
    fling_multiplier: f32,
    ema_alpha: f32,
    active: Option<ActiveTouchGesture<T>>,
}

impl<T: Copy> Default for TouchScrollRouter<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Copy> TouchScrollRouter<T> {
    /// Creates a router with default `8.0` dp slop and calibrated inertial fling defaults.
    pub const fn new() -> Self {
        Self {
            slop_dp: DEFAULT_TOUCH_SLOP,
            fling_threshold_dp: 1.8,
            fling_multiplier: 42.0,
            ema_alpha: 0.55,
            active: None,
        }
    }

    /// Sets the distance threshold (in logical dp) beyond which a touch becomes a scroll drag.
    pub const fn with_slop(mut self, slop_dp: f32) -> Self {
        self.slop_dp = if slop_dp > 0.0 { slop_dp } else { 0.0 };
        self
    }

    /// Configures the minimum EMA delta (dp) required to trigger a fling and its velocity multiplier.
    pub const fn with_fling(mut self, threshold_dp: f32, velocity_multiplier: f32) -> Self {
        self.fling_threshold_dp = if threshold_dp > 0.0 { threshold_dp } else { 0.0 };
        self.fling_multiplier = if velocity_multiplier > 0.0 {
            velocity_multiplier
        } else {
            0.0
        };
        self
    }

    /// Configures the EMA smoothing factor (`0.05..=1.0`, default `0.55`) for release fling velocity.
    pub fn with_ema_alpha(mut self, alpha: f32) -> Self {
        self.ema_alpha = alpha.clamp(0.05, 1.0);
        self
    }

    /// Current touch slop in logical dp.
    pub const fn slop(&self) -> f32 {
        self.slop_dp
    }

    /// Returns `true` while tracking an active primary touch pointer.
    pub const fn is_active(&self) -> bool {
        self.active.is_some()
    }

    /// Returns `true` once the active touch has crossed touch slop into drag scrolling.
    pub fn is_dragging(&self) -> bool {
        self.active.is_some_and(|g| g.dragging)
    }

    /// Returns the pointer ID of the active primary touch, if any.
    pub fn active_id(&self) -> Option<u64> {
        self.active.map(|g| g.id)
    }

    /// Returns the resolved target key of the active primary touch, if any.
    pub fn active_target(&self) -> Option<T> {
        self.active.map(|g| g.target)
    }

    /// Clears any active touch tracking state (e.g. on window focus loss or view reset).
    pub fn cancel(&mut self) {
        self.active = None;
    }

    /// Routes a [`UiEvent`] across caller-selected [`MomentumScroll`] targets (compatible with
    /// both [`ScrollAreaState::scroll`] and [`crate::VirtualListState::scroll`]).
    pub fn route_event<'a, R, F>(
        &mut self,
        event: &UiEvent,
        resolve_target: R,
        momentum_for_target: F,
    ) -> TouchTapResult<T>
    where
        R: FnOnce(Point) -> T,
        F: FnOnce(T) -> Option<&'a mut MomentumScroll>,
    {
        match *event {
            UiEvent::TouchStart { id, x, y } => {
                if !x.is_finite() || !y.is_finite() || self.active.is_some() {
                    return TouchTapResult::Ignored;
                }
                let pos = Point::new(x, y);
                let target = resolve_target(pos);
                if let Some(scroll) = momentum_for_target(target) {
                    scroll.cancel_smooth_scroll();
                    scroll.velocity = 0.0;
                }
                self.active = Some(ActiveTouchGesture {
                    id,
                    start: pos,
                    last_y: y,
                    smooth_delta_y: 0.0,
                    dragging: false,
                    target,
                });
                TouchTapResult::Started { id, pos, target }
            }
            UiEvent::TouchMove { id, x, y } => {
                if !x.is_finite() || !y.is_finite() {
                    return TouchTapResult::Ignored;
                }
                let Some(mut g) = self.active else {
                    return TouchTapResult::Ignored;
                };
                if g.id != id {
                    return TouchTapResult::Ignored;
                }
                let pos = Point::new(x, y);
                if !g.dragging {
                    let dist = (x - g.start.x).hypot(y - g.start.y);
                    if dist <= self.slop_dp {
                        return TouchTapResult::Pending {
                            id,
                            pos,
                            target: g.target,
                        };
                    }
                    g.dragging = true;
                    g.last_y = g.start.y;
                }
                let delta = g.last_y - y;
                g.last_y = y;
                let alpha = self.ema_alpha.clamp(0.05, 1.0);
                g.smooth_delta_y = g.smooth_delta_y * (1.0 - alpha) + delta * alpha;
                self.active = Some(g);
                if delta.abs() > 1e-4
                    && let Some(scroll) = momentum_for_target(g.target)
                {
                    scroll.scroll_by_touch(delta);
                }
                TouchTapResult::Scrolled {
                    id,
                    pos,
                    delta_y: delta,
                    target: g.target,
                }
            }
            UiEvent::TouchEnd { id, x, y } => {
                let Some(g) = self.active else {
                    return TouchTapResult::Ignored;
                };
                if g.id != id {
                    return TouchTapResult::Ignored;
                }
                self.active = None;
                let pos = if x.is_finite() && y.is_finite() {
                    Point::new(x, y)
                } else {
                    g.start
                };
                if g.dragging {
                    let mut fling_velocity = 0.0;
                    if g.smooth_delta_y.abs() > self.fling_threshold_dp
                        && self.fling_multiplier > 0.0
                    {
                        fling_velocity = g.smooth_delta_y * self.fling_multiplier;
                        if let Some(scroll) = momentum_for_target(g.target) {
                            scroll.fling(fling_velocity);
                        }
                    }
                    TouchTapResult::EndedDrag {
                        id,
                        pos,
                        fling_velocity,
                        target: g.target,
                    }
                } else {
                    TouchTapResult::Tap {
                        id,
                        pos,
                        target: g.target,
                    }
                }
            }
            UiEvent::TouchCancel { id } => {
                let Some(g) = self.active else {
                    return TouchTapResult::Ignored;
                };
                if g.id != id {
                    return TouchTapResult::Ignored;
                }
                self.active = None;
                TouchTapResult::Cancelled {
                    id,
                    target: g.target,
                }
            }
            _ => TouchTapResult::Ignored,
        }
    }
}

impl TouchScrollRouter<()> {
    /// Convenience single-container router driving a [`ScrollAreaState`] directly.
    pub fn handle_event(
        &mut self,
        event: &UiEvent,
        state: &mut ScrollAreaState,
    ) -> TouchTapResult<()> {
        self.route_event(event, |_| (), |_| Some(&mut state.scroll))
    }

    /// Convenience single-container router driving a [`MomentumScroll`] directly
    /// (e.g. [`crate::VirtualListState::scroll`]).
    pub fn handle_momentum_event(
        &mut self,
        event: &UiEvent,
        scroll: &mut MomentumScroll,
    ) -> TouchTapResult<()> {
        self.route_event(event, |_| (), |_| Some(scroll))
    }
}
