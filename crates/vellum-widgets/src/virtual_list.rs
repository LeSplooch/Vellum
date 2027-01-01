//! O(visible) virtualized list engine supporting 100,000+ uniform fixed-height rows in O(1)
//! and variable-height rows in O(log N) via cached prefix sums + binary search.

use serde::{Deserialize, Serialize};
use vellum_anim::MomentumScroll;
use vellum_core::{Rect, UiEvent};
use vellum_render::DrawList;
use vellum_theme::Theme;

use crate::scroll::{ScrollArea, ScrollAreaConfig, ScrollAreaLayout, ScrollAreaState};

/// Default number of extra off-screen rows rendered above and below the viewport.
pub const DEFAULT_OVERSCAN: usize = 2;

/// Target alignment used by [`VirtualListState::scroll_to_index`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ScrollAlign {
    #[default]
    Start,
    Center,
    End,
    Nearest,
}

/// Geometry of a single currently visible (or overscan) row in a virtualized list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VisibleRow {
    pub index: usize,
    pub rect: Rect,
    pub y_in_content: f32,
}

/// Internal row height storage supporting O(1) uniform rows and O(log N) variable rows.
#[derive(Debug, Clone)]
enum RowStorage {
    Uniform {
        count: usize,
        row_height: f32,
    },
    Variable {
        heights: Vec<f32>,
        /// `prefix_sums[i]` is the exact content-space Y origin of row `i` (including gaps).
        prefix_sums: Vec<f32>,
        total_height: f32,
    },
}

impl Default for RowStorage {
    fn default() -> Self {
        Self::Uniform {
            count: 0,
            row_height: 44.0,
        }
    }
}

/// Persistent state for a virtualized list (`VirtualList`), supporting both uniform fixed-height
/// and variable-height rows with momentum scrolling, optional sticky-to-bottom tracking,
/// overscan rows, and themed scrollbar interaction.
#[derive(Debug, Clone)]
pub struct VirtualListState {
    pub scroll: MomentumScroll,
    pub overscan: usize,
    pub row_gap: f32,
    pub scrollbar_config: ScrollAreaConfig,
    pub scrollbar_hovered: bool,
    pub scrollbar_dragging: bool,
    pub pointer_inside: bool,
    storage: RowStorage,
    scroll_helper: ScrollAreaState,
}

impl Default for VirtualListState {
    fn default() -> Self {
        Self::uniform(0, 44.0)
    }
}

impl VirtualListState {
    /// Creates a virtualized list with `count` uniform fixed-height rows (O(1) indexing, zero row allocation).
    pub fn uniform(count: usize, row_height: f32) -> Self {
        let cfg = ScrollAreaConfig::default();
        Self {
            scroll: MomentumScroll::top_anchored(),
            overscan: DEFAULT_OVERSCAN,
            row_gap: 0.0,
            scrollbar_config: cfg,
            scrollbar_hovered: false,
            scrollbar_dragging: false,
            pointer_inside: false,
            storage: RowStorage::Uniform {
                count,
                row_height: row_height.max(1.0),
            },
            scroll_helper: ScrollAreaState::from_config(&cfg),
        }
    }

    /// Creates a virtualized list with variable per-row heights backed by O(log N) prefix sums.
    pub fn variable(heights: Vec<f32>) -> Self {
        let mut state = Self::uniform(0, 44.0);
        state.set_variable_heights(heights);
        state
    }

    pub fn with_overscan(mut self, overscan: usize) -> Self {
        self.overscan = overscan;
        self
    }

    pub fn with_row_gap(mut self, row_gap: f32) -> Self {
        self.set_row_gap(row_gap);
        self
    }

    pub fn with_sticky_to_bottom(mut self, sticky: bool) -> Self {
        self.scroll.sticky_to_bottom = sticky;
        self.scroll.pinned_to_bottom = sticky;
        self.scrollbar_config.sticky_to_bottom = sticky;
        self
    }

