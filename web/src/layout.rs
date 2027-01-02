//! Space-JARVIS MK-IV / Tiberius HUD layout chrome, typography scale, measured WCAG contrast,
//! sweeping top telemetry rail, chamfered controls, code wells, sliders, and Z3 holo overlays.

use vellum::prelude::*;

use crate::state::{HitId, HitTarget, Room, ShowcaseWebApp, ThemePreset};

/// Height of the sticky Space-JARVIS top command rail.
pub const TOP_BAR_H: f32 = 58.0;

/// Guaranteed WCAG-readable muted ink on `bg` (>= 4.6:1 AA, >= 7.0:1 in High Contrast).
pub fn readable_muted(theme: &Theme, bg: Color) -> Color {
    let min_ratio = if theme.scheme == ColorScheme::HighContrast {
        7.0
    } else {
        4.6
    };
    if theme.palette.ink_muted.contrast_ratio(bg) >= min_ratio {
        return theme.palette.ink_muted;
    }
    for step in [0.35, 0.65, 0.88, 1.0] {
        let candidate = theme.palette.ink_muted.lerp(theme.palette.ink, step);
        if candidate.contrast_ratio(bg) >= min_ratio {
            return candidate;
        }
    }
    theme.palette.ink_strong
}

/// Guaranteed WCAG-readable accent ink on `bg` (>= 4.5:1 AA, >= 7.0:1 in High Contrast).
pub fn readable_accent(theme: &Theme, accent: Color, bg: Color) -> Color {
    let min_ratio = if theme.scheme == ColorScheme::HighContrast {
        7.0
    } else {
        4.5
    };
    if accent.contrast_ratio(bg) >= min_ratio {
        return accent;
    }
    let toward = theme.palette.ink_strong;
    for step in [0.3, 0.55, 0.8, 1.0] {
        let c = accent.lerp(toward, step);
        if c.contrast_ratio(bg) >= min_ratio {
            return c;
        }
    }
    theme.palette.ink_strong
}

/// Tactical hairline border suited for dark HUD moods, Daylight Paper, and High Contrast.
pub fn subtle_border(theme: &Theme) -> Color {
    match theme.scheme {
        ColorScheme::HighContrast => Color::from_hex(0xC8C8E0),
        ColorScheme::Light => theme.palette.primary.with_alpha(0.28),
        ColorScheme::Dark => theme.palette.primary.with_alpha(0.32),
    }
}

/// Geometric Oxanium HUD display heading style.
pub fn display_hud(size: f32, weight: u16, color: Color) -> TextStyle {
    TextStyle {
        family: FontFamily::Sans,
        size,
        line_height: size * 1.12,
        weight,
        italic: false,
        color,
        underline: false,
        strikethrough: false,
        letter_spacing: (size * 0.045).clamp(0.8, 2.4),
    }
}

/// Backwards-compatible alias for room headings using geometric Oxanium HUD typography.
pub fn display_serif(size: f32, weight: u16, color: Color) -> TextStyle {
    display_hud(size, weight, color)
}

/// Crisp tabular monospace style (JetBrains Mono).
pub fn mono_style(size: f32, weight: u16, color: Color) -> TextStyle {
    TextStyle {
        family: FontFamily::Mono,
        size,
        line_height: size * 1.38,
        weight,
        italic: false,
        color,
        underline: false,
        strikethrough: false,
        letter_spacing: 0.0,
    }
}

/// Draws a Space-JARVIS chamfered tactical chip / plate button via [`draw_hud_button`]
/// and registers its interactive hit target.
#[allow(clippy::too_many_arguments)]
pub fn draw_chip(
    app: &mut ShowcaseWebApp,
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    rect: Rect,
    label: &str,
    icon: Option<CoreIcon>,
    selected: bool,
    hit_id: HitId,
    is_overlay: bool,
) {
    let hovered = app.hovered_hit.as_ref() == Some(&hit_id);
    let accent = if selected {
        Some(theme.palette.warning)
    } else {
        Some(theme.palette.primary)
    };
    draw_hud_button(
        dl,
        text,
        atlas,
        icons,
        theme,
        rect,
        label,
        &HudButtonConfig {
            chamfer: (rect.h * 0.22).clamp(4.0, 7.0),
            corner_mask: ChamferMask::DIAGONAL,
            active: selected,
            hovered,
            accent_override: accent,
            icon,
            font_size: if rect.h <= 28.0 { 10.2 } else { 11.0 },
            letter_spacing: 0.9,
            bottom_indicator: selected && rect.h >= 30.0,
        },
    );

    let target = HitTarget {
        rect,
        id: hit_id,
        cursor: CursorKind::Pointer,
    };
    if is_overlay {
        app.overlay_hits.push(target);
    } else {
        app.hits.push(target);
    }
}

