//! Responsive viewport classification with configurable breakpoints.

use serde::{Deserialize, Serialize};

/// Responsive layout tier derived from logical viewport width.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ViewportClass {
    Desktop,
    Tablet,
    Mobile,
}

impl ViewportClass {
    /// Classifies `logical_width` using `ViewportBreakpoints::default()` (`1060.0` / `720.0`).
    pub fn from_width(logical_width: f32) -> Self {
        ViewportBreakpoints::default().classify(logical_width)
    }

    pub const fn is_desktop(self) -> bool {
        matches!(self, Self::Desktop)
    }

    pub const fn is_tablet(self) -> bool {
        matches!(self, Self::Tablet)
    }

    pub const fn is_mobile(self) -> bool {
        matches!(self, Self::Mobile)
    }
}

/// Configurable logical-width breakpoints for `ViewportClass`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ViewportBreakpoints {
    pub desktop_min: f32,
    pub tablet_min: f32,
}

impl Default for ViewportBreakpoints {
    fn default() -> Self {
        Self {
            desktop_min: 1060.0,
            tablet_min: 720.0,
        }
    }
}

impl ViewportBreakpoints {
    pub const fn new(desktop_min: f32, tablet_min: f32) -> Self {
        Self {
            desktop_min,
            tablet_min,
        }
    }

    pub fn classify(&self, logical_width: f32) -> ViewportClass {
        if logical_width >= self.desktop_min {
            ViewportClass::Desktop
        } else if logical_width >= self.tablet_min {
            ViewportClass::Tablet
        } else {
            ViewportClass::Mobile
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_and_custom_breakpoints() {
        let bp = ViewportBreakpoints::default();
        assert_eq!(bp.desktop_min, 1060.0);
        assert_eq!(bp.tablet_min, 720.0);
        assert_eq!(bp.classify(1280.0), ViewportClass::Desktop);
        assert_eq!(bp.classify(1060.0), ViewportClass::Desktop);
        assert_eq!(bp.classify(1059.9), ViewportClass::Tablet);
        assert_eq!(bp.classify(720.0), ViewportClass::Tablet);
        assert_eq!(bp.classify(719.9), ViewportClass::Mobile);
        assert_eq!(ViewportClass::from_width(390.0), ViewportClass::Mobile);

        let custom = ViewportBreakpoints::new(1200.0, 800.0);
        assert_eq!(custom.classify(1100.0), ViewportClass::Tablet);
        assert_eq!(custom.classify(1200.0), ViewportClass::Desktop);
    }
}
