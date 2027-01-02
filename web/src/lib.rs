//! 100% Pure-Rust Space-JARVIS MK-IV Vellum Showcase library.
//!
//! Runs identically on WebGPU/WebGL2 (`wasm32` via [`web`]) and native headless GPU verification
//! (`vellum-test::HeadlessHarness`).

#[cfg(target_arch = "wasm32")]
pub mod audio;
pub mod fluid_pass;
pub mod fonts;
pub mod interaction;
pub mod layout;
pub mod raymarch_pass;
pub mod rooms;
pub mod spectrum_pass;
pub mod state;
#[cfg(target_arch = "wasm32")]
mod web;

use vellum::prelude::*;

use crate::layout::{TOP_BAR_H, draw_global_overlays, draw_tablet_nav, draw_top_bar, sub_nav_height};
use crate::rooms::render_active_room;
use crate::state::{ShowcaseWebApp, hud_page_scroll_config};

/// Renders one complete Space-JARVIS MK-IV showcase frame into `dl`.
///
/// Shared verbatim between the live `wasm32` browser runtime and native headless GPU visual tests.
pub fn render_showcase_frame(
    app: &mut ShowcaseWebApp,
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
) {
    let theme = app.current_theme();
    let w = app.viewport.width.max(320.0);
    let h = app.viewport.height.max(320.0);
    let animate = app.is_hud_animated();

    dl.reset(w, h, app.scale_factor);
    dl.set_time(app.elapsed_secs as f32);
    app.hits.clear();
    app.overlay_hits.clear();
    app.page_scroll_layout = None;
    app.recovery_log_scroll_layout = None;
    app.ide_notes_scroll_layout = None;

    // 0. Volumetric atmospheric depth backdrop (FX Mode 16) + Space-JARVIS tactical grid (FX Mode 13)
    draw_atmospheric_backdrop(
        dl,
        &theme,
        Rect::new(0.0, 0.0, w, h),
        app.elapsed_secs as f32,
        animate,
    );
    let grid_glow = if theme.scheme == ColorScheme::Light {
        0.28
    } else if theme.ambient_effects {
        0.72
    } else {
        0.40
    };
    dl.hud_grid(
        Rect::new(0.0, 0.0, w, h),
        48.0,
        if animate { 1.0 } else { 0.0 },
        grid_glow,
        theme.palette.primary,
        theme.palette.primary_soft,
    );

    // 1. Scrollable room content area below sticky HUD header (+ tablet sub-nav if active)
    let top_reserved = TOP_BAR_H + sub_nav_height(w);
    let content_vp = Rect::new(0.0, top_reserved, w, (h - top_reserved).max(120.0));
    app.page_viewport_rect = content_vp;
    let scroll_off = app.page_scroll.offset().max(0.0);
    let scrollbar_reserve = if w < 600.0 { 8.0 } else { 14.0 };

    dl.push_clip(content_vp);
    let content_rect = Rect::new(
        0.0,
        top_reserved - scroll_off,
        (w - scrollbar_reserve).max(280.0),
        content_vp.h,
    );
    let total_h = render_active_room(app, dl, text, atlas, icons, &theme, content_rect);
    dl.pop_clip();

    app.page_content_h = total_h;
    let page_cfg = hud_page_scroll_config(w);
    let page_lay = ScrollArea::layout(content_vp, total_h, &page_cfg, &mut app.page_scroll);
    if page_lay.scrollable {
        app.page_scroll_layout = Some(page_lay);
        draw_hud_scrollbar(dl, &theme, &page_lay, &app.page_scroll);
    }

    // 2. Sticky Space-JARVIS HUD header & tablet sector strip rendered ABOVE scrolled content
    draw_tablet_nav(app, dl, text, atlas, icons, &theme);
    draw_top_bar(app, dl, text, atlas, icons, &theme);

    // 3. Floating Z3 overlays (mobile command drawer, holo telemetry popover, dropdown, modal, toast)
    draw_global_overlays(app, dl, text, atlas, icons, &theme);

    // 4. Global Command Palette (Ctrl+K / Cmd+K) rendered strictly last above all overlays
    if app.command_palette.open {
        let vp = Rect::new(0.0, 0.0, w, h);
        app.command_palette_layout = draw_command_palette(
            dl,
            text,
            atlas,
            icons,
            &theme,
            vp,
            &app.command_palette_items,
            &mut app.command_palette,
            app.pointer,
            0.016,
        );
    }
}
