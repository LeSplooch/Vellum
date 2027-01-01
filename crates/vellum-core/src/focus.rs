//! Keyboard focus tracking and Tab / Shift-Tab traversal for immediate-mode and retained UIs.

use serde::{Deserialize, Serialize};

use crate::input::{Key, Modifiers, NamedKey};

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// Stable 64-bit identifier for a focusable widget or accessibility node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FocusId(pub u64);

impl FocusId {
    pub const fn new(id: u64) -> Self {
        Self(id)
    }

    pub const fn raw(self) -> u64 {
        self.0
    }

    /// Deterministic 64-bit FNV-1a hash of a string label.
    #[allow(clippy::should_implement_trait)]
    pub const fn from_str(s: &str) -> Self {
        let bytes = s.as_bytes();
        let mut h = FNV_OFFSET_BASIS;
        let mut i = 0;
        while i < bytes.len() {
            h ^= bytes[i] as u64;
            h = h.wrapping_mul(FNV_PRIME);
            i += 1;
        }
        Self(h)
    }

    /// Zero-allocation composite FNV-1a hash matching `FocusId::from_str(&format!("{prefix}:{id}"))`.
    pub const fn from_pair(prefix: &str, id: &str) -> Self {
        let mut h = FNV_OFFSET_BASIS;
        let p = prefix.as_bytes();
        let mut i = 0;
        while i < p.len() {
            h ^= p[i] as u64;
            h = h.wrapping_mul(FNV_PRIME);
            i += 1;
        }
        h ^= b':' as u64;
        h = h.wrapping_mul(FNV_PRIME);
        let b = id.as_bytes();
        let mut j = 0;
        while j < b.len() {
            h ^= b[j] as u64;
            h = h.wrapping_mul(FNV_PRIME);
            j += 1;
        }
        Self(h)
    }
}

impl From<u64> for FocusId {
    fn from(id: u64) -> Self {
        Self(id)
    }
}

impl From<&str> for FocusId {
    fn from(s: &str) -> Self {
        Self::from_str(s)
    }
}

/// Manages per-frame focusable widget order, focus ownership, Tab / Shift-Tab traversal,
/// and `focus_visible` distinction between keyboard and pointer focus.
#[derive(Debug, Clone, Default)]
pub struct FocusManager {
    focused: Option<FocusId>,
    focus_visible: bool,
    order: Vec<FocusId>,
    prev_order: Vec<FocusId>,
}

