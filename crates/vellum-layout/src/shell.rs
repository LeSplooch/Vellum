//! Adaptive 3-pane desktop <-> 2-pane tablet <-> single-pane mobile application shell geometry.

use serde::{Deserialize, Serialize};
use vellum_core::{Rect, ViewportBreakpoints, ViewportClass};

/// Configurable geometry parameters for the adaptive multi-pane shell.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ShellConfig {
    pub breakpoints: ViewportBreakpoints,
    pub desktop_padding: f32,
    pub desktop_gap: f32,
    pub desktop_left_width: f32,
    pub desktop_right_width: f32,
    pub tablet_padding: f32,
    pub tablet_gap: f32,
    pub tablet_left_width: f32,
    pub min_center_width: f32,
    pub min_inner_height: f32,
    /// Animated expansion factor (`0.0..=1.0`) for the desktop right rail.
    pub right_rail_factor: f32,
    pub show_left_pane: bool,
    pub show_right_pane: bool,
}

impl Default for ShellConfig {
    fn default() -> Self {
        Self {
            breakpoints: ViewportBreakpoints::default(),
            desktop_padding: 16.0,
            desktop_gap: 16.0,
            desktop_left_width: 264.0,
            desktop_right_width: 282.0,
            tablet_padding: 12.0,
            tablet_gap: 12.0,
            tablet_left_width: 248.0,
            min_center_width: 200.0,
            min_inner_height: 100.0,
            right_rail_factor: 1.0,
            show_left_pane: true,
            show_right_pane: true,
        }
    }
}

/// Computed pane rectangles for the current viewport size.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ShellRects {
    pub class: ViewportClass,
    pub left_pane: Option<Rect>,
    pub center_well: Rect,
    pub right_pane: Option<Rect>,
}

/// Computes adaptive shell pane rects with default configuration and fully expanded right rail.
pub fn compute_shell_rects(viewport: Rect) -> ShellRects {
    compute_shell_rects_with_rail(viewport, 1.0)
}

/// Computes adaptive shell pane rects with a smoothly animated desktop `right_rail_factor` (`0.0..=1.0`).
pub fn compute_shell_rects_with_rail(viewport: Rect, right_rail_factor: f32) -> ShellRects {
    let cfg = ShellConfig {
        right_rail_factor,
        ..ShellConfig::default()
    };
    compute_shell_rects_configured(viewport, &cfg)
}

/// Computes adaptive shell pane rects from a custom [`ShellConfig`].
pub fn compute_shell_rects_configured(viewport: Rect, config: &ShellConfig) -> ShellRects {
    let class = config.breakpoints.classify(viewport.w);
    match class {
        ViewportClass::Desktop => {
            let pad = config.desktop_padding;
            let gap = config.desktop_gap;
            let left_w = config.desktop_left_width;
            let right_w = config.desktop_right_width;
            let rf = config.right_rail_factor.clamp(0.0, 1.0);
            let inner_h = (viewport.h - pad * 2.0).max(config.min_inner_height);

            let (left_pane, center_x) = if config.show_left_pane {
                let left = Rect::new(viewport.x + pad, viewport.y + pad, left_w, inner_h);
                (Some(left), left.x + left.w + gap)
            } else {
                (None, viewport.x + pad)
            };

            let (right_pane, reserved_right) = if config.show_right_pane {
                let right = Rect::new(
                    viewport.x + viewport.w - pad - right_w,
                    viewport.y + pad,
                    right_w,
                    inner_h,
                );
                (Some(right), (right_w + gap) * rf)
            } else {
                (None, 0.0)
            };

            let center_w = (viewport.x + viewport.w - pad - reserved_right - center_x)
                .max(config.min_center_width);

            ShellRects {
                class,
                left_pane,
                center_well: Rect::new(center_x, viewport.y + pad, center_w, inner_h),
                right_pane,
            }
        }
        ViewportClass::Tablet => {
            let pad = config.tablet_padding;
            let gap = config.tablet_gap;
            let left_w = config.tablet_left_width;
            let inner_h = (viewport.h - pad * 2.0).max(config.min_inner_height);

            let (left_pane, center_x, center_w) = if config.show_left_pane {
                let left = Rect::new(viewport.x + pad, viewport.y + pad, left_w, inner_h);
                let cx = left.x + left.w + gap;
                let cw = (viewport.w - pad * 2.0 - left_w - gap).max(config.min_center_width);
                (Some(left), cx, cw)
            } else {
                let cx = viewport.x + pad;
                let cw = (viewport.w - pad * 2.0).max(config.min_center_width);
                (None, cx, cw)
            };

            ShellRects {
                class,
                left_pane,
                center_well: Rect::new(center_x, viewport.y + pad, center_w, inner_h),
                right_pane: None,
            }
        }
        ViewportClass::Mobile => ShellRects {
            class,
            left_pane: None,
            center_well: viewport,
            right_pane: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_rects_desktop_tablet_mobile_and_rail_animation() {
        // Desktop (1280x760)
        let desk = compute_shell_rects(Rect::new(0.0, 0.0, 1280.0, 760.0));
        assert_eq!(desk.class, ViewportClass::Desktop);
        assert_eq!(desk.left_pane, Some(Rect::new(16.0, 16.0, 264.0, 728.0)));
        assert_eq!(desk.right_pane, Some(Rect::new(982.0, 16.0, 282.0, 728.0)));
        assert_eq!(desk.center_well, Rect::new(296.0, 16.0, 670.0, 728.0));

        // Desktop with collapsed right rail (factor = 0.0) expands center well smoothly.
        let collapsed = compute_shell_rects_with_rail(Rect::new(0.0, 0.0, 1280.0, 760.0), 0.0);
        assert_eq!(collapsed.center_well.w, 670.0 + 282.0 + 16.0);

        // Tablet (900x700)
        let tab = compute_shell_rects(Rect::new(0.0, 0.0, 900.0, 700.0));
        assert_eq!(tab.class, ViewportClass::Tablet);
        assert_eq!(tab.left_pane, Some(Rect::new(12.0, 12.0, 248.0, 676.0)));
        assert_eq!(tab.right_pane, None);
        assert_eq!(tab.center_well, Rect::new(272.0, 12.0, 616.0, 676.0));

        // Mobile (390x844)
        let mob_vp = Rect::new(0.0, 44.0, 390.0, 766.0);
        let mob = compute_shell_rects(mob_vp);
        assert_eq!(mob.class, ViewportClass::Mobile);
        assert_eq!(mob.left_pane, None);
        assert_eq!(mob.right_pane, None);
        assert_eq!(mob.center_well, mob_vp);

        // Custom ShellConfig hiding side panes
        let cfg = ShellConfig {
            show_left_pane: false,
            show_right_pane: false,
            ..ShellConfig::default()
        };
        let custom = compute_shell_rects_configured(Rect::new(0.0, 0.0, 1280.0, 760.0), &cfg);
        assert_eq!(custom.left_pane, None);
        assert_eq!(custom.right_pane, None);
        assert_eq!(custom.center_well, Rect::new(16.0, 16.0, 1248.0, 728.0));
    }
}
