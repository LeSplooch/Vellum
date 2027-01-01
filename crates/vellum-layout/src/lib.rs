//! `vellum-layout`: reusable `taffy` flexbox/grid layout tree wrapper and adaptive
//! multi-pane desktop/tablet/mobile shell geometry.

pub mod shell;

pub use shell::{
    ShellConfig, ShellRects, compute_shell_rects, compute_shell_rects_configured,
    compute_shell_rects_with_rail,
};
pub use taffy;
pub use taffy::prelude as taffy_prelude;
pub use vellum_core::{Rect, Size, ViewportBreakpoints, ViewportClass};

use taffy::prelude::*;

/// Ergonomic reusable wrapper around `taffy::TaffyTree<()>` whose internal node
/// buffers can be cleared and reused across frames without repeated heap allocations.
pub struct FlexTree {
    tree: TaffyTree<()>,
}

impl Default for FlexTree {
    fn default() -> Self {
        Self::new()
    }
}

impl FlexTree {
    pub fn new() -> Self {
        Self {
            tree: TaffyTree::new(),
        }
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            tree: TaffyTree::with_capacity(capacity),
        }
    }

    /// Clears all nodes while retaining internal allocation capacity for reuse on the next frame.
    pub fn clear(&mut self) {
        self.tree.clear();
    }

    /// Alias for [`FlexTree::clear`], resetting the tree for a fresh layout pass.
    pub fn reset(&mut self) {
        self.clear();
    }

    pub fn node_count(&self) -> usize {
        self.tree.total_node_count()
    }

    pub fn leaf(&mut self, style: Style) -> NodeId {
        self.tree.new_leaf(style).expect("taffy leaf")
    }

    pub fn container(&mut self, style: Style, children: &[NodeId]) -> NodeId {
        self.tree
            .new_with_children(style, children)
            .expect("taffy container")
    }

    pub fn set_style(&mut self, node: NodeId, style: Style) {
        self.tree.set_style(node, style).expect("taffy set_style");
    }

    pub fn set_children(&mut self, parent: NodeId, children: &[NodeId]) {
        self.tree
            .set_children(parent, children)
            .expect("taffy set_children");
    }

    pub fn compute(&mut self, root: NodeId, width: f32, height: f32) {
        self.tree
            .compute_layout(
                root,
                taffy::Size {
                    width: AvailableSpace::Definite(width),
                    height: AvailableSpace::Definite(height),
                },
            )
            .expect("taffy compute");
    }

    pub fn compute_available(&mut self, root: NodeId, available: taffy::Size<AvailableSpace>) {
        self.tree
            .compute_layout(root, available)
            .expect("taffy compute");
    }

    pub fn rect(&self, node: NodeId, origin_x: f32, origin_y: f32) -> Rect {
        let l = self.tree.layout(node).expect("taffy layout");
        Rect::new(
            origin_x + l.location.x,
            origin_y + l.location.y,
            l.size.width,
            l.size.height,
        )
    }

    pub fn rect_in(&self, node: NodeId, origin: Rect) -> Rect {
        self.rect(node, origin.x, origin.y)
    }

    pub fn size(&self, node: NodeId) -> Size {
        let l = self.tree.layout(node).expect("taffy layout");
        Size::new(l.size.width, l.size.height)
    }

    pub fn raw(&self) -> &TaffyTree<()> {
        &self.tree
    }

    pub fn raw_mut(&mut self) -> &mut TaffyTree<()> {
        &mut self.tree
    }
}

/// Horizontal flexbox row with uniform `gap` and centered cross-axis alignment.
pub fn row_style(gap: f32) -> Style {
    Style {
        display: Display::Flex,
        flex_direction: FlexDirection::Row,
        gap: taffy::Size {
            width: length(gap),
            height: length(gap),
        },
        align_items: Some(AlignItems::Center),
        ..Default::default()
    }
}

/// Vertical flexbox column with uniform `gap`.
pub fn col_style(gap: f32) -> Style {
    Style {
        display: Display::Flex,
        flex_direction: FlexDirection::Column,
        gap: taffy::Size {
            width: length(gap),
            height: length(gap),
        },
        ..Default::default()
    }
}