impl FocusManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts a new frame's focus registration pass while keeping the previous frame's
    /// order available for pre-render keyboard event dispatch (e.g. `Tab` in `handle_event`).
    pub fn begin_frame(&mut self) {
        if !self.order.is_empty() {
            std::mem::swap(&mut self.prev_order, &mut self.order);
            self.order.clear();
        }
    }

    /// Registers a focusable element in visual/keyboard traversal order for the current frame.
    /// Duplicate registrations within the same frame are ignored.
    pub fn register(&mut self, id: FocusId) {
        if !self.order.contains(&id) {
            self.order.push(id);
        }
    }

    /// Conditionally registers `id` when `enabled` is `true`.
    pub fn register_if(&mut self, id: FocusId, enabled: bool) {
        if enabled {
            self.register(id);
        }
    }

    /// Active traversal order: the current frame's registered order if populated,
    /// otherwise the previous frame's completed order.
    pub fn focusable_order(&self) -> &[FocusId] {
        if !self.order.is_empty() {
            &self.order
        } else {
            &self.prev_order
        }
    }

    /// Clears focus if the currently focused widget is no longer in the active focusable order.
    pub fn prune_stale(&mut self) {
        if let Some(current) = self.focused
            && !self.focusable_order().contains(&current)
        {
            self.clear_focus();
        }
    }

    pub const fn focused(&self) -> Option<FocusId> {
        self.focused
    }

    pub fn is_focused(&self, id: FocusId) -> bool {
        self.focused == Some(id)
    }

    /// Returns `true` when focus was acquired via keyboard navigation (used to render focus rings).
    pub const fn focus_visible(&self) -> bool {
        self.focus_visible
    }

    pub fn is_focused_visible(&self, id: FocusId) -> bool {
        self.focus_visible && self.is_focused(id)
    }

    /// Focuses `id` programmatically / via pointer (`focus_visible = false`).
    pub fn set_focus(&mut self, id: FocusId) {
        self.focused = Some(id);
        self.focus_visible = false;
    }

    /// Focuses `id` with an explicit `focus_visible` flag.
    pub fn set_focus_with_visibility(&mut self, id: FocusId, visible: bool) {
        self.focused = Some(id);
        self.focus_visible = visible;
    }

    /// Focuses `id` from a pointer click (`focus_visible = false`).
    pub fn focus_pointer(&mut self, id: FocusId) {
        self.set_focus_with_visibility(id, false);
    }

    /// Focuses `id` from keyboard navigation (`focus_visible = true`).
    pub fn focus_keyboard(&mut self, id: FocusId) {
        self.set_focus_with_visibility(id, true);
    }

    pub fn clear_focus(&mut self) {
        self.focused = None;
        self.focus_visible = false;
    }

    /// Moves focus forward (`Tab`) cyclically through registered focusables and sets `focus_visible = true`.
    pub fn focus_next(&mut self) -> Option<FocusId> {
        let order = self.focusable_order();
        if order.is_empty() {
            return None;
        }
        let next = match self.focused.and_then(|cur| order.iter().position(|&id| id == cur)) {
            Some(idx) => order[(idx + 1) % order.len()],
            None => order[0],
        };
        self.focused = Some(next);
        self.focus_visible = true;
        Some(next)
    }

    /// Moves focus backward (`Shift-Tab`) cyclically through registered focusables and sets `focus_visible = true`.
    pub fn focus_prev(&mut self) -> Option<FocusId> {
        let order = self.focusable_order();
        if order.is_empty() {
            return None;
        }
        let prev = match self.focused.and_then(|cur| order.iter().position(|&id| id == cur)) {
            Some(idx) => order[(idx + order.len() - 1) % order.len()],
            None => order[order.len() - 1],
        };
        self.focused = Some(prev);
        self.focus_visible = true;
        Some(prev)
    }

    /// Handles `Tab` and `Shift+Tab` key events. Returns `true` if focus moved.
    pub fn handle_key(&mut self, key: &Key, mods: Modifiers) -> bool {
        if *key == Key::Named(NamedKey::Tab) && !mods.ctrl && !mods.alt && !mods.logo {
            if mods.shift {
                return self.focus_prev().is_some();
            }
            return self.focus_next().is_some();
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_id_fnv1a_consistency() {
        let a = FocusId::from_str("sidebar:search");
        let b = FocusId::from_pair("sidebar", "search");
        assert_eq!(a, b);
        assert_ne!(a, FocusId::from_str("sidebar:settings"));
        assert_eq!(FocusId::new(42).raw(), 42);
    }

    #[test]
    fn focus_manager_tab_shift_tab_and_visibility() {
        let mut fm = FocusManager::new();
        let a = FocusId::from_str("btn_a");
        let b = FocusId::from_str("btn_b");
        let c = FocusId::from_str("btn_c");

        fm.begin_frame();
        fm.register(a);
        fm.register(b);
        fm.register(c);
        fm.register(b); // duplicate ignored
        assert_eq!(fm.focusable_order(), &[a, b, c]);

        // Pointer focus hides focus_visible ring.
        fm.focus_pointer(a);
        assert!(fm.is_focused(a));
        assert!(!fm.focus_visible());
        assert!(!fm.is_focused_visible(a));

        // Tab moves forward and activates focus_visible.
        assert!(fm.handle_key(&Key::Named(NamedKey::Tab), Modifiers::NONE));
        assert_eq!(fm.focused(), Some(b));
        assert!(fm.is_focused_visible(b));

        assert_eq!(fm.focus_next(), Some(c));
        assert_eq!(fm.focus_next(), Some(a)); // wraps around

        // Shift+Tab moves backward and wraps around.
        let shift = Modifiers {
            shift: true,
            ..Modifiers::NONE
        };
        assert!(fm.handle_key(&Key::Named(NamedKey::Tab), shift));
        assert_eq!(fm.focused(), Some(c));
        assert!(fm.focus_visible());

        // Frame transition preserves prev_order until new frame registers.
        fm.begin_frame();
        assert_eq!(fm.focus_prev(), Some(b));

        fm.clear_focus();
        assert_eq!(fm.focused(), None);
        assert!(!fm.focus_visible());
        assert_eq!(fm.focus_prev(), Some(c)); // starting backwards picks last
    }
}
