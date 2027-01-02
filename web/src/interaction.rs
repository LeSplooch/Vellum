//! Pure-Rust event routing for all 7 Space-JARVIS MK-IV showcase sectors, 6 live interactive
//! apps, interactive chamfered HUD scrollbars (page, 100k VirtualList, Recovery log, IDE notes),
//! overlays, sliders, draggable 3D PBR raymarcher, vortex fluid field, DAW sequencer/faders,
//! CAD nodes, Finance crosshair/orders, tactile spring choreography, SplitPane, Dropdown,
//! AnimatedPresence Dialog, and TextInputState.

use vellum::prelude::*;

use crate::layout::TOP_BAR_H;
use crate::state::{
    ActiveRipple, HitId, HostCommand, MOTION_PRESETS, Room, ShaderMode, ShowcaseAppId,
    ShowcaseWebApp, SliderDrag, ThemePreset, TouchScrollTarget, hud_card_scroll_config,
    hud_page_scroll_config,
};

fn decode_slider(id: &HitId) -> Option<SliderDrag> {
    match id {
        HitId::RegisterSlot(100) => Some(SliderDrag::SdfRadiusTL),
        HitId::RegisterSlot(101) => Some(SliderDrag::SdfRadiusTR),
        HitId::RegisterSlot(102) => Some(SliderDrag::SdfRadiusBR),
        HitId::RegisterSlot(103) => Some(SliderDrag::SdfRadiusBL),
        HitId::RegisterSlot(104) => Some(SliderDrag::SdfShadowBlur),
        HitId::RegisterSlot(105) => Some(SliderDrag::SdfSheen),
        HitId::RegisterSlot(106) => Some(SliderDrag::FxSpoilerReveal),
        HitId::RegisterSlot(107) => Some(SliderDrag::FxGaugeValue),
        HitId::RegisterSlot(108) => Some(SliderDrag::SpectrumGain),
        HitId::RegisterSlot(109) => Some(SliderDrag::SpectrumBpm),
        HitId::RegisterSlot(110) => Some(SliderDrag::ThemeLerpT),
        HitId::RegisterSlot(111) => Some(SliderDrag::WidgetSlider),
        HitId::RegisterSlot(112) => Some(SliderDrag::SpringStiffness),
        HitId::RegisterSlot(113) => Some(SliderDrag::SpringDamping),
        HitId::RegisterSlot(114) => Some(SliderDrag::ShellWidth),
        HitId::RegisterSlot(115) => Some(SliderDrag::ShellRightRail),
        HitId::RegisterSlot(116) => Some(SliderDrag::FxRingPct),
        HitId::RegisterSlot(117) => Some(SliderDrag::FxRingThick),
        HitId::RegisterSlot(118) => Some(SliderDrag::FxRingHandle),
        HitId::RegisterSlot(119) => Some(SliderDrag::RaymarchRoughness),
        HitId::RegisterSlot(120) => Some(SliderDrag::FluidTurbulence),
        HitId::RegisterSlot(121) => Some(SliderDrag::FxChamferPx),
        HitId::RegisterSlot(122) => Some(SliderDrag::FxGridSpacing),
        HitId::RegisterSlot(123) => Some(SliderDrag::FxGridGlow),
        HitId::RegisterSlot(124) => Some(SliderDrag::FxArcSweep),
        HitId::RegisterSlot(125) => Some(SliderDrag::FxArcThick),
        HitId::RegisterSlot(126) => Some(SliderDrag::FxRadarTrail),
        HitId::RegisterSlot(127) => Some(SliderDrag::FxBackdropIntensity),
        HitId::RegisterSlot(128) => Some(SliderDrag::FxBackdropVignette),
        _ => None,
    }
}

fn apply_slider_value(app: &mut ShowcaseWebApp, drag: SliderDrag, rect: Rect, x: f32) {
    let frac = ((x - rect.x) / rect.w.max(1.0)).clamp(0.0, 1.0);
    match drag {
        SliderDrag::SdfRadiusTL => app.sdf_radii[0] = (frac * 56.0).round(),
        SliderDrag::SdfRadiusTR => app.sdf_radii[1] = (frac * 56.0).round(),
        SliderDrag::SdfRadiusBR => app.sdf_radii[2] = (frac * 56.0).round(),
        SliderDrag::SdfRadiusBL => app.sdf_radii[3] = (frac * 56.0).round(),
        SliderDrag::SdfShadowBlur => app.sdf_shadow_blur = (frac * 40.0).round(),
        SliderDrag::SdfSheen => app.sdf_sheen = frac * 0.25,
        SliderDrag::FxSpoilerReveal => {
            app.fx_spoiler_reveal = frac;
            app.fx_spoiler_target = frac;
        }
        SliderDrag::FxGaugeValue => app.fx_gauge_value = frac,
        SliderDrag::FxRingPct => app.fx_ring_pct = frac,
        SliderDrag::FxRingThick => app.fx_ring_thickness = 2.0 + frac * 24.0,
        SliderDrag::FxRingHandle => app.fx_ring_handle = frac * 14.0,
        SliderDrag::FxChamferPx => app.fx_chamfer_px = (frac * 44.0).round(),
        SliderDrag::FxGridSpacing => app.fx_grid_spacing = (18.0 + frac * 70.0).round(),
        SliderDrag::FxGridGlow => app.fx_grid_glow = frac,
        SliderDrag::FxArcSweep => app.fx_arc_sweep = 0.35 + frac * (std::f32::consts::TAU - 0.35),
        SliderDrag::FxArcThick => app.fx_arc_thick = 2.0 + frac * 20.0,
        SliderDrag::FxRadarTrail => {
            app.fx_radar_trail = 0.30 + frac * (std::f32::consts::PI - 0.30)
        }
        SliderDrag::FxBackdropIntensity => app.fx_backdrop_intensity = frac * 1.4,
        SliderDrag::FxBackdropVignette => app.fx_backdrop_vignette = frac * 0.85,
        SliderDrag::SpectrumGain => app.spectrum_gain = 0.15 + frac * 1.05,
        SliderDrag::SpectrumBpm => app.spectrum_bpm = (72.0 + frac * 102.0).round(),
        SliderDrag::ThemeLerpT => {
            app.lerp_t = frac;
            app.lerp_animating = false;
        }
        SliderDrag::WidgetSlider => app.widget_slider_state.value = (frac * 100.0).round(),
        SliderDrag::SpringStiffness => {
            app.spring_stiffness = (80.0 + frac * 620.0).round();
            app.spring_preset_idx = usize::MAX;
        }
        SliderDrag::SpringDamping => {
            app.spring_damping = (6.0 + frac * 54.0).round();
            app.spring_preset_idx = usize::MAX;
        }
        SliderDrag::ShellWidth => app.shell_sim_width = (360.0 + frac * 1080.0).round(),
        SliderDrag::ShellRightRail => app.shell_right_rail = frac,
        SliderDrag::RaymarchRoughness => app.rm_roughness = 0.06 + frac * (0.85 - 0.06),
        SliderDrag::FluidTurbulence => app.fluid_turbulence = 0.40 + frac * (2.00 - 0.40),
    }
}

fn apply_daw_fader(app: &mut ShowcaseWebApp, idx: usize, rect: Rect, y: f32) {
    if idx < app.daw_faders.len() {
        let val = (1.0 - (y - rect.y) / rect.h.max(1.0)).clamp(0.0, 1.0);
        app.daw_faders[idx] = val;
    }
}

fn apply_cad_drag(app: &mut ShowcaseWebApp, idx: usize, offset: Point, x: f32, y: f32) {
    if idx >= app.cad_nodes.len() {
        return;
    }
    let canvas = app.cad_canvas_rect;
    let mobile = canvas.w < 520.0;
    let nw = if canvas.w < 440.0 {
        98.0
    } else if mobile {
        114.0
    } else {
        136.0
    };
    let nh = if mobile { 68.0 } else { 78.0 };
    let usable_w = (canvas.w - nw).max(20.0);
    let usable_h = (canvas.h - nh).max(20.0);
    let nx = ((x - offset.x - canvas.x) / usable_w).clamp(0.01, 0.98);
    let ny = ((y - offset.y - canvas.y) / usable_h).clamp(0.02, 0.98);
    app.cad_nodes[idx].x = nx;
    app.cad_nodes[idx].y = ny;
}

