//! Lightweight per-frame semantic accessibility tree for screen readers, UI automation,
//! and hit-testing.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::focus::FocusId;
use crate::geometry::Rect;

/// Semantic role of a node in `A11yTree`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum A11yRole {
    Window,
    Region,
    Button,
    Toggle,
    Checkbox,
    Radio,
    TextInput,
    Slider,
    Tab,
    TabList,
    Menu,
    MenuItem,
    Dialog,
    List,
    ListItem,
    Heading,
    Label,
    Image,
    ProgressBar,
    Link,
    Group,
}

/// Single semantic accessibility node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct A11yNode {
    pub id: FocusId,
    pub role: A11yRole,
    pub label: String,
    pub value: Option<String>,
    pub bounds: Rect,
    pub enabled: bool,
    pub checked: Option<bool>,
    pub focused: bool,
    pub expanded: Option<bool>,
    pub children: Vec<FocusId>,
}

impl A11yNode {
    pub fn new(id: FocusId, role: A11yRole, label: impl Into<String>, bounds: Rect) -> Self {
        Self {
            id,
            role,
            label: label.into(),
            value: None,
            bounds,
            enabled: true,
            checked: None,
            focused: false,
            expanded: None,
            children: Vec::new(),
        }
    }

    pub fn with_value(mut self, value: impl Into<String>) -> Self {
        self.value = Some(value.into());
        self
    }

    pub fn with_enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn with_checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }

    pub fn with_focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    pub fn with_expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    pub fn with_children(mut self, children: Vec<FocusId>) -> Self {
        self.children = children;
        self
    }
}

/// Per-frame flat-arena semantic accessibility tree with hierarchical group scoping,
/// ID lookup, and topmost-child hit-testing.
#[derive(Debug, Clone, Default)]
pub struct A11yTree {
    nodes: Vec<A11yNode>,
    index: HashMap<FocusId, usize>,
    roots: Vec<FocusId>,
    parent_stack: Vec<FocusId>,
}

impl A11yTree {
    pub fn new() -> Self {
        Self::default()
    }

    /// Resets the tree for a new frame while retaining allocated buffer capacity.
    pub fn clear(&mut self) {
        self.nodes.clear();
        self.index.clear();
        self.roots.clear();
        self.parent_stack.clear();
    }

    /// Inserts `node` into the arena. If a parent group is currently open via `push_group`,
    /// `node.id` is automatically linked as its child; otherwise it is recorded as a root.
    pub fn push(&mut self, node: A11yNode) -> FocusId {
        let id = node.id;
        if let Some(&existing_idx) = self.index.get(&id) {
            self.nodes[existing_idx] = node;
            return id;
        }
        let idx = self.nodes.len();
        self.nodes.push(node);
        self.index.insert(id, idx);

        if let Some(&parent_id) = self.parent_stack.last() {
            if let Some(&parent_idx) = self.index.get(&parent_id)
                && !self.nodes[parent_idx].children.contains(&id)
            {
                self.nodes[parent_idx].children.push(id);
            }
        } else {
            self.roots.push(id);
        }
        id
    }

    /// Pushes a container node and makes it the active parent until `pop_group()` is called.
    pub fn push_group(&mut self, node: A11yNode) -> FocusId {
        let id = self.push(node);
        self.parent_stack.push(id);
        id
    }

    /// Closes the most recently opened `push_group` scope.
    pub fn pop_group(&mut self) {
        self.parent_stack.pop();
    }