/// Draws a clean Space-JARVIS room header with tracked geometric Oxanium title, gold accent bar,
/// and readable subtitle. Returns the Y coordinate directly below the header block.
#[allow(clippy::too_many_arguments)]
pub fn draw_room_header(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    x: f32,
    y: f32,
    max_w: f32,
    sector_code: &str,
    title: &str,
    subtitle: &str,
    mobile: bool,
) -> f32 {
    let h_size = if max_w < 380.0 {
        17.5
    } else if mobile {
        20.0
    } else {
        27.0
    };
    let full_title = format!("{sector_code} // {title}");
    let mut h_style = display_hud(h_size, 700, theme.palette.ink_strong);
    let title_wrap_w = if mobile {
        h_style.letter_spacing = 0.35;
        (max_w - 12.0).max(200.0)
    } else {
        max_w
    };
    let (_, hh) = text.measure_wrapped(&full_title, h_style, title_wrap_w);
    text.draw_wrapped(dl, atlas, &full_title, x, y, title_wrap_w, h_style);

    // Signature gold + primary tactical underline rule
    let rule_y = y + hh + 6.0;
    dl.rect(
        Rect::new(x, rule_y, max_w, 1.0),
        theme.palette.primary.with_alpha(0.32),
    );
    dl.rect(
        Rect::new(x, rule_y - 0.5, (max_w * 0.14).clamp(48.0, 96.0), 2.5),
        theme.palette.warning,
    );

    let sub_y = rule_y + 10.0;
    let sub_s = TextStyle::sans(if mobile { 12.5 } else { 13.5 }, readable_muted(theme, theme.palette.canvas));
    let sub_w = max_w.min(PROSE_MAX_MEASURE_DP);
    let (_, sub_h) = text.measure_wrapped(subtitle, sub_s, sub_w);
    text.draw_wrapped(dl, atlas, subtitle, x, sub_y, sub_w, sub_s);

    sub_y + sub_h + 18.0
}

/// Draws a sleek labeled value slider using `vellum_widgets::draw_slider` and returns the track rect.
#[allow(clippy::too_many_arguments)]
pub fn draw_labeled_slider(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    rect: Rect,
    label: &str,
    value_text: &str,
    value: f32,
    min: f32,
    max: f32,
    dragging: bool,
) -> Rect {
    let label_style = TextStyle::sans_semibold(11.5, theme.palette.ink).with_letter_spacing(0.4);
    let val_style = mono_style(
        11.5,
        600,
        readable_accent(theme, theme.palette.warning, theme.palette.card),
    );
    let (vw, _) = text.measure(value_text, val_style, None);
    let avail_label_w = (rect.w - vw - 10.0).max(40.0);
    let disp_label = text.truncate_to_width(label, label_style, avail_label_w, "…");
    text.draw(dl, atlas, &disp_label, rect.x, rect.y, None, label_style);
    text.draw(dl, atlas, value_text, rect.x + rect.w - vw, rect.y, None, val_style);

    let track_rect = Rect::new(rect.x, rect.y + 19.0, rect.w, 22.0);
    let frac = ((value - min) / (max - min).max(1e-6)).clamp(0.0, 1.0);
    draw_slider(dl, theme, track_rect, frac, dragging, dragging, false);
    track_rect
}

/// Draws a chamfered HUD code block inside a recessed well with syntax-tinted monospace lines.
pub fn draw_code_well(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    rect: Rect,
    lines: &[&str],
) {
    dl.chamfer_rect(
        rect,
        8.0,
        theme.palette.well.with_alpha(0.92),
        1.0,
        theme.palette.primary.with_alpha(0.36),
        ChamferMask::DIAGONAL,
    );
    dl.push_clip(rect.inset_xy(12.0, 10.0));
    let mut y = rect.y + 10.0;
    let base_ink = theme.palette.ink;
    let accent = readable_accent(theme, theme.palette.primary_soft, theme.palette.well);
    let gold = readable_accent(theme, theme.palette.warning, theme.palette.well);
    let muted = readable_muted(theme, theme.palette.well);

    let max_line_w = (rect.w - 28.0).max(80.0);
    for &line in lines {
        let trimmed = line.trim_start();
        let col = if trimmed.starts_with("//") || trimmed.starts_with('#') {
            muted
        } else if trimmed.starts_with("use ")
            || trimmed.starts_with("impl ")
            || trimmed.starts_with("fn ")
            || trimmed.starts_with("struct ")
            || trimmed.starts_with("let ")
        {
            gold
        } else if trimmed.starts_with("vellum") || trimmed.starts_with("cargo ") {
            accent
        } else {
            base_ink
        };
        let style = mono_style(11.5, 400, col);
        let (_, lh) = text.measure_wrapped(line, style, max_line_w);
        text.draw_wrapped(dl, atlas, line, rect.x + 14.0, y, max_line_w, style);
        y += lh.max(17.0) + 3.0;
    }
    dl.pop_clip();
}