/// Topmost hit target under `(x, y)` respecting overlays first.
pub fn hit_test(app: &ShowcaseWebApp, x: f32, y: f32) -> Option<(HitId, Rect, CursorKind)> {
    if !app.overlay_hits.is_empty() {
        for h in app.overlay_hits.iter().rev() {
            if h.rect.contains(x, y) {
                return Some((h.id.clone(), h.rect, h.cursor));
            }
        }
    }
    for h in app.hits.iter().rev() {
        if h.rect.contains(x, y) {
            return Some((h.id.clone(), h.rect, h.cursor));
        }
    }
    None
}

/// Returns `true` if a touch starting at `(x, y)` landed on a direct-manipulation drag widget
/// or an interactive chamfered HUD scrollbar track.
pub fn is_direct_drag_hit(app: &ShowcaseWebApp, x: f32, y: f32) -> bool {
    if app.mobile_menu_open
        || app.telemetry_open
        || app.widget_dialog_open
        || app.widget_dropdown_state.open
    {
        return false;
    }
    let touches_track = |lay: Option<ScrollAreaLayout>| -> bool {
        lay.is_some_and(|l| l.scrollable && l.track_rect.inset_xy(-10.0, -4.0).contains(x, y))
    };
    if touches_track(app.page_scroll_layout)
        || touches_track(app.recovery_log_scroll_layout)
        || touches_track(app.ide_notes_scroll_layout)
    {
        return true;
    }
    if app.room == Room::Widgets && app.widget_tab_state.active_index == 1 {
        let vr = app.vlist_viewport_rect;
        if vr.w > 24.0
            && vr.h > 24.0
            && Rect::new(vr.right() - 24.0, vr.y, 28.0, vr.h).contains(x, y)
        {
            return true;
        }
    }
    let Some((id, _, _)) = hit_test(app, x, y) else {
        return false;
    };
    if decode_slider(&id).is_some() {
        return true;
    }
    match id {
        HitId::DawFader(_)
        | HitId::CadNodeDrag(_)
        | HitId::RaymarchViewport
        | HitId::FluidViewport => true,
        HitId::SpringArena => {
            let r = app.spring_arena_rect;
            if r.w > 1.0 && r.h > 1.0 {
                let px = r.x + app.spring_puck.x.value * r.w;
                let py = r.y + app.spring_puck.y.value * r.h;
                (x - px).hypot(y - py) < 46.0
            } else {
                false
            }
        }
        HitId::ShaderStage => matches!(app.shader_mode, ShaderMode::FxCoin | ShaderMode::FxDie),
        _ => false,
    }
}

/// Clears every active drag/hover state cleanly (used on `touchcancel` / `pointercancel`).
pub fn cancel_active_drags(app: &mut ShowcaseWebApp) {
    let reduced = app.reduced_motion || app.motion_intensity.is_reduced();
    app.pointer_down = false;
    app.hovered_hit = None;
    app.direct_drag_touch_id = None;
    app.touch_router.cancel();
    app.active_slider = None;
    app.dragging_daw_fader = None;
    app.dragging_cad_node = None;
    app.dragging_rm = false;
    app.dragging_fluid = false;
    app.dragging_shader_3d = false;
    app.squash_spring.set_pressed(false, reduced);
    if app.dragging_puck {
        app.dragging_puck = false;
        app.spring_puck.set_target(0.5, 0.5);
    }
    app.vlist_split_state.dragging = false;
    app.vlist_state.scrollbar_dragging = false;
    app.page_scroll.scrollbar_dragging = false;
    app.recovery_log_scroll.scrollbar_dragging = false;
    app.ide_notes_scroll.scrollbar_dragging = false;
}

fn dispatch_scrollbar_pointer_move(app: &mut ShowcaseWebApp, event: &UiEvent) -> (bool, bool) {
    let cfg = hud_page_scroll_config(app.viewport.width);
    let card_cfg = hud_card_scroll_config();
    let mut consumed = false;
    let mut hover_changed = false;

    macro_rules! drag_scroll {
        ($layout:expr, $state:expr, $c:expr) => {{
            if let Some(lay) = $layout {
                let c = ScrollArea::handle_event(event, &lay, &$c, &mut $state);
                return (c, true);
            }
            $state.scrollbar_dragging = false;
            $state.scrollbar_hovered = false;
            return (false, true);
        }};
    }

    if app.recovery_log_scroll.scrollbar_dragging {
        drag_scroll!(app.recovery_log_scroll_layout, app.recovery_log_scroll, card_cfg);
    }
    if app.ide_notes_scroll.scrollbar_dragging {
        drag_scroll!(app.ide_notes_scroll_layout, app.ide_notes_scroll, card_cfg);
    }
    if app.page_scroll.scrollbar_dragging {
        drag_scroll!(app.page_scroll_layout, app.page_scroll, cfg);
    }

    macro_rules! check_scroll {
        ($layout:expr, $state:expr, $c:expr) => {
            if let Some(lay) = $layout {
                let prev_hov = $state.scrollbar_hovered;
                if ScrollArea::handle_event(event, &lay, &$c, &mut $state) {
                    consumed = true;
                }
                if prev_hov != $state.scrollbar_hovered {
                    hover_changed = true;
                }
            } else if $state.scrollbar_hovered || $state.scrollbar_dragging {
                $state.scrollbar_hovered = false;
                $state.scrollbar_dragging = false;
                hover_changed = true;
            }
        };
    }

    check_scroll!(app.recovery_log_scroll_layout, app.recovery_log_scroll, card_cfg);
    check_scroll!(app.ide_notes_scroll_layout, app.ide_notes_scroll, card_cfg);
    check_scroll!(app.page_scroll_layout, app.page_scroll, cfg);
    (consumed, hover_changed)
}

fn dispatch_scrollbar_pointer_down(app: &mut ShowcaseWebApp, event: &UiEvent) -> bool {
    if let UiEvent::PointerDown { y, .. } = event
        && *y < TOP_BAR_H
    {
        return false;
    }
    if app.mobile_menu_open || app.telemetry_open || app.widget_dialog_open {
        return false;
    }
    let cfg = hud_page_scroll_config(app.viewport.width);
    let card_cfg = hud_card_scroll_config();
    if let Some(lay) = app.recovery_log_scroll_layout
        && ScrollArea::handle_event(event, &lay, &card_cfg, &mut app.recovery_log_scroll)
    {
        return true;
    }
    if let Some(lay) = app.ide_notes_scroll_layout
        && ScrollArea::handle_event(event, &lay, &card_cfg, &mut app.ide_notes_scroll)
    {
        return true;
    }
    if let Some(lay) = app.page_scroll_layout
        && ScrollArea::handle_event(event, &lay, &cfg, &mut app.page_scroll)
    {
        return true;
    }
    false
}

fn dispatch_scrollbar_pointer_up(app: &mut ShowcaseWebApp, event: &UiEvent) -> bool {
    let cfg = hud_page_scroll_config(app.viewport.width);
    let card_cfg = hud_card_scroll_config();
    let mut released = false;
    macro_rules! rel {
        ($layout:expr, $state:expr, $c:expr) => {
            if let Some(lay) = $layout {
                released |= ScrollArea::handle_event(event, &lay, &$c, &mut $state);
            } else if $state.scrollbar_dragging {
                $state.scrollbar_dragging = false;
                released = true;
            }
        };
    }
    rel!(app.recovery_log_scroll_layout, app.recovery_log_scroll, card_cfg);
    rel!(app.ide_notes_scroll_layout, app.ide_notes_scroll, card_cfg);
    rel!(app.page_scroll_layout, app.page_scroll, cfg);
    released
}

fn try_nested_wheel(
    layout: Option<ScrollAreaLayout>,
    state: &mut ScrollAreaState,
    pointer: Point,
    delta: f32,
) -> bool {
    let Some(lay) = layout else {
        return false;
    };
    if pointer.y < TOP_BAR_H || !lay.scrollable || !lay.viewport.contains(pointer.x, pointer.y) {
        return false;
    }
    let at_top = state.offset() <= 0.5 && delta < 0.0;
    let at_bot = state.offset() >= state.max_offset() - 0.5 && delta > 0.0;
    if at_top || at_bot {
        return false;
    }
    state.scroll_by(delta);
    true
}