    pub fn with_rubber_band(mut self, rubber_band: bool) -> Self {
        self.scroll.rubber_band = rubber_band;
        if !rubber_band {
            self.scroll.overscroll = 0.0;
        }
        self.scrollbar_config.rubber_band = rubber_band;
        self
    }

    pub fn with_scrollbar_config(mut self, config: ScrollAreaConfig) -> Self {
        self.scrollbar_config = config;
        self.scroll.sticky_to_bottom = config.sticky_to_bottom;
        self.scroll.rubber_band = config.rubber_band;
        self
    }

    /// Number of rows currently in the list.
    pub fn len(&self) -> usize {
        match &self.storage {
            RowStorage::Uniform { count, .. } => *count,
            RowStorage::Variable { heights, .. } => heights.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Switches to (or updates) uniform fixed-height mode in O(1).
    pub fn set_uniform(&mut self, count: usize, row_height: f32) {
        self.storage = RowStorage::Uniform {
            count,
            row_height: row_height.max(1.0),
        };
    }

    /// Replaces all row heights in variable-height mode and builds prefix sums in O(N).
    pub fn set_variable_heights(&mut self, heights: Vec<f32>) {
        let gap = self.row_gap.max(0.0);
        let mut clean = Vec::with_capacity(heights.len());
        let mut prefix_sums = Vec::with_capacity(heights.len());
        let mut y = 0.0_f32;
        for (i, h) in heights.into_iter().enumerate() {
            if i > 0 {
                y += gap;
            }
            let ch = h.max(0.0);
            prefix_sums.push(y);
            clean.push(ch);
            y += ch;
        }
        self.storage = RowStorage::Variable {
            heights: clean,
            prefix_sums,
            total_height: y,
        };
    }

    /// Appends one variable-height row in O(1) amortized time.
    pub fn push_row_height(&mut self, height: f32) {
        let h = height.max(0.0);
        let gap = self.row_gap.max(0.0);
        match &mut self.storage {
            RowStorage::Variable {
                heights,
                prefix_sums,
                total_height,
            } => {
                let y = if heights.is_empty() {
                    0.0
                } else {
                    *total_height + gap
                };
                prefix_sums.push(y);
                heights.push(h);
                *total_height = y + h;
            }
            RowStorage::Uniform { count, row_height } => {
                let c = *count;
                let rh = *row_height;
                let mut heights = vec![rh; c];
                heights.push(h);
                self.set_variable_heights(heights);
            }
        }
    }

    /// Updates the height of row `index`, converting from uniform mode if needed.
    pub fn set_row_height(&mut self, index: usize, height: f32) {
        let new_h = height.max(0.0);
        match &mut self.storage {
            RowStorage::Variable {
                heights,
                prefix_sums,
                total_height,
            } => {
                if index >= heights.len() {
                    return;
                }
                let delta = new_h - heights[index];
                if delta.abs() <= f32::EPSILON {
                    return;
                }
                heights[index] = new_h;
                for y in &mut prefix_sums[index + 1..] {
                    *y += delta;
                }
                *total_height = (*total_height + delta).max(0.0);
            }
            RowStorage::Uniform { count, row_height } => {
                if index >= *count {
                    return;
                }
                let mut heights = vec![*row_height; *count];
                heights[index] = new_h;
                self.set_variable_heights(heights);
            }
        }
    }

    /// Sets vertical gap between adjacent rows (rebuilds variable prefix sums if needed).
    pub fn set_row_gap(&mut self, row_gap: f32) {
        let new_gap = row_gap.max(0.0);
        if (self.row_gap - new_gap).abs() <= f32::EPSILON {
            return;
        }
        self.row_gap = new_gap;
        if let RowStorage::Variable {
            heights,
            prefix_sums,
            total_height,
        } = &mut self.storage
        {
            let mut y = 0.0_f32;
            prefix_sums.clear();
            for (i, &h) in heights.iter().enumerate() {
                if i > 0 {
                    y += new_gap;
                }
                prefix_sums.push(y);
                y += h;
            }
            *total_height = y;
        }
    }

    /// Total logical height of all rows including inter-row gaps.
    pub fn total_height(&self) -> f32 {
        match &self.storage {
            RowStorage::Uniform { count, row_height } => {
                if *count == 0 {
                    0.0
                } else {
                    let gaps = count.saturating_sub(1) as f32 * self.row_gap.max(0.0);
                    *count as f32 * *row_height + gaps
                }
            }
            RowStorage::Variable { total_height, .. } => *total_height,
        }
    }

    /// Returns `(y_in_content, row_height)` for row `index` in O(1).
    pub fn row_metrics(&self, index: usize) -> Option<(f32, f32)> {
        match &self.storage {
            RowStorage::Uniform { count, row_height } => {
                if index >= *count {
                    return None;
                }
                let stride = *row_height + self.row_gap.max(0.0);
                Some((index as f32 * stride, *row_height))
            }
            RowStorage::Variable {
                heights,
                prefix_sums,
                ..
            } => {
                let h = *heights.get(index)?;
                let y = *prefix_sums.get(index)?;
                Some((y, h))
            }
        }
    }

    /// Synchronizes internal momentum scroll bounds with the current viewport height and total height.
    pub fn sync_viewport(&mut self, viewport: Rect) {
        let total_h = self.total_height();
        let inner_h = viewport.inset_edges(self.scrollbar_config.padding).h;
        self.scroll.update_bounds(total_h, inner_h);
    }

    /// Advances scroll momentum / smooth-scroll / overscroll physics by `dt` seconds.
    pub fn step(&mut self, dt: f32) -> bool {
        self.scroll.step(dt)
    }

    /// Immediately jumps the scroll offset so `index` is aligned inside the viewport according to `align`.
    pub fn scroll_to_index(&mut self, index: usize, align: ScrollAlign) {
        let Some(target) = self.target_offset_for_index(index, align) else {
            return;
        };
        let total_h = self.total_height();
        self.scroll.content_height = total_h;
        let clamped = target.clamp(0.0, self.scroll.max_offset());
        self.scroll.cancel_smooth_scroll();
        self.scroll.velocity = 0.0;
        self.scroll.overscroll = 0.0;
        self.scroll.offset = clamped;
        self.scroll.pinned_to_bottom =
            self.scroll.sticky_to_bottom && self.scroll.is_near_bottom(24.0);
    }

    /// Smoothly animates the scroll offset so `index` lands at `align` inside the viewport.
    pub fn scroll_to_index_smooth(
        &mut self,
        index: usize,
        align: ScrollAlign,
        reduced_motion: bool,
    ) -> bool {
        let Some(target) = self.target_offset_for_index(index, align) else {
            return true;
        };
        self.scroll.content_height = self.total_height();
        self.scroll.start_smooth_scroll(target, reduced_motion)
    }

    fn target_offset_for_index(&self, index: usize, align: ScrollAlign) -> Option<f32> {
        let count = self.len();
        if count == 0 {
            return None;
        }
        let clamped_idx = index.min(count - 1);
        let (row_y, row_h) = self.row_metrics(clamped_idx)?;
        let vp_h = self.scroll.viewport_height.max(0.0);
        let target = match align {
            ScrollAlign::Start => row_y,
            ScrollAlign::Center => row_y - (vp_h - row_h) * 0.5,
            ScrollAlign::End => row_y + row_h - vp_h,
            ScrollAlign::Nearest => {
                if row_y < self.scroll.offset {
                    row_y
                } else if row_y + row_h > self.scroll.offset + vp_h {
                    row_y + row_h - vp_h
                } else {
                    self.scroll.offset
                }
            }
        };
        Some(target)
    }

    /// Computes the visible + overscan row range `[start, end)` in O(1) for uniform rows
    /// and O(log N) for variable-height rows.
    pub fn visible_index_range(&self, viewport: Rect) -> std::ops::Range<usize> {
        let count = self.len();
        if count == 0 || viewport.h <= 0.0 {
            return 0..0;
        }
        let effective_scroll = self.scroll.offset + self.scroll.overscroll;
        let vis_top = effective_scroll.max(0.0);
        let vis_bot = (effective_scroll + viewport.h).max(0.0);

        let (first_vis, end_vis) = match &self.storage {
            RowStorage::Uniform { count, row_height } => {
                let stride = (*row_height + self.row_gap.max(0.0)).max(f32::EPSILON);
                let mut first = if vis_top <= 0.0 {
                    0
                } else {
                    (((vis_top - *row_height).max(0.0)) / stride).floor() as usize
                }
                .min(*count);
                while first < *count && (first as f32 * stride + *row_height) <= vis_top {
                    first += 1;
                }

                let mut end = if vis_bot <= 0.0 {
                    0
                } else {
                    (vis_bot / stride).ceil() as usize
                }
                .min(*count);
                while end > first && ((end - 1) as f32 * stride) >= vis_bot {
                    end -= 1;
                }
                while end < *count && (end as f32 * stride) < vis_bot {
                    end += 1;
                }
                (first, end)
            }
            RowStorage::Variable {
                heights,
                prefix_sums,
                ..
            } => {
                let first = (0..heights.len())
                    .collect_binary_partition(|i| prefix_sums[i] + heights[i] <= vis_top);
                let end = first
                    + (0..(heights.len() - first))
                        .collect_binary_partition(|off| prefix_sums[first + off] < vis_bot);
                (first, end)
            }
        };

        let start = first_vis.saturating_sub(self.overscan);
        let end = end_vis.saturating_add(self.overscan).min(count);
        start..end
    }

    /// Zero-allocation iterator yielding ONLY visible + overscan [`VisibleRow`] entries for `viewport`.
    pub fn visible_rows(&self, viewport: Rect) -> impl Iterator<Item = VisibleRow> + '_ {
        let range = self.visible_index_range(viewport);
        let effective_scroll = self.scroll.offset + self.scroll.overscroll;
        VisibleRowIter {
            state: self,
            viewport,
            effective_scroll,
            range,
        }
    }
}

/// Helper trait for allocation-free binary partition point over an integer range `0..len`.
trait RangePartitionPoint {
    fn collect_binary_partition<P: FnMut(usize) -> bool>(self, pred: P) -> usize;
}

impl RangePartitionPoint for std::ops::Range<usize> {
    #[inline]
    fn collect_binary_partition<P: FnMut(usize) -> bool>(self, mut pred: P) -> usize {
        let mut lo = self.start;
        let mut hi = self.end;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if pred(mid) {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo
    }
}

struct VisibleRowIter<'a> {
    state: &'a VirtualListState,
    viewport: Rect,
    effective_scroll: f32,
    range: std::ops::Range<usize>,
}

impl Iterator for VisibleRowIter<'_> {
    type Item = VisibleRow;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        let index = self.range.next()?;
        let (y_in_content, row_h) = self.state.row_metrics(index)?;
        Some(VisibleRow {
            index,
            rect: Rect::new(
                self.viewport.x,
                self.viewport.y + y_in_content - self.effective_scroll,
                self.viewport.w,
                row_h,
            ),
            y_in_content,
        })
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.range.size_hint()
    }
}