/// Height of the tablet secondary sector strip when width is 700..1160px.
pub fn sub_nav_height(viewport_w: f32) -> f32 {
    if (700.0..1160.0).contains(&viewport_w) {
        44.0
    } else {
        0.0
    }
}

/// Renders the sticky Space-JARVIS MK-IV command header across Desktop, Tablet, and Mobile.
#[allow(clippy::too_many_arguments)]
pub fn draw_top_bar(
    app: &mut ShowcaseWebApp,
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
) {
    let w = app.viewport.width;
    let bar = Rect::new(0.0, 0.0, w, TOP_BAR_H);
    let compact_nav = w < 1360.0;
    let tablet_or_below = w < 1160.0;
    let mobile = w < 700.0;

    // Header backdrop + bottom tactical hairline
    dl.rect(
        bar,
        theme
            .palette
            .pane
            .with_alpha(if theme.scheme.is_dark() { 0.94 } else { 0.97 }),
    );
    dl.rect(
        Rect::new(0.0, TOP_BAR_H - 1.0, w, 1.0),
        theme.palette.primary.with_alpha(0.42),
    );

    // Sweeping Space-JARVIS 3px top telemetry rail with signature gold anchor cap
    draw_hud_top_rail(
        dl,
        Rect::new(0.0, 0.0, w, 3.0),
        theme.palette.primary,
        theme.palette.warning,
        app.elapsed_secs as f32,
        app.is_hud_animated(),
    );

    let pad_x = if mobile { 12.0 } else { 18.0 };
    let row_y = 14.0;
    let ctrl_h = 30.0;

    // Left: Chamfered Brand + Active Mood Status Plate (clicks back to 01 // COCKPIT)
    let brand_lbl = if w < 410.0 {
        "VELLUM".to_string()
    } else if mobile || tablet_or_below || compact_nav {
        "VELLUM // MK-IV".to_string()
    } else {
        format!("VELLUM // {}", app.active_preset.state_code())
    };
    let brand_r = draw_hud_badge(
        dl,
        text,
        atlas,
        icons,
        theme,
        Point::new(pad_x, row_y + 3.0),
        &brand_lbl,
        theme.palette.primary_soft,
        None,
    );
    app.hits.push(HitTarget {
        rect: brand_r.inset_xy(-2.0, -4.0),
        id: HitId::NavRoom(Room::Overview),
        cursor: CursorKind::Pointer,
    });

    // Right side controls laid out strictly right-to-left (zero collisions at any width)
    let mut rx = w - pad_x;

    // 1. Mobile drawer toggle on narrow viewports
    if mobile {
        let menu_w = 40.0;
        rx -= menu_w;
        let menu_r = Rect::new(rx, row_y - 2.0, menu_w, 34.0);
        draw_chip(
            app,
            dl,
            text,
            atlas,
            icons,
            theme,
            menu_r,
            "",
            Some(if app.mobile_menu_open {
                CoreIcon::Close
            } else {
                CoreIcon::Menu
            }),
            app.mobile_menu_open,
            HitId::MobileMenuToggle,
            false,
        );
        rx -= 6.0;
    }

    // 2. Live Telemetry / Zero-Idle Plate
    let tel_label = if mobile {
        if app.is_idle {
            "0FPS".into()
        } else if app.frame_count == 0 {
            "LIVE".into()
        } else {
            format!("{}R", app.last_batch_stats.draw_runs)
        }
    } else if app.is_idle {
        "0 FPS · IDLE".into()
    } else if app.frame_count == 0 {
        format!("{:.0} FPS · LIVE", app.last_fps.max(1.0))
    } else {
        let r = app.last_batch_stats.draw_runs;
        let rw = if r == 1 { "RUN" } else { "RUNS" };
        format!("{:.0} FPS · {r} {rw}", app.last_fps.max(1.0))
    };
    let tel_st = mono_style(10.5, 600, theme.palette.ink_strong);
    let (tw, _) = text.measure(&tel_label, tel_st, None);
    let tel_w = (tw + 28.0).max(if mobile { 60.0 } else { 126.0 });
    rx -= tel_w;
    let tel_r = Rect::new(rx, row_y, tel_w, ctrl_h);
    let tel_hov = app.hovered_hit == Some(HitId::TelemetryToggle);
    let tel_acc = if app.is_idle {
        theme.palette.success
    } else {
        theme.palette.warning
    };
    let tel_bg = if app.telemetry_open || tel_hov {
        theme.palette.card.lerp(tel_acc, 0.20)
    } else {
        theme.palette.card
    };
    dl.chamfer_rect(
        tel_r,
        6.0,
        tel_bg,
        1.0,
        if app.telemetry_open || tel_hov {
            tel_acc
        } else {
            theme.palette.primary.with_alpha(0.42)
        },
        ChamferMask::DIAGONAL,
    );
    dl.round_rect(
        Rect::new(tel_r.x + 9.0, tel_r.y + (tel_r.h - 6.5) * 0.5, 6.5, 6.5),
        3.25,
        tel_acc,
    );
    let tel_fg = readable_accent(
        theme,
        if app.is_idle {
            theme.palette.success
        } else {
            theme.palette.ink_strong
        },
        tel_bg,
    );
    let tel_draw_st = mono_style(10.5, 600, tel_fg);
    let (_, th) = text.measure(&tel_label, tel_draw_st, None);
    text.draw(
        dl,
        atlas,
        &tel_label,
        tel_r.x + 21.0,
        tel_r.y + (tel_r.h - th) * 0.5,
        None,
        tel_draw_st,
    );
    app.hits.push(HitTarget {
        rect: tel_r,
        id: HitId::TelemetryToggle,
        cursor: CursorKind::Pointer,
    });
    rx -= 6.0;

    // 2b. Compact Command Palette Trigger (Ctrl+K / Cmd+K)
    if !mobile {
        let cmd_w = 64.0;
        rx -= cmd_w;
        let cmd_r = Rect::new(rx, row_y, cmd_w, ctrl_h);
        let cmd_hov = app.hovered_hit == Some(HitId::OpenCommandPalette);
        dl.chamfer_rect(
            cmd_r,
            5.0,
            if cmd_hov || app.command_palette.open {
                theme.palette.card.lerp(theme.palette.warning, 0.20)
            } else {
                theme.palette.well.with_alpha(0.92)
            },
            1.0,
            if cmd_hov || app.command_palette.open {
                theme.palette.warning
            } else {
                theme.palette.primary.with_alpha(0.28)
            },
            ChamferMask::DIAGONAL,
        );
        let cmd_st = mono_style(
            9.8,
            600,
            if cmd_hov || app.command_palette.open {
                theme.palette.warning
            } else {
                readable_muted(theme, theme.palette.well)
            },
        );
        let (cw, ch) = text.measure("CTRL+K", cmd_st, None);
        text.draw(
            dl,
            atlas,
            "CTRL+K",
            cmd_r.x + (cmd_r.w - cw) * 0.5,
            cmd_r.y + (cmd_r.h - ch) * 0.5,
            None,
            cmd_st,
        );
        app.hits.push(HitTarget {
            rect: cmd_r,
            id: HitId::OpenCommandPalette,
            cursor: CursorKind::Pointer,
        });
        rx -= 6.0;
    }

    // 3. Live FX / 0FPS zero-idle toggle plate
    let fx_lbl = if app.is_hud_animated() { "FX" } else { "0FPS" };
    let fx_w = if app.is_hud_animated() { 42.0 } else { 52.0 };
    rx -= fx_w;
    let fx_r = Rect::new(rx, row_y, fx_w, ctrl_h);
    draw_chip(
        app,
        dl,
        text,
        atlas,
        icons,
        theme,
        fx_r,
        fx_lbl,
        None,
        app.is_hud_animated(),
        HitId::ContinuousFxToggle,
        false,
    );
    rx -= 6.0;

    // 4. Mood Cycler Plate (cycles CRIMSON -> ICE -> VIOLET -> AMBER with smooth Theme::lerp)
    if !mobile {
        let mood_lbl = app.active_preset.short_label();
        let mst = TextStyle::sans_bold(10.5, theme.palette.ink_strong).with_letter_spacing(1.0);
        let (mw, _) = text.measure(mood_lbl, mst, None);
        let mood_w = (mw + 24.0).max(74.0);
        rx -= mood_w;
        let mood_r = Rect::new(rx, row_y, mood_w, ctrl_h);
        draw_hud_button(
            dl,
            text,
            atlas,
            icons,
            theme,
            mood_r,
            mood_lbl,
            &HudButtonConfig {
                chamfer: 6.0,
                corner_mask: ChamferMask::DIAGONAL,
                active: true,
                hovered: app.hovered_hit == Some(HitId::CycleHudMood),
                accent_override: Some(theme.palette.primary_soft),
                font_size: 10.5,
                letter_spacing: 1.0,
                ..Default::default()
            },
        );
        app.hits.push(HitTarget {
            rect: mood_r,
            id: HitId::CycleHudMood,
            cursor: CursorKind::Pointer,
        });
        rx -= 6.0;
    }

    // 5. Persistent one-tap global Audio mute chip while Web Audio is actively playing
    if app.audio_enabled {
        let mute_w = if mobile { 36.0 } else { 72.0 };
        rx -= mute_w;
        let mute_r = Rect::new(rx, row_y, mute_w, ctrl_h);
        draw_chip(
            app,
            dl,
            text,
            atlas,
            icons,
            theme,
            mute_r,
            if mobile { "" } else { "AUDIO" },
            Some(CoreIcon::Volume),
            true,
            HitId::AudioToggle,
            false,
        );
        rx -= 6.0;
    }

    // 6. Center Desktop Sector Navigation Plates (7 chamfered Space-JARVIS tabs)
    if !tablet_or_below {
        let nav_start = brand_r.right() + 14.0;
        let nav_avail = (rx - 10.0 - nav_start).max(200.0);
        let gap = 5.0;
        let item_w = ((nav_avail - gap * 6.0) / 7.0).clamp(72.0, 122.0);
        let total_nav = item_w * 7.0 + gap * 6.0;
        let start_x = nav_start + ((nav_avail - total_nav).max(0.0) * 0.5);

        for (i, room) in Room::ALL.into_iter().enumerate() {
            let rr = Rect::new(start_x + i as f32 * (item_w + gap), row_y, item_w, ctrl_h);
            let active = app.room == room;
            let hovered = app.hovered_hit == Some(HitId::NavRoom(room));
            let lbl = if compact_nav {
                format!("{} {}", room.code(), room.compact_label())
            } else {
                format!("{} {}", room.code(), room.label())
            };
            if active {
                draw_hud_button(
                    dl,
                    text,
                    atlas,
                    icons,
                    theme,
                    rr,
                    &lbl,
                    &HudButtonConfig {
                        chamfer: 6.0,
                        corner_mask: ChamferMask::DIAGONAL,
                        active: true,
                        hovered,
                        accent_override: Some(theme.palette.warning),
                        font_size: if compact_nav { 10.0 } else { 10.6 },
                        letter_spacing: 0.9,
                        bottom_indicator: true,
                        ..Default::default()
                    },
                );
            } else {
                // Quiet inactive top-bar tabs: hover wash only, keeping active sector unmistakable.
                if hovered {
                    dl.round_rect(
                        rr,
                        4.0,
                        theme.palette.primary.with_alpha(if theme.scheme.is_light() {
                            0.10
                        } else {
                            0.14
                        }),
                    );
                }
                let tab_fg = if hovered {
                    theme.palette.ink_strong
                } else {
                    readable_muted(theme, theme.palette.pane)
                };
                let tab_st = TextStyle::sans_semibold(
                    if compact_nav { 10.0 } else { 10.6 },
                    tab_fg,
                )
                .with_letter_spacing(0.9);
                let (tw, th) = text.measure(&lbl, tab_st, None);
                text.draw(
                    dl,
                    atlas,
                    &lbl,
                    rr.x + (rr.w - tw) * 0.5,
                    rr.y + (rr.h - th) * 0.5,
                    None,
                    tab_st,
                );
            }
            app.hits.push(HitTarget {
                rect: rr,
                id: HitId::NavRoom(room),
                cursor: CursorKind::Pointer,
            });
        }
    }
}