fn resolve_touch_target(app: &ShowcaseWebApp, pos: Point) -> TouchScrollTarget {
    if !app.mobile_menu_open && !app.telemetry_open && !app.widget_dialog_open {
        if let Some(lay) = app.recovery_log_scroll_layout
            && lay.scrollable
            && lay.viewport.contains(pos.x, pos.y)
        {
            return TouchScrollTarget::RecoveryLog;
        }
        if let Some(lay) = app.ide_notes_scroll_layout
            && lay.scrollable
            && lay.viewport.contains(pos.x, pos.y)
        {
            return TouchScrollTarget::IdeNotes;
        }
        if app.room == Room::Widgets
            && app.widget_tab_state.active_index == 1
            && app.vlist_viewport_rect.contains(pos.x, pos.y)
        {
            return TouchScrollTarget::VList;
        }
    }
    TouchScrollTarget::Page
}

/// Processes a `UiEvent` and returns `(needs_redraw, cursor)`.
pub fn handle_ui_event(
    app: &mut ShowcaseWebApp,
    event: UiEvent,
    text: &mut TextEngine,
    theme: &Theme,
) -> (bool, CursorKind) {
    // Global Ctrl+K / Cmd+K Command Palette toggle (always works even when a text field is focused)
    if let UiEvent::KeyDown {
        key: Key::Character(ref c),
        mods,
    } = event
        && (mods.ctrl || mods.logo)
        && (c == "k" || c == "K")
    {
        app.command_palette.toggle(&app.command_palette_items);
        if app.command_palette.open {
            app.unfocus_all_inputs();
        }
        return (true, CursorKind::Default);
    }

    // Intercept all pointer/keyboard/scroll events when Command Palette is open
    if app.command_palette.open {
        if let UiEvent::PointerMove { x, y } = event {
            app.pointer = Point::new(x, y);
        }
        if let Some(chosen_idx) = handle_command_palette_event(
            &event,
            &app.command_palette_items,
            &mut app.command_palette,
            &app.command_palette_layout,
        ) {
            dispatch_command_palette_choice(app, chosen_idx);
        }
        return (true, CursorKind::Default);
    }

    // 0. Unified single-finger touch router (direct-drag widgets vs scroll/fling/tap)
    match event {
        UiEvent::TouchStart { id, x, y } => {
            if app.direct_drag_touch_id.is_some() || app.touch_router.is_active() {
                return (false, CursorKind::Default);
            }
            app.pointer = Point::new(x, y);
            app.page_scroll.scroll.content_height = app.page_content_h;
            app.page_scroll.scroll.viewport_height = app.page_viewport_rect.h;
            if is_direct_drag_hit(app, x, y) {
                app.direct_drag_touch_id = Some(id);
                return handle_ui_event(
                    app,
                    UiEvent::PointerDown {
                        x,
                        y,
                        button: MouseButton::Left,
                    },
                    text,
                    theme,
                );
            }
            let target = resolve_touch_target(app, Point::new(x, y));
            let res = app.touch_router.route_event(
                &event,
                |_| target,
                |t| match t {
                    TouchScrollTarget::Page => Some(&mut app.page_scroll.scroll),
                    TouchScrollTarget::VList => Some(&mut app.vlist_state.scroll),
                    TouchScrollTarget::RecoveryLog => Some(&mut app.recovery_log_scroll.scroll),
                    TouchScrollTarget::IdeNotes => Some(&mut app.ide_notes_scroll.scroll),
                },
            );
            app.hovered_hit = hit_test(app, x, y).map(|(hit_id, _, _)| hit_id);
            return (res.is_consumed(), CursorKind::Default);
        }
        UiEvent::TouchMove { id, x, y } => {
            if app.direct_drag_touch_id == Some(id) {
                return handle_ui_event(app, UiEvent::PointerMove { x, y }, text, theme);
            }
            app.pointer = Point::new(x, y);
            app.page_scroll.scroll.content_height = app.page_content_h;
            app.page_scroll.scroll.viewport_height = app.page_viewport_rect.h;
            let res = app.touch_router.route_event(
                &event,
                |_| TouchScrollTarget::Page,
                |t| match t {
                    TouchScrollTarget::Page => Some(&mut app.page_scroll.scroll),
                    TouchScrollTarget::VList => Some(&mut app.vlist_state.scroll),
                    TouchScrollTarget::RecoveryLog => Some(&mut app.recovery_log_scroll.scroll),
                    TouchScrollTarget::IdeNotes => Some(&mut app.ide_notes_scroll.scroll),
                },
            );
            if matches!(res, TouchTapResult::Scrolled { .. }) {
                app.hovered_hit = None;
                return (true, CursorKind::Default);
            }
            return (false, CursorKind::Default);
        }
        UiEvent::TouchEnd { id, x, y } => {
            if app.direct_drag_touch_id == Some(id) {
                app.direct_drag_touch_id = None;
                let (d, _) = handle_ui_event(
                    app,
                    UiEvent::PointerUp {
                        x,
                        y,
                        button: MouseButton::Left,
                    },
                    text,
                    theme,
                );
                app.hovered_hit = None;
                return (d, CursorKind::Default);
            }
            app.pointer = Point::new(x, y);
            let res = app.touch_router.route_event(
                &event,
                |_| TouchScrollTarget::Page,
                |t| match t {
                    TouchScrollTarget::Page => Some(&mut app.page_scroll.scroll),
                    TouchScrollTarget::VList => Some(&mut app.vlist_state.scroll),
                    TouchScrollTarget::RecoveryLog => Some(&mut app.recovery_log_scroll.scroll),
                    TouchScrollTarget::IdeNotes => Some(&mut app.ide_notes_scroll.scroll),
                },
            );
            match res {
                TouchTapResult::Tap { pos, .. } => {
                    let (d1, _) = handle_ui_event(
                        app,
                        UiEvent::PointerDown {
                            x: pos.x,
                            y: pos.y,
                            button: MouseButton::Left,
                        },
                        text,
                        theme,
                    );
                    let (d2, _) = handle_ui_event(
                        app,
                        UiEvent::PointerUp {
                            x: pos.x,
                            y: pos.y,
                            button: MouseButton::Left,
                        },
                        text,
                        theme,
                    );
                    app.hovered_hit = None;
                    return (d1 || d2, CursorKind::Default);
                }
                TouchTapResult::EndedDrag { .. } => {
                    app.hovered_hit = None;
                    return (true, CursorKind::Default);
                }
                _ => return (false, CursorKind::Default),
            }
        }
        UiEvent::TouchCancel { id } => {
            if app.direct_drag_touch_id == Some(id) {
                cancel_active_drags(app);
                return (true, CursorKind::Default);
            }
            let res = app.touch_router.route_event(
                &event,
                |_| TouchScrollTarget::Page,
                |_| None,
            );
            if matches!(res, TouchTapResult::Cancelled { .. }) {
                app.hovered_hit = None;
                return (true, CursorKind::Default);
            }
            return (false, CursorKind::Default);
        }
        _ => {}
    }

    let mut cursor = CursorKind::Default;

    // 1. Handle SplitPane drag / hover in Widgets -> VirtualList tab
    if app.room == Room::Widgets
        && app.widget_tab_state.active_index == 1
        && app.viewport.width >= 920.0
        && !app.widget_dialog_open
        && !app.telemetry_open
    {
        let sp_cur = SplitPane::handle_event(
            &event,
            app.vlist_split_rect,
            &app.vlist_split_cfg,
            &mut app.vlist_split_state,
        );
        if app.vlist_split_state.dragging || sp_cur != CursorKind::Default {
            cursor = sp_cur;
            if app.vlist_split_state.dragging {
                return (true, cursor);
            }
        }
    }

    // 2. Handle Widgets Dropdown open menu events before base content
    if app.room == Room::Widgets
        && app.widget_tab_state.active_index == 0
        && app.widget_dropdown_state.open
        && !app.widget_dialog_open
    {
        let vp = Rect::new(0.0, 0.0, app.viewport.width, app.viewport.height);
        let was_open = app.widget_dropdown_state.open;
        let picked = handle_dropdown_event(
            &event,
            app.widget_dropdown_trigger,
            vp,
            &app.widget_dropdown_opts,
            &mut app.widget_dropdown_state,
            false,
        );
        if picked.is_some() || app.widget_dropdown_state.open != was_open {
            return (true, CursorKind::Pointer);
        }
    }

    // 3. Handle Widgets TabBar & System TabBar events
    if !app.widget_dialog_open
        && !app.telemetry_open
        && !app.mobile_menu_open
        && !app.widget_dropdown_state.open
    {
        if app.room == Room::Widgets
            && handle_tabs_event(
                &event,
                &app.widget_tab_layout,
                &app.widget_tabs,
                &mut app.widget_tab_state,
            )
            .is_some()
        {
            app.unfocus_all_inputs();
            return (true, CursorKind::Pointer);
        }
        if app.room == Room::System
            && handle_tabs_event(
                &event,
                &app.system_tab_layout,
                &app.system_tabs,
                &mut app.system_tab_state,
            )
            .is_some()
        {
            app.page_scroll.scroll_to_top();
            app.unfocus_all_inputs();
            return (true, CursorKind::Pointer);
        }
    }

    // 4. Handle VirtualList wheel/scrollbar scrolling when pointer is over list viewport or dragging
    if app.room == Room::Widgets
        && app.widget_tab_state.active_index == 1
        && !app.widget_dialog_open
        && !app.telemetry_open
        && !app.mobile_menu_open
    {
        let in_list = app.vlist_viewport_rect.contains(app.pointer.x, app.pointer.y)
            || app.vlist_state.scrollbar_dragging;
        if in_list
            && VirtualList::handle_event(&event, app.vlist_viewport_rect, &mut app.vlist_state)
        {
            let cur = if app.vlist_state.scrollbar_dragging {
                CursorKind::Grabbing
            } else if app.vlist_state.scrollbar_hovered {
                CursorKind::Grab
            } else {
                CursorKind::Default
            };
            return (true, cur);
        }
    }

    match event {
        UiEvent::PointerMove { x, y } => {
            app.pointer = Point::new(x, y);

            // Interactive HUD scrollbar hover & drag first
            let (sb_consumed, sb_hover_changed) = dispatch_scrollbar_pointer_move(app, &event);
            if sb_consumed {
                return (true, CursorKind::Grabbing);
            }

            if let Some((drag, rect)) = app.active_slider {
                apply_slider_value(app, drag, rect, x);
                return (true, CursorKind::Grabbing);
            }

            if let Some((idx, rect)) = app.dragging_daw_fader {
                apply_daw_fader(app, idx, rect, y);
                return (true, CursorKind::Grabbing);
            }

            if let Some((idx, offset)) = app.dragging_cad_node {
                apply_cad_drag(app, idx, offset, x, y);
                return (true, CursorKind::Grabbing);
            }

            if app.dragging_rm {
                let dx = x - app.last_drag_pos.x;
                let dy = y - app.last_drag_pos.y;
                app.last_drag_pos = Point::new(x, y);
                app.rm_yaw += dx * 0.011;
                app.rm_pitch = (app.rm_pitch + dy * 0.0085).clamp(0.04, 1.05);
                return (true, CursorKind::Grabbing);
            }

            if app.dragging_fluid {
                let dx = x - app.last_drag_pos.x;
                let dy = y - app.last_drag_pos.y;
                if dx.hypot(dy) >= 8.0 {
                    app.last_drag_pos = Point::new(x, y);
                    let r = app.fluid_viewport_rect;
                    if r.w > 1.0 && r.h > 1.0 {
                        let uv_x = (x - r.x) / r.w;
                        let uv_y = (y - r.y) / r.h;
                        let spin = if dx >= 0.0 { 1.0 } else { -1.0 };
                        app.inject_fluid_vortex(uv_x, uv_y, spin);
                        let reduced = app.reduced_motion || app.motion_intensity.is_reduced();
                        let col = match app.fluid_palette {
                            1 => Color::from_hex(0x4ADE80),
                            2 => Color::from_hex(0xB45309),
                            3 => Color::from_hex(0xA78BFA),
                            _ => Color::from_hex(0xFFB22E),
                        };
                        app.fluid_particles.emit_sparkle_burst(x, y, col, 3, reduced);
                    }
                }
                return (true, CursorKind::Grabbing);
            }

            if matches!(app.room, Room::Overview | Room::Apps)
                && app.active_showcase_app == ShowcaseAppId::DaylightFinance
            {
                let pr = app.finance_plot_rect;
                if pr.w > 10.0 && pr.contains(x, y) && !app.finance_candles.is_empty() {
                    let frac = ((x - pr.x) / pr.w).clamp(0.0, 0.999);
                    let idx = (frac * app.finance_candles.len() as f32) as usize;
                    app.finance_hover_candle = Some(idx.min(app.finance_candles.len() - 1));
                } else {
                    app.finance_hover_candle = None;
                }
            }

            if app.dragging_shader_3d {
                let dx = x - app.last_drag_pos.x;
                let dy = y - app.last_drag_pos.y;
                app.last_drag_pos = Point::new(x, y);
                if app.shader_mode == ShaderMode::FxCoin {
                    app.fx_coin_flip += dy * 0.024;
                    app.fx_coin_tilt += dx * 0.016;
                } else if app.shader_mode == ShaderMode::FxDie {
                    app.fx_die_ry += dx * 0.018;
                    app.fx_die_rx += dy * 0.018;
                }
                return (true, CursorKind::Grabbing);
            }

            if app.dragging_puck {
                let r = app.spring_arena_rect;
                if r.w > 1.0 && r.h > 1.0 {
                    let nx = ((x - r.x) / r.w).clamp(0.06, 0.94);
                    let ny = ((y - r.y) / r.h).clamp(0.10, 0.90);
                    let dx = (x - app.last_drag_pos.x) / r.w;
                    let dy = (y - app.last_drag_pos.y) / r.h;
                    app.last_drag_pos = Point::new(x, y);
                    app.spring_puck.x.value = nx;
                    app.spring_puck.y.value = ny;
                    app.spring_puck.x.velocity = (dx * 42.0).clamp(-14.0, 14.0);
                    app.spring_puck.y.velocity = (dy * 42.0).clamp(-14.0, 14.0);
                    app.spring_puck.set_target(nx, ny);
                }
                return (true, CursorKind::Grabbing);
            }

            if app.is_hovering_any_scrollbar() {
                return (true, CursorKind::Grab);
            }

            let found = hit_test(app, x, y);
            let next_hit = found.as_ref().map(|(id, _, _)| id.clone());
            let prev_candle = app.finance_hover_candle;
            let finance_changed = matches!(app.room, Room::Overview | Room::Apps)
                && app.active_showcase_app == ShowcaseAppId::DaylightFinance
                && (app.finance_plot_rect.contains(x, y) || prev_candle.is_some());
            let changed = sb_hover_changed || next_hit != app.hovered_hit || finance_changed;
            app.hovered_hit = next_hit;
            if let Some(HitId::VListRow(idx)) = app.hovered_hit {
                app.vlist_hovered_row = Some(idx);
            } else {
                app.vlist_hovered_row = None;
            }
            if let Some((_, _, c)) = found {
                cursor = c;
            }
            (changed, cursor)
        }

        UiEvent::PointerDown {
            x,
            y,
            button: MouseButton::Left,
        } => {
            app.pointer = Point::new(x, y);
            app.pointer_down = true;
            app.last_drag_pos = Point::new(x, y);

            // Interactive HUD scrollbar thumb/track click first
            if dispatch_scrollbar_pointer_down(app, &event) {
                return (true, CursorKind::Grabbing);
            }

            let hit = hit_test(app, x, y);

            if app.telemetry_open {
                let inside_overlay = app.overlay_hits.iter().any(|h| h.rect.contains(x, y));
                let is_toggle = matches!(
                    hit.as_ref().map(|(id, _, _)| id),
                    Some(HitId::TelemetryToggle)
                );
                if !inside_overlay && !is_toggle {
                    app.telemetry_open = false;
                    return (true, CursorKind::Default);
                }
            }
            if app.mobile_menu_open {
                let inside_overlay = app.overlay_hits.iter().any(|h| h.rect.contains(x, y));
                let is_toggle = matches!(
                    hit.as_ref().map(|(id, _, _)| id),
                    Some(HitId::MobileMenuToggle)
                );
                if !inside_overlay && !is_toggle {
                    app.mobile_menu_open = false;
                    return (true, CursorKind::Default);
                }
            }

            let Some((id, rect, c)) = hit else {
                app.unfocus_all_inputs();
                return (true, CursorKind::Default);
            };
            cursor = c;

            if let Some(drag) = decode_slider(&id) {
                app.active_slider = Some((drag, rect.inset_xy(4.0, 4.0)));
                apply_slider_value(app, drag, rect.inset_xy(4.0, 4.0), x);
                return (true, CursorKind::Grabbing);
            }

            if let HitId::DawFader(idx) = id {
                app.dragging_daw_fader = Some((idx, rect));
                apply_daw_fader(app, idx, rect, y);
                return (true, CursorKind::Grabbing);
            }

            if let HitId::CadNodeDrag(idx) = id {
                app.cad_selected = idx;
                app.dragging_cad_node = Some((idx, Point::new(x - rect.x, y - rect.y)));
                return (true, CursorKind::Grabbing);
            }

            match id {
                HitId::WidgetSingleInput => {
                    app.unfocus_all_inputs();
                    app.widget_input.focused = true;
                    let byte = app.widget_input_hit.hit_test_xy(x, y);
                    app.widget_input.set_cursor_byte(byte, false);
                    return (true, CursorKind::Text);
                }
                HitId::VListFilterInput => {
                    app.unfocus_all_inputs();
                    app.vlist_filter.focused = true;
                    let byte = app.vlist_filter_hit.hit_test_xy(x, y);
                    app.vlist_filter.set_cursor_byte(byte, false);
                    return (true, CursorKind::Text);
                }
                HitId::IconFilterInput => {
                    app.unfocus_all_inputs();
                    app.icon_filter.focused = true;
                    let byte = app.icon_filter_hit.hit_test_xy(x, y);
                    app.icon_filter.set_cursor_byte(byte, false);
                    return (true, CursorKind::Text);
                }
                HitId::IdeCommentInput => {
                    app.unfocus_all_inputs();
                    app.ide_comment.focused = true;
                    let byte = app.ide_comment_hit.hit_test_xy(x, y);
                    app.ide_comment.set_cursor_byte(byte, false);
                    return (true, CursorKind::Text);
                }
                _ => {
                    app.unfocus_all_inputs();
                }
            }

            dispatch_click(app, id, x, y, text, theme);
            (true, cursor)
        }

        UiEvent::PointerUp { .. } => {
            let released = dispatch_scrollbar_pointer_up(app, &event);
            let reduced = app.reduced_motion || app.motion_intensity.is_reduced();
            app.pointer_down = false;
            app.active_slider = None;
            app.dragging_daw_fader = None;
            app.dragging_cad_node = None;
            app.dragging_rm = false;
            app.dragging_fluid = false;
            app.dragging_shader_3d = false;
            app.squash_spring.set_pressed(false, reduced);
            if app.dragging_puck {
                app.dragging_puck = false;
                app.spring_puck.set_target(0.5, 0.5);
            }
            let cur = if app.is_hovering_any_scrollbar() {
                CursorKind::Grab
            } else {
                CursorKind::Default
            };
            (released || true, cur)
        }

        UiEvent::Scroll { dy, .. } => {
            let delta = -dy;
            if try_nested_wheel(
                app.recovery_log_scroll_layout,
                &mut app.recovery_log_scroll,
                app.pointer,
                delta,
            ) {
                return (true, CursorKind::Default);
            }
            if try_nested_wheel(
                app.ide_notes_scroll_layout,
                &mut app.ide_notes_scroll,
                app.pointer,
                delta,
            ) {
                return (true, CursorKind::Default);
            }
            let max_off = (app.page_content_h - app.page_viewport_rect.h).max(0.0);
            app.page_scroll.scroll.content_height = app.page_content_h;
            app.page_scroll.scroll.viewport_height = app.page_viewport_rect.h;
            if max_off > 0.0 {
                app.page_scroll.scroll_by(delta);
            }
            (true, CursorKind::Default)
        }

        UiEvent::KeyDown { key, mods } => {
            if matches!(key, Key::Named(NamedKey::Escape)) {
                if app.widget_dialog_open {
                    app.set_dialog_open(false);
                    return (true, CursorKind::Default);
                }
                if app.widget_dropdown_state.open {
                    app.widget_dropdown_state.open = false;
                    return (true, CursorKind::Default);
                }
                if app.telemetry_open {
                    app.telemetry_open = false;
                    return (true, CursorKind::Default);
                }
                if app.mobile_menu_open {
                    app.mobile_menu_open = false;
                    return (true, CursorKind::Default);
                }
                if app.has_focused_input() {
                    app.unfocus_all_inputs();
                    return (true, CursorKind::Default);
                }
            }

            if app.has_focused_input() {
                if matches!(key, Key::Named(NamedKey::Enter)) {
                    if app.ide_comment.focused {
                        submit_ide_comment(app);
                    }
                    app.unfocus_all_inputs();
                    return (true, CursorKind::Default);
                }
                let changed = route_key_to_input(app, &key, mods);
                return (changed, CursorKind::Text);
            }

            if !mods.ctrl && !mods.alt && !mods.logo && !app.widget_dialog_open {
                match key {
                    Key::Named(NamedKey::PageDown) => {
                        let step = (app.page_viewport_rect.h * 0.85).max(160.0);
                        app.page_scroll.scroll_by(step);
                        return (true, CursorKind::Default);
                    }
                    Key::Named(NamedKey::PageUp) => {
                        let step = (app.page_viewport_rect.h * 0.85).max(160.0);
                        app.page_scroll.scroll_by(-step);
                        return (true, CursorKind::Default);
                    }
                    Key::Named(NamedKey::Home) => {
                        app.page_scroll.scroll_to_top();
                        return (true, CursorKind::Default);
                    }
                    Key::Named(NamedKey::End) => {
                        app.page_scroll.scroll_to_bottom();
                        return (true, CursorKind::Default);
                    }
                    Key::Character(ref ch) => {
                        match ch.as_str() {
                            "1" => app.set_room(Room::Overview, true),
                            "2" => app.set_room(Room::Apps, true),
                            "3" => app.set_room(Room::Shaders, true),
                            "4" => app.set_room(Room::Pipeline, true),
                            "5" => app.set_room(Room::Themes, true),
                            "6" => app.set_room(Room::Widgets, true),
                            "7" => app.set_room(Room::System, true),
                            "t" | "T" => app.set_theme_preset(app.active_preset.next_hud_mood()),
                            "m" | "M" => {
                                app.continuous_fx = !app.continuous_fx;
                                app.push_toast(Toast::info(if app.continuous_fx {
                                    "HUD FX ACTIVE"
                                } else {
                                    "0 FPS IDLE MODE ACTIVE"
                                }));
                            }
                            "b" | "B" => {
                                app.batching_enabled = !app.batching_enabled;
                                app.push_toast(Toast::info(if app.batching_enabled {
                                    "SpatialBatcher ENABLED"
                                } else {
                                    "SpatialBatcher DISABLED (sequential)"
                                }));
                            }
                            _ => return (false, CursorKind::Default),
                        }
                        return (true, CursorKind::Default);
                    }
                    _ => {}
                }
            }
            (false, CursorKind::Default)
        }

        UiEvent::TextInput { text: s } => {
            if app.widget_input.focused {
                app.widget_input.push_text(&s);
                return (true, CursorKind::Text);
            }
            if app.vlist_filter.focused {
                app.vlist_filter.push_text(&s);
                app.rebuild_vlist_storage();
                return (true, CursorKind::Text);
            }
            if app.icon_filter.focused {
                app.icon_filter.push_text(&s);
                return (true, CursorKind::Text);
            }
            if app.ide_comment.focused {
                app.ide_comment.push_text(&s);
                return (true, CursorKind::Text);
            }
            (false, CursorKind::Default)
        }

        _ => (false, CursorKind::Default),
    }
}