    /// Explicitly links `child` under `parent`, removing `child` from `roots` if present.
    pub fn add_child(&mut self, parent: FocusId, child: FocusId) -> bool {
        if parent == child || !self.index.contains_key(&child) {
            return false;
        }
        let Some(&parent_idx) = self.index.get(&parent) else {
            return false;
        };
        if !self.nodes[parent_idx].children.contains(&child) {
            self.nodes[parent_idx].children.push(child);
        }
        self.roots.retain(|&r| r != child);
        true
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn nodes(&self) -> &[A11yNode] {
        &self.nodes
    }

    pub fn roots(&self) -> &[FocusId] {
        &self.roots
    }

    pub fn root(&self) -> Option<&A11yNode> {
        self.roots.first().and_then(|&id| self.get(id))
    }

    pub fn get(&self, id: FocusId) -> Option<&A11yNode> {
        self.index.get(&id).map(|&idx| &self.nodes[idx])
    }

    pub fn get_mut(&mut self, id: FocusId) -> Option<&mut A11yNode> {
        self.index.get(&id).copied().map(|idx| &mut self.nodes[idx])
    }

    pub fn focused_node(&self) -> Option<&A11yNode> {
        self.nodes.iter().find(|n| n.focused)
    }

    pub fn by_role(&self, role: A11yRole) -> Vec<&A11yNode> {
        self.nodes.iter().filter(|n| n.role == role).collect()
    }

    /// Hit-tests `(x, y)` in logical pixels, returning the deepest / topmost node containing the point.
    pub fn hit_test(&self, x: f32, y: f32) -> Option<&A11yNode> {
        let mut visited = HashSet::new();
        for &root_id in self.roots.iter().rev() {
            if let Some(hit) = self.hit_test_subtree(root_id, x, y, &mut visited) {
                return Some(hit);
            }
        }
        self.nodes
            .iter()
            .rev()
            .find(|n| !visited.contains(&n.id) && n.bounds.contains(x, y))
    }

    fn hit_test_subtree(
        &self,
        id: FocusId,
        x: f32,
        y: f32,
        visited: &mut HashSet<FocusId>,
    ) -> Option<&A11yNode> {
        if !visited.insert(id) {
            return None;
        }
        let node = self.get(id)?;
        for &child_id in node.children.iter().rev() {
            if let Some(hit) = self.hit_test_subtree(child_id, x, y, visited) {
                return Some(hit);
            }
        }
        if node.bounds.contains(x, y) {
            Some(node)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a11y_tree_build_query_and_hit_test() {
        let mut tree = A11yTree::new();
        let win_id = FocusId::from_str("window");
        let panel_id = FocusId::from_str("panel");
        let btn_id = FocusId::from_str("save_btn");
        let dialog_id = FocusId::from_str("dialog");
        let ok_id = FocusId::from_str("ok_btn");

        tree.push_group(A11yNode::new(
            win_id,
            A11yRole::Window,
            "Main Window",
            Rect::new(0.0, 0.0, 800.0, 600.0),
        ));
        tree.push_group(A11yNode::new(
            panel_id,
            A11yRole::Region,
            "Sidebar",
            Rect::new(0.0, 0.0, 260.0, 600.0),
        ));
        tree.push(
            A11yNode::new(
                btn_id,
                A11yRole::Button,
                "Save",
                Rect::new(16.0, 24.0, 100.0, 36.0),
            )
            .with_focused(true),
        );
        tree.pop_group(); // panel
        tree.pop_group(); // window

        // Overlay dialog pushed as a second top-level root overlapping the panel.
        tree.push_group(A11yNode::new(
            dialog_id,
            A11yRole::Dialog,
            "Confirm",
            Rect::new(200.0, 150.0, 400.0, 250.0),
        ));
        tree.push(A11yNode::new(
            ok_id,
            A11yRole::Button,
            "OK",
            Rect::new(220.0, 340.0, 80.0, 36.0),
        ));
        tree.pop_group();

        assert_eq!(tree.len(), 5);
        assert_eq!(tree.get(panel_id).unwrap().children, vec![btn_id]);
        assert_eq!(tree.focused_node().unwrap().id, btn_id);
        assert_eq!(tree.by_role(A11yRole::Button).len(), 2);

        // Deepest child inside panel.
        assert_eq!(tree.hit_test(40.0, 40.0).unwrap().id, btn_id);
        // Empty area inside panel.
        assert_eq!(tree.hit_test(40.0, 100.0).unwrap().id, panel_id);
        // Top-most overlay dialog button wins over underlying panel/window.
        assert_eq!(tree.hit_test(240.0, 350.0).unwrap().id, ok_id);
        // Dialog background wins over panel underneath at x=220, y=200.
        assert_eq!(tree.hit_test(220.0, 200.0).unwrap().id, dialog_id);
        // Outside everything.
        assert!(tree.hit_test(900.0, 900.0).is_none());

        tree.clear();
        assert!(tree.is_empty());
    }
}