/// Draws the secondary horizontal chamfered sector strip on tablet widths (700..1160px).
#[allow(clippy::too_many_arguments)]
pub fn draw_tablet_nav(
    app: &mut ShowcaseWebApp,
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
) {
    let h = sub_nav_height(app.viewport.width);
    if h <= 0.0 {
        return;
    }
    let strip = Rect::new(0.0, TOP_BAR_H, app.viewport.width, h);
    dl.rect(
        strip,
        theme
            .palette
            .pane
            .with_alpha(if theme.scheme.is_dark() { 0.90 } else { 0.96 }),
    );
    dl.rect(
        Rect::new(0.0, TOP_BAR_H + h - 1.0, app.viewport.width, 1.0),
        theme.palette.primary.with_alpha(0.32),
    );

    let gap = 6.0;
    let pad = 16.0;
    let item_w = ((app.viewport.width - pad * 2.0 - gap * 6.0) / 7.0).max(74.0);
    let compact = app.viewport.width < 920.0;
    for (i, room) in Room::ALL.into_iter().enumerate() {
        let rr = Rect::new(pad + i as f32 * (item_w + gap), TOP_BAR_H + 7.0, item_w, 30.0);
        let active = app.room == room;
        let lbl = if compact {
            format!("{} {}", room.code(), room.compact_label())
        } else {
            format!("{} {}", room.code(), room.label())
        };
        draw_hud_button(
            dl,
            text,
            atlas,
            icons,
            theme,
            rr,
            &lbl,
            &HudButtonConfig {
                chamfer: 5.0,
                corner_mask: ChamferMask::DIAGONAL,
                active,
                hovered: app.hovered_hit == Some(HitId::NavRoom(room)),
                accent_override: Some(if active {
                    theme.palette.warning
                } else {
                    theme.palette.primary_soft
                }),
                font_size: 10.2,
                letter_spacing: 0.85,
                bottom_indicator: true,
                ..Default::default()
            },
        );
        app.hits.push(HitTarget {
            rect: rr,
            id: HitId::NavRoom(room),
            cursor: CursorKind::Pointer,
        });
    }
}