fn submit_ide_comment(app: &mut ShowcaseWebApp) {
    let idx = app.ide_selected.min(app.ide_notes.len() - 1);
    let txt = app.ide_comment.value.trim().to_string();
    if txt.is_empty() {
        let num = app.ide_notes[idx].len() + 1;
        app.ide_notes[idx].push(format!(
            "Verified build #{num} — zero warnings, 0 FPS idle."
        ));
        app.push_toast(Toast::info("Appended review verification note"));
    } else {
        app.ide_notes[idx].push(txt.clone());
        app.ide_comment.set_value("");
        app.push_toast(Toast::success(format!("Posted note: \"{txt}\"")));
    }
}

fn route_key_to_input(app: &mut ShowcaseWebApp, key: &Key, mods: Modifiers) -> bool {
    let is_vlist = app.vlist_filter.focused;
    let target = if app.widget_input.focused {
        &mut app.widget_input
    } else if app.vlist_filter.focused {
        &mut app.vlist_filter
    } else if app.icon_filter.focused {
        &mut app.icon_filter
    } else if app.ide_comment.focused {
        &mut app.ide_comment
    } else {
        return false;
    };

    let primary = mods.ctrl || mods.logo;
    let action = match key {
        Key::Named(NamedKey::Backspace) => {
            target.backspace();
            true
        }
        Key::Named(NamedKey::Delete) => {
            target.delete_forward();
            true
        }
        Key::Named(NamedKey::ArrowLeft) => {
            target.move_left_ext(primary, mods.shift);
            true
        }
        Key::Named(NamedKey::ArrowRight) => {
            target.move_right_ext(primary, mods.shift);
            true
        }
        Key::Named(NamedKey::Home) => {
            target.move_home_ext(true, mods.shift);
            true
        }
        Key::Named(NamedKey::End) => {
            target.move_end_ext(true, mods.shift);
            true
        }
        Key::Character(c) if primary && (c == "a" || c == "A") => {
            target.select_all();
            true
        }
        Key::Character(c) if primary && (c == "z" || c == "Z") => {
            if mods.shift {
                target.redo();
            } else {
                target.undo();
            }
            true
        }
        Key::Character(c) if !primary && !mods.alt => {
            target.push_text(c);
            true
        }
        _ => false,
    };

    if action && is_vlist {
        app.rebuild_vlist_storage();
    }
    action
}

