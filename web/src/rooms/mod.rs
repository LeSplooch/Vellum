//! Seven interactive Space-JARVIS MK-IV showcase sectors putting every Vellum capability
//! under live GPU spotlight.

pub mod apps;
pub mod motion;
pub mod overview;
pub mod pipeline;
pub mod runtime;
pub mod shaders;
pub mod themes;
pub mod widgets;

use vellum::prelude::*;

use crate::state::{Room, ShowcaseWebApp};

/// Dispatches rendering for the active showcase sector and returns total logical content height.
#[allow(clippy::too_many_arguments)]
pub fn render_active_room(
    app: &mut ShowcaseWebApp,
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    content_rect: Rect,
) -> f32 {
    match app.room {
        Room::Overview => overview::render(app, dl, text, atlas, icons, theme, content_rect),
        Room::Apps => apps::render(app, dl, text, atlas, icons, theme, content_rect),
        Room::Shaders => shaders::render(app, dl, text, atlas, icons, theme, content_rect),
        Room::Pipeline => pipeline::render(app, dl, text, atlas, icons, theme, content_rect),
        Room::Themes => themes::render(app, dl, text, atlas, icons, theme, content_rect),
        Room::Widgets => widgets::render(app, dl, text, atlas, icons, theme, content_rect),
        Room::System => render_system_room(app, dl, text, atlas, icons, theme, content_rect),
    }
}

#[allow(clippy::too_many_arguments)]
fn render_system_room(
    app: &mut ShowcaseWebApp,
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    area: Rect,
) -> f32 {
    let mobile = area.w < 580.0;
    let pad = if mobile { 12.0 } else { 24.0 };
    let max_w = (area.w - pad * 2.0).min(1320.0);
    let ox = area.x + (area.w - max_w) * 0.5;
    let tab_y = area.y + if mobile { 12.0 } else { 18.0 };

    let tab_bar = Rect::new(ox, tab_y, max_w, 44.0);
    dl.chamfer_rect(
        tab_bar,
        8.0,
        theme.palette.card.with_alpha(0.88),
        1.0,
        theme.palette.primary.with_alpha(0.38),
        ChamferMask::DIAGONAL,
    );
    let mobile_tabs;
    let display_tabs: &[TabItem] = if mobile {
        mobile_tabs = vec![
            TabItem::new("motion", "MOTION & SHELL").with_icon(CoreIcon::Play),
            TabItem::new("runtime", "RUNTIME & CRATES").with_icon(CoreIcon::Terminal),
        ];
        &mobile_tabs
    } else {
        &app.system_tabs
    };
    let layout = layout_tabs(tab_bar, display_tabs, &app.system_tab_state);
    if let Some(ind) = layout.indicator_rect {
        if app.system_tab_indicator.value <= 0.01 {
            app.system_tab_indicator.snap(ind.x);
        } else {
            app.system_tab_indicator.set_target(ind.x);
        }
    }
    let ind_x = layout
        .indicator_rect
        .map(|_| app.system_tab_indicator.value);
    app.system_tab_layout = draw_tabs(
        dl,
        text,
        atlas,
        icons,
        theme,
        tab_bar,
        display_tabs,
        &app.system_tab_state,
        ind_x,
    );

    let sub_top = tab_y + 48.0;
    let sub_area = Rect::new(area.x, sub_top, area.w, (area.h - 48.0).max(120.0));
    let sub_h = if app.system_tab_state.active_index == 0 {
        motion::render(app, dl, text, atlas, icons, theme, sub_area)
    } else {
        runtime::render(app, dl, text, atlas, icons, theme, sub_area)
    };
    (sub_top - area.y) + sub_h
}