/// Equal-width CSS Grid container with `columns` fractional tracks (`1fr` each) and uniform `gap`.
pub fn grid_style(columns: u16, gap: f32) -> Style {
    let cols = columns.max(1);
    Style {
        display: Display::Grid,
        grid_template_columns: vec![repeat(GridTrackRepetition::Count(cols), vec![fr(1.0_f32)])],
        gap: taffy::Size {
            width: length(gap),
            height: length(gap),
        },
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flex_tree_clear_reuse_and_row_col_grid() {
        let mut tree = FlexTree::with_capacity(16);

        // Pass 1: Row layout filling a 400x60 container so cross-axis Center offsets y by 10dp.
        let a = tree.leaf(Style {
            size: taffy::Size {
                width: length(100.0_f32),
                height: length(40.0_f32),
            },
            ..Default::default()
        });
        let b = tree.leaf(Style {
            flex_grow: 1.0,
            size: taffy::Size {
                width: auto(),
                height: length(40.0_f32),
            },
            ..Default::default()
        });
        let mut root_style = row_style(12.0);
        root_style.size = taffy::Size {
            width: percent(1.0_f32),
            height: percent(1.0_f32),
        };
        let root = tree.container(root_style, &[a, b]);
        tree.compute(root, 400.0, 60.0);

        let ra = tree.rect(a, 10.0, 20.0);
        let rb = tree.rect(b, 10.0, 20.0);
        assert_eq!(ra, Rect::new(10.0, 30.0, 100.0, 40.0));
        assert_eq!(rb, Rect::new(122.0, 30.0, 288.0, 40.0));
        assert_eq!(tree.size(b), Size::new(288.0, 40.0));
        assert_eq!(tree.node_count(), 3);

        // Reuse across frames via clear()/reset()
        tree.reset();
        assert_eq!(tree.node_count(), 0);

        // Pass 2: 2-column grid layout
        let mut cells = Vec::new();
        for _ in 0..4 {
            cells.push(tree.leaf(Style {
                size: taffy::Size {
                    width: auto(),
                    height: length(50.0_f32),
                },
                ..Default::default()
            }));
        }
        let mut g_style = grid_style(2, 10.0);
        g_style.size = taffy::Size {
            width: percent(1.0_f32),
            height: auto(),
        };
        let grid = tree.container(g_style, &cells);
        tree.compute(grid, 210.0, 200.0);

        assert_eq!(tree.rect(cells[0], 0.0, 0.0), Rect::new(0.0, 0.0, 100.0, 50.0));
        assert_eq!(tree.rect(cells[1], 0.0, 0.0), Rect::new(110.0, 0.0, 100.0, 50.0));
        assert_eq!(tree.rect(cells[2], 0.0, 0.0), Rect::new(0.0, 60.0, 100.0, 50.0));
        assert_eq!(tree.rect(cells[3], 0.0, 0.0), Rect::new(110.0, 60.0, 100.0, 50.0));

        // Pass 3: Column layout
        tree.clear();
        let c1 = tree.leaf(Style {
            size: taffy::Size {
                width: percent(1.0_f32),
                height: length(30.0_f32),
            },
            ..Default::default()
        });
        let c2 = tree.leaf(Style {
            size: taffy::Size {
                width: percent(1.0_f32),
                height: length(40.0_f32),
            },
            ..Default::default()
        });
        let mut c_style = col_style(8.0);
        c_style.size = taffy::Size {
            width: percent(1.0_f32),
            height: auto(),
        };
        let col = tree.container(c_style, &[c1, c2]);
        tree.compute(col, 300.0, 200.0);
        assert_eq!(tree.rect(c1, 0.0, 0.0), Rect::new(0.0, 0.0, 300.0, 30.0));
        assert_eq!(tree.rect(c2, 0.0, 0.0), Rect::new(0.0, 38.0, 300.0, 40.0));
    }
}