fn dispatch_click(
    app: &mut ShowcaseWebApp,
    id: HitId,
    x: f32,
    y: f32,
    _text: &mut TextEngine,
    theme: &Theme,
) {
    match id {
        HitId::NavRoom(r) | HitId::JumpRoom(r) => app.set_room(r, true),
        HitId::MobileMenuToggle => {
            app.mobile_menu_open = !app.mobile_menu_open;
            app.telemetry_open = false;
        }
        HitId::OverlaySurface => {}
        HitId::ThemeQuick(p) => {
            app.set_theme_preset(p);
            app.mobile_menu_open = false;
        }
        HitId::CycleHudMood | HitId::ReactorPulse => {
            app.set_theme_preset(app.active_preset.next_hud_mood());
        }
        HitId::OpenCommandPalette => {
            app.command_palette.toggle(&app.command_palette_items);
            if app.command_palette.open {
                app.unfocus_all_inputs();
            }
        }
        HitId::RetryStateDemo => {
            app.widgets_retry_count += 1;
            app.push_toast(Toast::success(format!(
                "Retry #{} succeeded — sync restored",
                app.widgets_retry_count
            )));
        }
        HitId::TelemetryToggle => {
            app.telemetry_open = !app.telemetry_open;
            app.mobile_menu_open = false;
        }
        HitId::ContinuousFxToggle => {
            app.continuous_fx = !app.continuous_fx;
            app.push_toast(Toast::info(if app.continuous_fx {
                "HUD FX ACTIVE — live orbital sweep & animations"
            } else {
                "0 FPS IDLE MODE — zero background GPU work"
            }));
        }
        HitId::BatcherToggle => {
            app.batching_enabled = !app.batching_enabled;
            app.push_toast(Toast::info(if app.batching_enabled {
                "SpatialBatcher ENABLED"
            } else {
                "SpatialBatcher DISABLED — sequential GPU draws"
            }));
        }
        HitId::CopyQuickstart => {
            let snippet = "[dependencies]\nvellum = \"0.1\"\n\n# Or WASM-clean core stack:\n# vellum = { version = \"0.1\", default-features = false }\n\n# Space-JARVIS HUD moods:\n# let theme = Theme::jarvis_overdrive(); // jarvis_calm, jarvis_ai_active, jarvis_elevated";
            app.pending_commands.push(HostCommand::CopyText(snippet.into()));
            app.push_toast(Toast::success("Copied Vellum Cargo quickstart to clipboard"));
        }
        HitId::CopyThemeJson => {
            let cur = app.current_theme();
            if let Ok(json) = serde_json::to_string_pretty(&cur) {
                app.pending_commands.push(HostCommand::CopyText(json));
                app.push_toast(Toast::success(format!("Copied {} JSON (serde)", cur.name)));
            }
        }
        HitId::CopyThemeRust => {
            let code = format!(
                "use vellum::prelude::*;\nlet theme = Theme::{}().lerp(&Theme::{}(), {:.2});\n",
                app.lerp_preset_a.fn_name(),
                app.lerp_preset_b.fn_name(),
                app.lerp_t
            );
            app.pending_commands.push(HostCommand::CopyText(code));
            app.push_toast(Toast::success("Copied Theme::lerp Rust snippet"));
        }
        HitId::CopyCargoToml => {
            let line = app.build_cargo_toml_line();
            app.pending_commands.push(HostCommand::CopyText(line));
            app.push_toast(Toast::success("Copied Cargo.toml dependency line"));
        }
        HitId::CopyIconEnum => {
            let ic = CoreIcon::ALL[app.selected_icon_idx.min(CoreIcon::ALL.len() - 1)];
            let name = format!("CoreIcon::{ic:?}");
            app.pending_commands.push(HostCommand::CopyText(name.clone()));
            app.push_toast(Toast::success(format!("Copied {name}")));
        }

        // Overview & 6 Live Apps
        HitId::SelectShowcaseApp(app_id) => {
            app.active_showcase_app = app_id;
            app.ide_notes_scroll.scroll_to_top();
            app.pending_commands.push(HostCommand::AnnounceA11y(format!(
                "Switched live interface to {}",
                app_id.full_title()
            )));
        }
        HitId::AudioToggle => {
            app.audio_enabled = !app.audio_enabled;
            if app.audio_enabled {
                app.spectrum_playing = true;
            }
            app.pending_commands
                .push(HostCommand::SetAudioEnabled(app.audio_enabled));
            app.push_toast(Toast::info(if app.audio_enabled {
                "Web Audio DAW active — edit steps, drag faders, or toggle Solo/Mute"
            } else {
                "Web Audio DAW muted"
            }));
        }
        HitId::DawBpmStep(delta) => {
            app.spectrum_bpm = (app.spectrum_bpm + delta as f32).clamp(72.0, 172.0);
        }
        HitId::DawStepPad(row, col) => {
            if row < app.daw_pattern.len() && col < 16 {
                app.daw_pattern[row][col] = !app.daw_pattern[row][col];
            }
        }
        HitId::DawSolo(i) => {
            if i < app.daw_solo.len() {
                app.daw_solo[i] = !app.daw_solo[i];
            }
        }
        HitId::DawMute(i) => {
            if i < app.daw_mute.len() {
                app.daw_mute[i] = !app.daw_mute[i];
            }
        }

        // PBR 3D Raymarcher Studio
        HitId::RaymarchViewport => {
            app.dragging_rm = true;
            app.rm_spin = false;
        }
        HitId::RaymarchScene(i) => {
            app.rm_scene = i.min(2);
        }
        HitId::RaymarchMat(i) => {
            app.rm_mat = i.min(3);
        }
        HitId::RaymarchSpinToggle => {
            app.rm_spin = !app.rm_spin;
        }
        HitId::RaymarchReset => {
            app.rm_yaw = 0.42;
            app.rm_pitch = 0.24;
            app.rm_roughness = 0.20;
            app.rm_spin = true;
        }

        // Vortex Fluid Field + ParticlePool
        HitId::FluidViewport => {
            app.dragging_fluid = true;
            let r = app.fluid_viewport_rect;
            if r.w > 1.0 && r.h > 1.0 {
                let uv_x = (x - r.x) / r.w;
                let uv_y = (y - r.y) / r.h;
                app.inject_fluid_vortex(
                    uv_x,
                    uv_y,
                    if app.fluid_vortex_head.is_multiple_of(2) {
                        1.0
                    } else {
                        -1.0
                    },
                );
                let reduced = app.reduced_motion || app.motion_intensity.is_reduced();
                app.fluid_particles
                    .emit_sparkle_burst(x, y, theme.palette.warning, 10, reduced);
                app.fluid_particles
                    .emit_ring_pop(x, y, theme.palette.primary_soft, 26.0, reduced);
            }
        }
        HitId::FluidPalette(i) => {
            app.fluid_palette = i.min(3);
        }
        HitId::FluidBurst(kind) => {
            let r = app.fluid_viewport_rect;
            let c = r.center();
            let reduced = app.reduced_motion || app.motion_intensity.is_reduced();
            app.inject_fluid_vortex(0.38, 0.48, 1.0);
            app.inject_fluid_vortex(0.62, 0.52, -1.0);
            match kind {
                0 => app.fluid_particles.emit_sparkle_burst(
                    c.x,
                    c.y,
                    theme.palette.warning,
                    20,
                    reduced,
                ),
                1 => app.fluid_particles.emit_confetti_burst(
                    c.x,
                    c.y,
                    &[
                        theme.palette.primary,
                        theme.palette.warning,
                        theme.palette.primary_soft,
                        theme.palette.info,
                    ],
                    28,
                    reduced,
                ),
                _ => {
                    app.fluid_particles.emit_ring_pop(
                        c.x,
                        c.y,
                        theme.palette.warning,
                        42.0,
                        reduced,
                    );
                    app.fluid_particles.emit_sparkle_burst(
                        c.x,
                        c.y,
                        theme.palette.primary_soft,
                        12,
                        reduced,
                    );
                }
            }
        }

        // Daylight Finance Terminal
        HitId::FinanceTimeframe(i) => app.reset_finance_timeframe(i),
        HitId::FinanceTxRow(i) => {
            app.finance_selected_tx = i.min(app.finance_trades.len().saturating_sub(1));
        }
        HitId::FinanceLiveToggle => app.finance_live = !app.finance_live,
        HitId::FinanceTrade(is_buy) => app.execute_finance_trade(is_buy),

        // Node Graph CAD
        HitId::CadNodeBypass(i) => {
            if i < app.cad_nodes.len() {
                app.cad_nodes[i].bypassed = !app.cad_nodes[i].bypassed;
                app.cad_selected = i;
            }
        }
        HitId::CadParamCycle(i) => {
            if i < app.cad_nodes.len() {
                let len = app.cad_nodes[i].param_choices.len().max(1);
                app.cad_nodes[i].param_idx = (app.cad_nodes[i].param_idx + 1) % len;
                app.cad_selected = i;
            }
        }

        // Code Workspace
        HitId::IdeFilter(i) => app.ide_filter = i.min(3),
        HitId::IdeIssueRow(i) => {
            app.ide_selected = i.min(4);
            app.ide_notes_scroll.scroll_to_top();
        }
        HitId::IdePostComment => submit_ide_comment(app),
        HitId::DawFader(_) | HitId::CadNodeDrag(_) | HitId::IdeCommentInput => {}

        // Shaders
        HitId::ShaderMode(m) => {
            app.shader_mode = m;
            if m == ShaderMode::FxStarburst {
                app.fx_starburst_prog = 0.01;
            }
        }
        HitId::ShaderStage => match app.shader_mode {
            ShaderMode::FxCoin | ShaderMode::FxDie => app.dragging_shader_3d = true,
            ShaderMode::FxSpoiler => {
                app.fx_spoiler_target = if app.fx_spoiler_target > 0.5 { 0.0 } else { 1.0 };
            }
            ShaderMode::FxRipple => {
                let r = app.shader_stage_rect;
                if r.w > 1.0 && r.h > 1.0 {
                    app.fx_ripples.push(ActiveRipple {
                        cx: ((x - r.x) / r.w).clamp(0.05, 0.95),
                        cy: ((y - r.y) / r.h).clamp(0.05, 0.95),
                        progress: 0.0,
                    });
                }
            }
            ShaderMode::FxStarburst => app.fx_starburst_prog = 0.01,
            _ => {}
        },
        HitId::TailDir(d) => app.sdf_tail_dir = d,
        HitId::ToggleDiePoly => app.fx_die_poly = !app.fx_die_poly,
        HitId::TriggerStarburst => app.fx_starburst_prog = 0.01,
        HitId::ToggleCloudDots => app.cloud_show_dots = !app.cloud_show_dots,
        HitId::ToggleSpoiler => {
            app.fx_spoiler_target = if app.fx_spoiler_target > 0.5 { 0.0 } else { 1.0 };
        }
        HitId::TriggerSdfShimmer => app.sdf_micro_shimmer = 0.01,
        HitId::ChamferCorner(bit) => {
            app.fx_chamfer_mask ^= bit;
        }
        HitId::RadarRingStep(delta) => {
            app.fx_radar_rings = (app.fx_radar_rings as i16 + delta as i16).clamp(1, 8) as u8;
        }
        HitId::RegisterSlot(slot) if slot < 8 => app.selected_register_slot = slot,
        HitId::RegisterSlot(_) => {}

        // Pipeline
        HitId::SpectrumPlayToggle | HitId::SpectrumStage => {
            app.spectrum_playing = !app.spectrum_playing;
        }

        // Themes
        HitId::LerpPresetA(p) => {
            app.lerp_preset_a = p;
            if app.lerp_t < 0.01 {
                app.set_theme_preset(p);
            }
        }
        HitId::LerpPresetB(p) => {
            app.lerp_preset_b = p;
            if app.lerp_t < 0.01 {
                app.lerp_t = 0.5;
            }
        }
        HitId::LerpAnimateToggle => {
            app.lerp_animating = !app.lerp_animating;
            if app.lerp_animating && app.reduced_motion {
                app.lerp_t = if app.lerp_t > 0.5 { 0.0 } else { 1.0 };
                app.lerp_animating = false;
            }
        }
        HitId::DensityChoice(i) => {
            app.density = match i {
                0 => Density::Compact,
                2 => Density::Spacious,
                _ => Density::Comfortable,
            };
        }
        HitId::MotionIntensityChoice(mi) => {
            app.motion_intensity = mi;
            app.motion_preset = match mi {
                MotionIntensity::Full => MotionPreset::CozyChaos,
                MotionIntensity::Gentle => MotionPreset::Gentle,
                MotionIntensity::Reduced => MotionPreset::Reduced,
            };
            app.anim_bank.set_preset(app.motion_preset);
            if mi.is_reduced() {
                app.lerp_animating = false;
            }
        }
        HitId::AmbientToggle => app.ambient_enabled = !app.ambient_enabled,
        HitId::ReducedMotionToggle => {
            app.reduced_motion = !app.reduced_motion;
            if app.reduced_motion {
                app.lerp_animating = false;
            }
        }

        // Widgets
        HitId::WidgetButton(_) => app.widget_clicks += 1,
        HitId::WidgetToggle => {
            app.widget_toggle.toggle();
        }
        HitId::WidgetCheckA => {
            app.widget_check_a = if app.widget_check_a == CheckboxState::Checked {
                CheckboxState::Unchecked
            } else {
                CheckboxState::Checked
            };
        }
        HitId::WidgetCheckB => {
            app.widget_check_b = match app.widget_check_b {
                CheckboxState::Unchecked => CheckboxState::Indeterminate,
                CheckboxState::Indeterminate => CheckboxState::Checked,
                CheckboxState::Checked => CheckboxState::Unchecked,
            };
        }
        HitId::WidgetRadio(i) => app.widget_radio = i,
        HitId::WidgetSegment(i) => {
            app.widget_segment = i;
            app.widget_segment_anim.set_target(i as f32);
        }
        HitId::WidgetOpenDialog => app.set_dialog_open(true),
        HitId::WidgetFireToast => {
            app.push_toast(Toast::info(format!(
                "VELLUM // {} · {} ops",
                theme.name, app.last_batch_stats.total_ops
            )));
        }
        HitId::WidgetDropdownTrigger => {
            app.widget_dropdown_state.open = !app.widget_dropdown_state.open;
        }
        HitId::WidgetSingleInput | HitId::VListFilterInput | HitId::IconFilterInput => {}

        HitId::VListModeUniform => {
            app.vlist_uniform_mode = true;
            app.rebuild_vlist_storage();
        }
        HitId::VListModeVariable => {
            app.vlist_uniform_mode = false;
            app.rebuild_vlist_storage();
        }
        HitId::VListJump(target) => {
            let max_i = app.vlist_state.len().saturating_sub(1);
            let idx = target.min(max_i);
            app.vlist_state
                .scroll_to_index_smooth(idx, ScrollAlign::Start, app.reduced_motion);
            app.vlist_selected_row = Some(idx);
        }
        HitId::VListStickyToggle => {
            app.vlist_sticky_mode = !app.vlist_sticky_mode;
            app.rebuild_vlist_storage();
        }
        HitId::VListFilterClear => {
            app.vlist_filter.set_value("");
            app.rebuild_vlist_storage();
        }
        HitId::VListRow(idx) => app.vlist_selected_row = Some(idx),
        HitId::IconFilterClear => app.icon_filter.set_value(""),
        HitId::IconCell(idx) => app.selected_icon_idx = idx,

        // Motion
        HitId::SpringPreset(i) => {
            app.spring_preset_idx = i;
            let (_, k, d) = MOTION_PRESETS[i];
            app.spring_stiffness = k;
            app.spring_damping = d;
            app.spring_puck.x.value = 0.16;
            app.spring_puck.y.value = 0.25;
            app.spring_puck.set_target(0.76, 0.56);
        }
        HitId::EaseCurve(i) => app.ease_idx = i,
        HitId::SpringArena => {
            let r = app.spring_arena_rect;
            if r.w > 1.0 && r.h > 1.0 {
                let nx = ((x - r.x) / r.w).clamp(0.06, 0.94);
                let ny = ((y - r.y) / r.h).clamp(0.10, 0.90);
                let px = r.x + app.spring_puck.x.value * r.w;
                let py = r.y + app.spring_puck.y.value * r.h;
                if (x - px).hypot(y - py) < 42.0 {
                    app.dragging_puck = true;
                } else {
                    app.spring_puck.set_target(nx, ny);
                }
            }
        }
        HitId::FireBurst => {
            let c = app.spring_arena_rect.center();
            let labels = ["60Hz", "144Hz", "480Hz", "0 FPS", "WGSL", "SDF", "FX16", "Taffy"];
            let cols = [
                theme.palette.primary_soft,
                theme.palette.warning,
                theme.palette.success,
                theme.palette.info,
            ];
            for (i, lbl) in labels.into_iter().enumerate() {
                let ang = -std::f32::consts::PI * 0.85
                    + (i as f32 / 7.0) * std::f32::consts::PI * 0.70;
                let speed = 90.0 + (i % 3) as f32 * 45.0;
                app.bursts.push(FloatingBurst {
                    x: c.x,
                    y: c.y,
                    vx: ang.cos() * speed,
                    vy: ang.sin() * speed - 40.0,
                    age: 0.0,
                    life: 1.45,
                    text: lbl.into(),
                    color: cols[i % cols.len()],
                    size: 13.0,
                });
            }
        }
        HitId::MotionPresetChoice(mp) => {
            app.motion_preset = mp;
            app.anim_bank.set_preset(mp);
            app.motion_intensity = match mp {
                MotionPreset::CozyChaos => MotionIntensity::Full,
                MotionPreset::Gentle => MotionIntensity::Gentle,
                MotionPreset::Reduced => MotionIntensity::Reduced,
            };
            app.stagger_elapsed = 0.0;
        }
        HitId::MotionParticleEmit(kind) => {
            let c = app.spring_arena_rect.center();
            let reduced = app.reduced_motion || app.motion_intensity.is_reduced();
            match kind {
                0 => app
                    .motion_particles
                    .emit_sparkle_burst(c.x, c.y, theme.palette.warning, 18, reduced),
                1 => app.motion_particles.emit_confetti_burst(
                    c.x,
                    c.y,
                    &[
                        theme.palette.primary_soft,
                        theme.palette.warning,
                        theme.palette.success,
                        theme.palette.info,
                    ],
                    26,
                    reduced,
                ),
                2 => app
                    .motion_particles
                    .emit_crumb_burst(c.x, c.y, theme.palette.warning, 16, reduced),
                _ => app
                    .motion_particles
                    .emit_ring_pop(c.x, c.y, theme.palette.primary_soft, 36.0, reduced),
            }
        }
        HitId::StaggerReplay => app.stagger_elapsed = 0.0,
        HitId::SquashPad => {
            let reduced = app.reduced_motion || app.motion_intensity.is_reduced();
            app.squash_spring.set_pressed(true, reduced);
            app.impulse_spring.kick(14.0, reduced);
            let c = app.spring_arena_rect.center();
            if c.x > 1.0 {
                app.motion_particles
                    .emit_ring_pop(c.x, c.y, theme.palette.warning, 32.0, reduced);
            }
        }

        // Runtime
        HitId::PlatformTab(p) => app.selected_platform = p,
        HitId::InjectError(kind) => {
            app.recovery_sim.inject(kind, app.elapsed_secs);
            app.recovery_log_scroll.scroll_to_top();
        }
        HitId::InjectOk => {
            app.recovery_sim.record_ok(app.elapsed_secs);
            app.recovery_log_scroll.scroll_to_top();
        }
        HitId::CrateNode(i) => app.selected_crate_idx = i,
        HitId::FeatureFlag(i) => {
            if i < app.feature_flags.len() {
                app.feature_flags[i] = !app.feature_flags[i];
            }
        }

        // Modal Dialog
        HitId::DialogBackdrop | HitId::DialogClose => app.set_dialog_open(false),
        HitId::DialogAction(idx) => {
            app.set_dialog_open(false);
            if idx == 1 {
                app.set_theme_preset(app.active_preset.next_hud_mood());
            }
        }
    }
}