/// Renders all global floating Z3 overlays in strict top order:
/// 1. Mobile Space-JARVIS command drawer
/// 2. Live Holo-Target GPU Telemetry Popover (`LOCK // GPU TELEMETRY`)
/// 3. Widgets Dropdown Menu (when open)
/// 4. Widgets Modal Dialog (when open, AnimatedPresence)
/// 5. Status Toast Notification
pub fn draw_global_overlays(
    app: &mut ShowcaseWebApp,
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
) {
    let vp = Rect::new(0.0, 0.0, app.viewport.width, app.viewport.height);

    // 1. Mobile Space-JARVIS navigation & mood command drawer (strictly opaque alpha = 1.0)
    if app.mobile_menu_open {
        let backdrop = Rect::new(
            0.0,
            TOP_BAR_H,
            app.viewport.width,
            (app.viewport.height - TOP_BAR_H).max(0.0),
        );
        let drawer_w = (app.viewport.width - 20.0).min(336.0);
        let row_h = 38.0_f32;
        let needed_h = 56.0 + 7.0 * row_h + 6.0 + 18.0 + 72.0 + 18.0;
        let drawer_h = needed_h.min((app.viewport.height - TOP_BAR_H - 16.0).max(340.0));
        let drawer = Rect::new(
            app.viewport.width - drawer_w - 10.0,
            TOP_BAR_H + 8.0,
            drawer_w,
            drawer_h,
        );
        let d_lay = draw_hud_drawer(
            dl,
            text,
            atlas,
            icons,
            theme,
            Some(backdrop),
            drawer,
            &HudDrawerConfig {
                title: "NAV // SECTORS & MOODS",
                chamfer: 12.0,
                corner_mask: ChamferMask::ALL,
                backdrop_alpha: 0.62,
                show_brackets: true,
                show_close_button: true,
                close_hovered: app.hovered_hit == Some(HitId::MobileMenuToggle),
                left_anchor_bar: true,
                show_header_hatches: true,
                top_cap_bar: true,
                ..Default::default()
            },
        );
        let inner = d_lay.content_rect;
        // Register panel surface first so child buttons win in reverse hit_test and clicks/hovers never leak through
        app.overlay_hits.push(HitTarget {
            rect: drawer,
            id: HitId::OverlaySurface,
            cursor: CursorKind::Default,
        });
        if let Some(close_r) = d_lay.close_button {
            app.overlay_hits.push(HitTarget {
                rect: close_r,
                id: HitId::MobileMenuToggle,
                cursor: CursorKind::Pointer,
            });
        }

        let mut y = inner.y;
        let step_h = ((inner.h - 96.0) / 7.0).clamp(32.0, 38.0);
        for room in Room::ALL {
            let r = Rect::new(inner.x, y, inner.w, step_h - 4.0);
            draw_chip(
                app,
                dl,
                text,
                atlas,
                icons,
                theme,
                r,
                &format!("{} // {}", room.code(), room.label()),
                Some(room.icon()),
                app.room == room,
                HitId::NavRoom(room),
                true,
            );
            y += step_h;
        }

        y += 6.0;
        let head = TextStyle::sans_bold(10.5, readable_muted(theme, theme.palette.card))
            .with_letter_spacing(1.2);
        text.draw(dl, atlas, "TIBERIUS HUD MOODS", inner.x, y, None, head);
        y += 18.0;
        let pw = (inner.w - 6.0) * 0.5;
        for (i, preset) in ThemePreset::HUD_MOODS.into_iter().enumerate() {
            let col = (i % 2) as f32;
            let row = (i / 2) as f32;
            let r = Rect::new(inner.x + col * (pw + 6.0), y + row * 36.0, pw, 31.0);
            draw_chip(
                app,
                dl,
                text,
                atlas,
                icons,
                theme,
                r,
                preset.short_label(),
                None,
                app.active_preset == preset,
                HitId::ThemeQuick(preset),
                true,
            );
        }
    }

    // 2. Live Holo-Target GPU Telemetry Popover (`LOCK // GPU TELEMETRY`, strictly opaque alpha = 1.0)
    if app.telemetry_open {
        let pop_w = (app.viewport.width - 20.0).min(416.0);
        let pop_h = 386.0_f32.min((app.viewport.height - TOP_BAR_H - 16.0).max(320.0));
        let margin_r = if app.viewport.width < 600.0 { 10.0 } else { 14.0 };
        let pop = Rect::new(
            app.viewport.width - pop_w - margin_r,
            TOP_BAR_H + 10.0,
            pop_w,
            pop_h,
        );
        let backdrop = (app.viewport.width < 700.0).then(|| {
            Rect::new(
                0.0,
                TOP_BAR_H,
                app.viewport.width,
                (app.viewport.height - TOP_BAR_H).max(0.0),
            )
        });
        let d_lay = draw_hud_drawer(
            dl,
            text,
            atlas,
            icons,
            theme,
            backdrop,
            pop,
            &HudDrawerConfig {
                title: "LOCK // LIVE GPU TELEMETRY",
                chamfer: 12.0,
                corner_mask: ChamferMask::ALL,
                backdrop_alpha: 0.45,
                show_brackets: true,
                show_close_button: true,
                close_hovered: app.hovered_hit == Some(HitId::TelemetryToggle),
                left_anchor_bar: true,
                show_header_hatches: true,
                top_cap_bar: true,
                ..Default::default()
            },
        );
        let inner = d_lay.content_rect;
        app.overlay_hits.push(HitTarget {
            rect: pop,
            id: HitId::OverlaySurface,
            cursor: CursorKind::Default,
        });
        if let Some(close_r) = d_lay.close_button {
            app.overlay_hits.push(HitTarget {
                rect: close_r,
                id: HitId::TelemetryToggle,
                cursor: CursorKind::Pointer,
            });
        }

        let mut y = inner.y;
        let x = inner.x;
        let inner_w = inner.w;
        let muted = readable_muted(theme, theme.palette.card);
        let accent = readable_accent(theme, theme.palette.primary_soft, theme.palette.card);
        let bind_word = if app.last_uniform_binds == 1 {
            "bind"
        } else {
            "binds"
        };
        let cap_bytes = app.last_drawlist_cap_bytes.max(app.last_drawlist_bytes);
        let rows: [(&str, String); 9] = [
            (
                "GPU BACKEND",
                format!("{} ({})", app.gpu_backend_label, app.surface_format_label),
            ),
            (
                "ADAPTER",
                if app.gpu_adapter_name.is_empty() {
                    "Browser GPU".into()
                } else {
                    app.gpu_adapter_name.clone()
                },
            ),
            (
                "FRAME PACING",
                if app.is_idle {
                    "0 FPS · IDLE (0% CPU)".into()
                } else {
                    format!("{:.1} FPS · LIVE", app.last_fps)
                },
            ),
            (
                "DRAW OPS -> RUNS",
                format!(
                    "{} ops -> {} GPU runs",
                    app.last_batch_stats.total_ops, app.last_batch_stats.draw_runs
                ),
            ),
            (
                "DRAWLIST ARENA",
                format!(
                    "{:.1} KB / {:.1} KB cap",
                    app.last_drawlist_bytes as f32 / 1024.0,
                    cap_bytes as f32 / 1024.0
                ),
            ),
            (
                "PRIMITIVES",
                format!(
                    "{} SDF · {} Tex · {} FX · {} WGSL",
                    app.last_batch_stats.sdf_instances,
                    app.last_batch_stats.tex_instances,
                    app.last_batch_stats.fx_instances,
                    app.last_batch_stats.custom_draws
                ),
            ),
            (
                "UNIFORM BINDS",
                format!("{} {bind_word} (@group(0))", app.last_uniform_binds),
            ),
            (
                "TEXTURE ATLAS",
                format!("{:.1}% shelf (2048×2048)", app.last_atlas_usage_pct),
            ),
            (
                "TEXT CACHE",
                format!(
                    "{} hits · {} culled · 0 clones",
                    app.last_text_stats.shape_hits, app.last_text_stats.culled_draws
                ),
            ),
        ];

        for (k, v) in rows {
            text.draw(
                dl,
                atlas,
                k,
                x,
                y,
                None,
                TextStyle::sans_bold(10.5, muted).with_letter_spacing(0.7),
            );
            let val_s = mono_style(10.8, 600, accent);
            let max_v = inner_w * 0.66;
            let disp = text.truncate_to_width(&v, val_s, max_v, "…");
            let (vw, _) = text.measure(&disp, val_s, None);
            text.draw(dl, atlas, &disp, x + inner_w - vw, y, None, val_s);
            y += 22.0;
        }

        y += 8.0;
        let btn_w = (inner_w - 8.0) * 0.5;
        let fx_r = Rect::new(x, y, btn_w, 34.0);
        draw_chip(
            app,
            dl,
            text,
            atlas,
            icons,
            theme,
            fx_r,
            if app.continuous_fx {
                "PAUSE FX (0FPS)"
            } else {
                "RESUME LIVE FX"
            },
            Some(if app.continuous_fx {
                CoreIcon::Pause
            } else {
                CoreIcon::Play
            }),
            !app.continuous_fx,
            HitId::ContinuousFxToggle,
            true,
        );
        let batch_r = Rect::new(x + btn_w + 8.0, y, btn_w, 34.0);
        draw_chip(
            app,
            dl,
            text,
            atlas,
            icons,
            theme,
            batch_r,
            if app.batching_enabled {
                "BATCHER: ON"
            } else {
                "BATCHER: OFF"
            },
            Some(CoreIcon::Layers),
            app.batching_enabled,
            HitId::BatcherToggle,
            true,
        );
        y += 42.0;
        let json_r = Rect::new(x, y, inner_w, 34.0);
        draw_chip(
            app,
            dl,
            text,
            atlas,
            icons,
            theme,
            json_r,
            "COPY LIVE THEME JSON (SERDE)",
            Some(CoreIcon::Copy),
            false,
            HitId::CopyThemeJson,
            true,
        );
    }

    // 3. Widgets Dropdown Menu (Z3 viewport-clamped)
    if app.room == Room::Widgets
        && app.widget_tab_state.active_index == 0
        && app.widget_dropdown_state.open
    {
        draw_dropdown_menu(
            dl,
            text,
            atlas,
            icons,
            theme,
            app.widget_dropdown_trigger,
            vp,
            &app.widget_dropdown_opts,
            &app.widget_dropdown_state,
        );
    }

    // 4. Widgets Modal Dialog (Z3 centered with AnimatedPresence elastic enter/exit)
    if app.dialog_presence.should_render() {
        let cfg = DialogConfig::new(
            "VELLUM // Z3 ANIMATED MODAL",
            "Rendered inside the single wgpu RenderPass with AnimatedPresence elastic scale+rise via DrawList::animate_range and Elevation::Z3Elevated. Press Escape, click outside, or choose an action below.",
        )
        .with_icon(CoreIcon::Sparkles)
        .with_width((app.viewport.width - 32.0).min(460.0))
        .with_actions(vec![
            DialogAction::new("cancel", "Dismiss", ButtonStyle::Ghost),
            DialogAction::new("confirm", "Cycle Mood", ButtonStyle::Primary),
        ]);
        let hovered_action = match app.hovered_hit {
            Some(HitId::DialogAction(i)) => Some(i),
            _ => None,
        };
        let rects = draw_dialog_animated(
            dl,
            text,
            atlas,
            icons,
            theme,
            vp,
            &cfg,
            hovered_action,
            &app.dialog_presence,
        );
        app.widget_dialog_rects = rects.clone();

        if app.dialog_presence.is_interactive() {
            app.overlay_hits.push(HitTarget {
                rect: vp,
                id: HitId::DialogBackdrop,
                cursor: CursorKind::Default,
            });
            if let Some(close_r) = rects.close_button {
                app.overlay_hits.push(HitTarget {
                    rect: close_r,
                    id: HitId::DialogClose,
                    cursor: CursorKind::Pointer,
                });
            }
            for (i, &ar) in rects.action_rects.iter().enumerate() {
                app.overlay_hits.push(HitTarget {
                    rect: ar,
                    id: HitId::DialogAction(i),
                    cursor: CursorKind::Pointer,
                });
            }
        }
    }

    // 5. Status Toast (AnimatedPresence slide-up + progress burn-down bar!)
    if let Some((toast, ttl)) = &app.toast
        && app.toast_presence.should_render()
    {
        let rem_01 = (*ttl / app.toast_duration.max(0.1)).clamp(0.0, 1.0);
        draw_toast_animated(
            dl,
            text,
            atlas,
            theme,
            vp,
            toast,
            &app.toast_presence,
            Some(rem_01),
        );
    }
}