impl ExactSizeIterator for VisibleRowIter<'_> {}

/// Stateless helper namespace for virtualized list layout, event handling, and rendering.
pub struct VirtualList;

impl VirtualList {
    /// Synchronizes scrollbar geometry for a [`VirtualListState`] within `viewport`.
    pub fn layout_scrollbar(viewport: Rect, state: &mut VirtualListState) -> ScrollAreaLayout {
        let total_h = state.total_height();
        state.scroll_helper.scroll = state.scroll.clone();
        state.scroll_helper.scrollbar_hovered = state.scrollbar_hovered;
        state.scroll_helper.scrollbar_dragging = state.scrollbar_dragging;
        state.scroll_helper.pointer_inside = state.pointer_inside;
        let layout = ScrollArea::layout(
            viewport,
            total_h,
            &state.scrollbar_config,
            &mut state.scroll_helper,
        );
        state.scroll = state.scroll_helper.scroll.clone();
        layout
    }

    /// Routes pointer, wheel, touch, and scrollbar drag events into `state`.
    pub fn handle_event(
        event: &UiEvent,
        viewport: Rect,
        state: &mut VirtualListState,
    ) -> bool {
        let layout = Self::layout_scrollbar(viewport, state);
        let consumed = ScrollArea::handle_event(
            event,
            &layout,
            &state.scrollbar_config,
            &mut state.scroll_helper,
        );
        state.scroll = state.scroll_helper.scroll.clone();
        state.scrollbar_hovered = state.scroll_helper.scrollbar_hovered;
        state.scrollbar_dragging = state.scroll_helper.scrollbar_dragging;
        state.pointer_inside = state.scroll_helper.pointer_inside;
        consumed
    }