fn dispatch_command_palette_choice(app: &mut ShowcaseWebApp, idx: usize) {
    let Some(id) = app.command_palette_items.get(idx).map(|i| i.id.clone()) else {
        return;
    };
    if let Some(slug) = id.strip_prefix("room:") {
        if let Some(room) = Room::from_hash(slug) {
            app.set_room(room, true);
        }
    } else if let Some(name) = id.strip_prefix("theme:") {
        for preset in ThemePreset::ALL {
            if preset.fn_name() == name {
                app.set_theme_preset(preset);
                break;
            }
        }
    } else if let Some(code) = id.strip_prefix("app:") {
        for app_id in ShowcaseAppId::ALL {
            if app_id.code() == code {
                app.active_showcase_app = app_id;
                app.set_room(Room::Apps, true);
                break;
            }
        }
    } else if id == "fx:16" {
        app.shader_mode = ShaderMode::FxVolumetricBackdrop;
        app.set_room(Room::Shaders, true);
    } else if id == "fx:17" {
        app.shader_mode = ShaderMode::FxSurfaceSpotlight;
        app.set_room(Room::Shaders, true);
    } else if id == "toggle:fx" {
        app.continuous_fx = !app.continuous_fx;
        app.push_toast(Toast::info(if app.continuous_fx {
            "HUD FX ACTIVE — live orbital sweep & animations"
        } else {
            "0 FPS IDLE MODE — zero background GPU work"
        }));
    } else if id == "toggle:batch" {
        app.batching_enabled = !app.batching_enabled;
        app.push_toast(Toast::info(if app.batching_enabled {
            "SpatialBatcher ENABLED"
        } else {
            "SpatialBatcher DISABLED — sequential GPU draws"
        }));
    } else if id == "copy:cargo" {
        let snippet = "[dependencies]\nvellum = \"0.1\"\n\n# Or WASM-clean core stack:\n# vellum = { version = \"0.1\", default-features = false }";
        app.pending_commands.push(HostCommand::CopyText(snippet.into()));
        app.push_toast(Toast::success("Copied Vellum Cargo quickstart to clipboard"));
    }
}