    /// Clips to `viewport`, invokes `draw_row` ONLY for visible + overscan rows, and draws the themed scrollbar.
    pub fn draw(
        dl: &mut DrawList,
        theme: &Theme,
        viewport: Rect,
        state: &mut VirtualListState,
        draw_row: impl FnMut(&mut DrawList, VisibleRow),
    ) -> ScrollAreaLayout {
        draw_virtual_list(dl, theme, viewport, state, draw_row)
    }

    /// Clips to `viewport`, invokes `draw_row` ONLY for visible + overscan rows, and paints the
    /// scrollbar with a caller-supplied renderer (e.g. [`crate::draw_hud_scrollbar`]).
    pub fn draw_with_scrollbar(
        dl: &mut DrawList,
        theme: &Theme,
        viewport: Rect,
        state: &mut VirtualListState,
        draw_row: impl FnMut(&mut DrawList, VisibleRow),
        draw_scrollbar: impl FnOnce(&mut DrawList, &Theme, &ScrollAreaLayout, &ScrollAreaState),
    ) -> ScrollAreaLayout {
        draw_virtual_list_with_scrollbar(dl, theme, viewport, state, draw_row, draw_scrollbar)
    }
}

/// Clips strictly to `viewport`, invokes `draw_row` ONLY for visible + overscan rows,
/// and paints the themed scrollbar overlay when the list overflows `viewport`.
pub fn draw_virtual_list(
    dl: &mut DrawList,
    theme: &Theme,
    viewport: Rect,
    state: &mut VirtualListState,
    draw_row: impl FnMut(&mut DrawList, VisibleRow),
) -> ScrollAreaLayout {
    draw_virtual_list_with_scrollbar(
        dl,
        theme,
        viewport,
        state,
        draw_row,
        ScrollArea::draw_scrollbar,
    )
}

/// Clips strictly to `viewport`, invokes `draw_row` ONLY for visible + overscan rows,
/// and paints the scrollbar overlay using `draw_scrollbar` (for example [`crate::draw_hud_scrollbar`]).
pub fn draw_virtual_list_with_scrollbar(
    dl: &mut DrawList,
    theme: &Theme,
    viewport: Rect,
    state: &mut VirtualListState,
    mut draw_row: impl FnMut(&mut DrawList, VisibleRow),
    draw_scrollbar: impl FnOnce(&mut DrawList, &Theme, &ScrollAreaLayout, &ScrollAreaState),
) -> ScrollAreaLayout {
    let layout = VirtualList::layout_scrollbar(viewport, state);
    if !viewport.is_empty() {
        dl.push_clip(viewport);
        for row in state.visible_rows(layout.content_rect) {
            draw_row(dl, row);
        }
        dl.pop_clip();
        draw_scrollbar(dl, theme, &layout, &state.scroll_helper);
    }
    layout
}
