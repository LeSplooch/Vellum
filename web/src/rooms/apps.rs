//! Sector 02 (`02 // LIVE APPS`) & Reusable 6-Workstation Interactive Space-JARVIS Renderer.
//!
//! Every single live application inherits the active Space-JARVIS MK-IV / Vellum [`Theme`]
//! seamlessly — chamfered HUD frames, tracked Oxanium + JetBrains Mono typography, mood-reactive
//! custom WGSL shaders (`RaymarchViewportPass`, `SpectrumAnalyzerPass`, `FluidFieldPass`),
//! interactive `draw_hud_scrollbar`, and zero hardcoded theme overrides:
//! 1. Vellum Sculpt (Real-Time PBR 3D Raymarched CAD Viewport via Custom WGSL + Drag Orbit + HUD)
//! 2. Vellum Studio DAW (5-Stem Web Audio Synth + 16-Step Sequencer Pads + WGSL FFT + 6 Faders)
//! 3. Vellum Flow (Interactive 8-Vortex Curl Fluid Field via Custom WGSL + ParticlePool Bursts)
//! 4. Meridian Desk (Tactical Streaming Financial Terminal + Live OHLC Hover + Buy/Sell Fills)
//! 5. Prism Graph (Tactical Blueprint Node Graph CAD + Draggable Nodes + Live Shader Output)
//! 6. Vellum Track (Tactical Issue Workspace + HoverPillTracker + Scrollable HUD Notes)

use vellum::prelude::*;

use crate::fluid_pass::FluidPayload;
use crate::layout::{
    display_hud, draw_chip, draw_room_header, mono_style, readable_accent, readable_muted,
};
use crate::raymarch_pass::RaymarchPayload;
use crate::spectrum_pass::{SpectrumAnalyzerPass, SpectrumPayload};
use crate::state::{
    HitId, HitTarget, ShowcaseAppId, ShowcaseWebApp, SliderDrag, hud_card_scroll_config,
};

#[inline]
fn rgb4(c: Color) -> [f32; 4] {
    [c.r, c.g, c.b, 1.0]
}

/// Draws the shared Space-JARVIS MK-IV chamfered outer chassis + header strip for any live app.
fn draw_app_chassis(dl: &mut DrawList, theme: &Theme, frame: Rect, top_h: f32) {
    let fill_a = if theme.scheme.is_dark() { 0.94 } else { 0.98 };
    dl.chamfer_rect(
        frame,
        12.0,
        theme.palette.card.with_alpha(fill_a),
        1.2,
        theme.palette.primary.with_alpha(0.55),
        ChamferMask::ALL,
    );
    // Subtle recessed top toolbar header fill + tactical divider line
    dl.chamfer_rect(
        Rect::new(frame.x + 1.0, frame.y + 1.0, frame.w - 2.0, top_h - 1.0),
        11.0,
        theme.palette.pane.with_alpha(fill_a),
        0.0,
        Color::TRANSPARENT,
        ChamferMask::TOP_LEFT | ChamferMask::TOP_RIGHT,
    );
    dl.rect(
        Rect::new(frame.x + 1.0, frame.y + top_h - 1.0, frame.w - 2.0, 1.0),
        theme.palette.primary.with_alpha(0.32),
    );
    // Signature top-left gold anchor cap
    dl.rect(
        Rect::new(frame.x + 16.0, frame.y, 44.0, 2.5),
        theme.palette.warning,
    );
}

/// Compact Space-JARVIS chamfered control plate used inside embedded app toolbars & docks.
#[allow(clippy::too_many_arguments)]
fn draw_app_btn(
    app: &mut ShowcaseWebApp,
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    rect: Rect,
    label: &str,
    icon: Option<CoreIcon>,
    active: bool,
    accent: Color,
    hit_id: HitId,
) {
    let hovered = app.hovered_hit.as_ref() == Some(&hit_id);
    draw_hud_button(
        dl,
        text,
        atlas,
        icons,
        theme,
        rect,
        label,
        &HudButtonConfig {
            chamfer: (rect.h * 0.20).clamp(4.0, 6.0),
            corner_mask: ChamferMask::DIAGONAL,
            active,
            hovered,
            accent_override: Some(accent),
            icon,
            font_size: if rect.w < 78.0 { 9.5 } else { 10.2 },
            letter_spacing: 0.7,
            bottom_indicator: active && rect.h >= 28.0,
        },
    );
    app.hits.push(HitTarget {
        rect,
        id: hit_id,
        cursor: CursorKind::Pointer,
    });
}

/// Full Sector 02 (`02 // LIVE APPS`) showcasing all 6 Space-JARVIS live workstations at full scale.
#[allow(clippy::too_many_arguments)]
pub fn render(
    app: &mut ShowcaseWebApp,
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    area: Rect,
) -> f32 {
    let mobile = area.w < 640.0;
    let pad = if mobile { 12.0 } else { 24.0 };
    let max_w = (area.w - pad * 2.0).min(1320.0);
    let ox = area.x + (area.w - max_w) * 0.5;
    let mut y = area.y + if mobile { 14.0 } else { 20.0 };

    y = draw_room_header(
        dl,
        text,
        atlas,
        theme,
        ox,
        y,
        max_w,
        "02",
        "SIX LIVE TACTICAL WORKSTATIONS",
        "Switch live between a 48-step PBR 3D raymarcher, 5-stem Web Audio DAW with 16-step sequencer, curl-fluid vortex field, streaming financial desk, shader node CAD, and issue workspace — every pixel & WGSL shader synchronized live with your active Space-JARVIS mood.",
        mobile,
    );

    // 6-App Chamfered Switcher Bar (2x3 on mobile, 6x1 on desktop)
    let cols = if mobile { 2 } else { 6 };
    let gap = 8.0;
    let btn_h = if mobile { 38.0 } else { 36.0 };
    let btn_w = (max_w - gap * (cols as f32 - 1.0)) / cols as f32;
    for (i, id) in ShowcaseAppId::ALL.into_iter().enumerate() {
        let r = Rect::new(
            ox + (i % cols) as f32 * (btn_w + gap),
            y + (i / cols) as f32 * (btn_h + gap),
            btn_w,
            btn_h,
        );
        let lbl = if mobile {
            id.short_label().to_string()
        } else {
            format!("{} {}", id.code(), id.short_label())
        };
        draw_chip(
            app,
            dl,
            text,
            atlas,
            icons,
            theme,
            r,
            &lbl,
            None,
            app.active_showcase_app == id,
            HitId::SelectShowcaseApp(id),
            false,
        );
    }
    let rows = ShowcaseAppId::ALL.len().div_ceil(cols);
    y += rows as f32 * (btn_h + gap) + 12.0;

    // Active app title + tactical descriptor bar
    let active = app.active_showcase_app;
    let title_s = TextStyle::sans_bold(15.0, theme.palette.ink_strong).with_letter_spacing(0.8);
    let (_, title_h) = text.measure_wrapped(active.full_title(), title_s, max_w);
    text.draw_wrapped(dl, atlas, active.full_title(), ox, y, max_w, title_s);
    y += title_h + 5.0;

    let tag_s = mono_style(
        11.5,
        600,
        readable_accent(theme, theme.palette.warning, theme.palette.canvas),
    );
    let (_, tag_h) = text.measure_wrapped(active.aesthetic_tag(), tag_s, max_w);
    text.draw_wrapped(dl, atlas, active.aesthetic_tag(), ox, y, max_w, tag_s);
    y += tag_h + 14.0;

    // Full-scale embedded interactive application window framed by holo-target brackets
    let app_h = if mobile { 548.0 } else { 564.0 };
    let frame_rect = Rect::new(ox, y, max_w, app_h);
    draw_hud_brackets(
        dl,
        frame_rect.inset(-4.0),
        18.0,
        1.8,
        theme.palette.primary_soft.with_alpha(0.85),
        Some(theme.palette.warning),
    );
    render_live_app_window(app, dl, text, atlas, icons, theme, frame_rect, false);

    (frame_rect.y + frame_rect.h + 28.0) - area.y
}

/// Renders whichever of the 6 live Vellum apps is currently selected inside `frame`,
/// inheriting `theme` across every widget, surface, scrollbar, and custom WGSL pass.
#[allow(clippy::too_many_arguments)]
pub fn render_live_app_window(
    app: &mut ShowcaseWebApp,
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    frame: Rect,
    compact_hero: bool,
) {
    match app.active_showcase_app {
        ShowcaseAppId::DawMixer => {
            render_daw_mixer(app, dl, text, atlas, icons, theme, frame, compact_hero)
        }
        ShowcaseAppId::Raymarch3D => {
            render_raymarch_studio(app, dl, text, atlas, icons, theme, frame, compact_hero)
        }
        ShowcaseAppId::FluidSim => {
            render_fluid_sim(app, dl, text, atlas, icons, theme, frame, compact_hero)
        }
        ShowcaseAppId::DaylightFinance => {
            render_tactical_finance(app, dl, text, atlas, icons, theme, frame, compact_hero)
        }
        ShowcaseAppId::NodeGraphCad => {
            render_node_graph_cad(app, dl, text, atlas, icons, theme, frame, compact_hero)
        }
        ShowcaseAppId::CodeWorkspace => {
            render_code_workspace(app, dl, text, atlas, icons, theme, frame, compact_hero)
        }
    }
}

// ===========================================================================
// 1. Vellum Studio DAW — 5-Stem Web Audio + 16-Step Sequencer + WGSL FFT
// ===========================================================================
#[allow(clippy::too_many_arguments)]
fn render_daw_mixer(
    app: &mut ShowcaseWebApp,
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    frame: Rect,
    compact_hero: bool,
) {
    let mobile = frame.w < 540.0;
    let top_h = 46.0;
    draw_app_chassis(dl, theme, frame, top_h);

    let play_w = if mobile { 72.0 } else { 84.0 };
    let play_r = Rect::new(frame.x + 12.0, frame.y + 8.0, play_w, 30.0);
    draw_app_btn(
        app,
        dl,
        text,
        atlas,
        icons,
        theme,
        play_r,
        if app.spectrum_playing { "PLAY" } else { "STOP" },
        Some(if app.spectrum_playing {
            CoreIcon::Pause
        } else {
            CoreIcon::Play
        }),
        app.spectrum_playing,
        if app.spectrum_playing {
            theme.palette.success
        } else {
            theme.palette.primary_soft
        },
        HitId::SpectrumPlayToggle,
    );

    let audio_w = if mobile { 92.0 } else { 130.0 };
    let audio_r = Rect::new(play_r.right() + 6.0, frame.y + 8.0, audio_w, 30.0);
    let audio_on = app.audio_enabled;
    draw_app_btn(
        app,
        dl,
        text,
        atlas,
        icons,
        theme,
        audio_r,
        if audio_on {
            if mobile { "LIVE" } else { "AUDIO LIVE" }
        } else if mobile {
            "UNMUTE"
        } else {
            "ENABLE AUDIO"
        },
        Some(if audio_on {
            CoreIcon::Volume
        } else {
            CoreIcon::VolumeMute
        }),
        audio_on,
        if audio_on {
            theme.palette.warning
        } else {
            theme.palette.primary_soft
        },
        HitId::AudioToggle,
    );

    // Live Bar:Beat:Step LCD readout + BPM -/+ plates
    let t = app.elapsed_secs as f32;
    let beats = if app.spectrum_playing {
        (t * (app.spectrum_bpm / 60.0)) as u32
    } else {
        16
    };
    let lcd = if mobile {
        format!(
            "{:02}:{} | {:.0}",
            1 + beats / 4,
            1 + beats % 4,
            app.spectrum_bpm
        )
    } else {
        format!(
            "{:03}:{}:{:02} | {:.0} BPM",
            1 + beats / 4,
            1 + beats % 4,
            app.daw_current_step + 1,
            app.spectrum_bpm
        )
    };
    let lcd_x = audio_r.right() + 6.0;
    let bpm_btn_w = 26.0;
    let lcd_w = if mobile {
        (frame.right() - 12.0 - lcd_x - bpm_btn_w * 2.0 - 8.0).max(70.0)
    } else {
        172.0
    };
    let lcd_r = Rect::new(lcd_x, frame.y + 8.0, lcd_w, 30.0);
    dl.chamfer_rect(
        lcd_r,
        5.0,
        theme.palette.well,
        1.0,
        theme.palette.primary.with_alpha(0.42),
        ChamferMask::DIAGONAL,
    );
    let lcd_col = readable_accent(theme, theme.palette.warning, theme.palette.well);
    let lcd_s = mono_style(10.5, 600, lcd_col);
    let (_, lh) = text.measure(&lcd, lcd_s, None);
    text.draw(
        dl,
        atlas,
        &lcd,
        lcd_r.x + 8.0,
        lcd_r.y + (lcd_r.h - lh) * 0.5,
        Some(lcd_r.w - 14.0),
        lcd_s,
    );

    let minus_r = Rect::new(lcd_r.right() + 4.0, frame.y + 8.0, bpm_btn_w, 30.0);
    let plus_r = Rect::new(minus_r.right() + 4.0, frame.y + 8.0, bpm_btn_w, 30.0);
    for (r, lbl, delta) in [(minus_r, "-", -4i8), (plus_r, "+", 4i8)] {
        if r.right() <= frame.right() - 8.0 {
            draw_app_btn(
                app,
                dl,
                text,
                atlas,
                icons,
                theme,
                r,
                lbl,
                None,
                false,
                theme.palette.primary_soft,
                HitId::DawBpmStep(delta),
            );
        }
    }

    if frame.w >= 760.0 {
        let lbl = if audio_on {
            "5-STEM WEB AUDIO // WGSL FFT"
        } else {
            "WEB AUDIO SYNTH // CLICK ENABLE AUDIO"
        };
        let ls = mono_style(10.0, 600, readable_muted(theme, theme.palette.pane));
        let (lw, _) = text.measure(lbl, ls, None);
        if plus_r.right() + 14.0 + lw < frame.right() - 14.0 {
            text.draw(
                dl,
                atlas,
                lbl,
                frame.x + frame.w - 14.0 - lw,
                frame.y + 16.0,
                None,
                ls,
            );
        }
    }

    // Upper Deck: Live Custom WGSL 32-Band Stereo Spectrum + Dual Phosphor Oscilloscope
    let pad = 10.0;
    let scope_h = if compact_hero {
        (frame.h * 0.28).clamp(96.0, 126.0)
    } else {
        (frame.h * 0.30).clamp(124.0, 162.0)
    };
    let scope_r = Rect::new(
        frame.x + pad,
        frame.y + top_h + pad,
        frame.w - pad * 2.0,
        scope_h,
    );
    dl.chamfer_rect(
        scope_r,
        8.0,
        theme.palette.well,
        1.0,
        theme.palette.primary.with_alpha(0.42),
        ChamferMask::DIAGONAL,
    );

    let any_solo = app.daw_solo.iter().take(5).any(|&s| s);
    let active_gain: f32 = app
        .daw_faders
        .iter()
        .enumerate()
        .take(5)
        .map(|(i, &f)| {
            let audible = !app.daw_mute[i] && (!any_solo || app.daw_solo[i]);
            if audible { f } else { 0.0 }
        })
        .sum::<f32>()
        / 3.6
        * app.daw_faders[5];

    let inner_scope = scope_r.inset_xy(4.0, 4.0);
    dl.push_clip(inner_scope);
    if let Some(pass_id) = app.spectrum_pass_id {
        let live_bands = if app.audio_enabled && app.spectrum_playing {
            app.live_audio_bands
        } else {
            None
        };
        let bands = live_bands.unwrap_or_else(|| {
            SpectrumAnalyzerPass::synthesize_bands(
                t,
                app.spectrum_bpm,
                app.spectrum_playing && !app.reduced_motion,
            )
        });
        let payload = SpectrumPayload {
            bpm: app.spectrum_bpm,
            master_gain: if live_bands.is_some() {
                1.0
            } else {
                active_gain.clamp(0.05, 1.2)
            },
            playing: if app.spectrum_playing && !app.reduced_motion {
                1.0
            } else {
                0.0
            },
            accent_shift: 0.45,
            primary_rgb: rgb4(theme.palette.primary),
            gold_rgb: rgb4(theme.palette.warning),
            bg_rgb: rgb4(theme.palette.canvas),
            bands,
        };
        dl.push_custom(pass_id, inner_scope, bytemuck::bytes_of(&payload));
    }
    dl.pop_clip();

    draw_hud_badge(
        dl,
        text,
        atlas,
        icons,
        theme,
        Point::new(inner_scope.x + 8.0, inner_scope.y + 8.0),
        if app.audio_enabled && app.spectrum_playing {
            "LIVE WEB AUDIO FFT // WGSL"
        } else {
            "WGSL SPECTRUM // DUAL SCOPE"
        },
        if app.audio_enabled && app.spectrum_playing {
            theme.palette.success
        } else {
            theme.palette.warning
        },
        None,
    );

    // Middle Deck: Interactive 16-Step Live Pattern Sequencer (4 rows: KCK, SNR, HAT, BAS)
    let seq_y = scope_r.bottom() + 8.0;
    let seq_h = if compact_hero { 70.0 } else { 88.0 };
    let seq_r = Rect::new(frame.x + pad, seq_y, frame.w - pad * 2.0, seq_h);
    dl.chamfer_rect(
        seq_r,
        7.0,
        theme.palette.well,
        1.0,
        theme.palette.primary.with_alpha(0.32),
        ChamferMask::DIAGONAL,
    );
    let lbl_w = if mobile { 32.0 } else { 44.0 };
    let grid_x = seq_r.x + lbl_w + 6.0;
    let grid_w = seq_r.w - lbl_w - 12.0;
    let pad_gap = 3.0;
    let cell_w = (grid_w - pad_gap * 15.0) / 16.0;
    let cell_h = (seq_h - 10.0 - pad_gap * 3.0) / 4.0;
    let row_meta = [
        ("KCK", theme.palette.primary_soft),
        ("SNR", theme.palette.warning),
        ("HAT", theme.palette.success),
        ("BAS", theme.palette.info),
    ];
    for (row_i, (r_lbl, r_col)) in row_meta.into_iter().enumerate() {
        let ry = seq_r.y + 5.0 + row_i as f32 * (cell_h + pad_gap);
        text.draw(
            dl,
            atlas,
            r_lbl,
            seq_r.x + 8.0,
            ry + (cell_h - 11.0) * 0.5,
            None,
            mono_style(9.0, 600, readable_accent(theme, r_col, theme.palette.well)),
        );
        for col_i in 0..16 {
            let cx = grid_x + col_i as f32 * (cell_w + pad_gap);
            let pr = Rect::new(cx, ry, cell_w, cell_h);
            let active = app.daw_pattern[row_i][col_i];
            let is_head = app.spectrum_playing && app.daw_current_step == col_i;
            let fill = if active && is_head {
                theme.palette.ink_strong
            } else if active {
                r_col.with_alpha(0.88)
            } else if is_head {
                theme.palette.primary.with_alpha(0.32)
            } else if (col_i / 4) % 2 == 0 {
                theme.palette.card.with_alpha(0.86)
            } else {
                theme.palette.pane.with_alpha(0.70)
            };
            dl.chamfer_rect(
                pr,
                2.5,
                fill,
                if is_head { 1.0 } else { 0.0 },
                if is_head {
                    theme.palette.warning
                } else {
                    Color::TRANSPARENT
                },
                ChamferMask::DIAGONAL,
            );
            app.hits.push(HitTarget {
                rect: pr,
                id: HitId::DawStepPad(row_i, col_i),
                cursor: CursorKind::Pointer,
            });
        }
    }

    // Lower Deck: 6 Interactive Channel Strips (Draggable Faders + Solo/Mute + Live VU Meters)
    let ch_y = seq_r.bottom() + 8.0;
    let ch_h = (frame.bottom() - ch_y - pad).max(118.0);
    let names = if mobile {
        ["DRM", "BAS", "SYN", "PAD", "VOX", "MST"]
    } else {
        ["DRUMS", "BASS", "LEAD", "PAD", "VOX", "MASTER"]
    };
    let accents = [
        theme.palette.primary_soft,
        theme.palette.info,
        theme.palette.success,
        theme.palette.secondary,
        theme.palette.warning,
        theme.palette.primary,
    ];
    let ch_gap = 6.0;
    let ch_w = (frame.w - pad * 2.0 - ch_gap * 5.0) / 6.0;

    for i in 0..6 {
        let cx = frame.x + pad + i as f32 * (ch_w + ch_gap);
        let strip = Rect::new(cx, ch_y, ch_w, ch_h);
        let is_master = i == 5;
        let strip_bg = if is_master {
            theme.palette.elevated.with_alpha(0.92)
        } else {
            theme.palette.pane.with_alpha(0.88)
        };
        dl.chamfer_rect(
            strip,
            7.0,
            strip_bg,
            1.0,
            if is_master {
                theme.palette.warning.with_alpha(0.58)
            } else {
                theme.palette.primary.with_alpha(0.28)
            },
            ChamferMask::DIAGONAL,
        );

        let ns = mono_style(
            if mobile { 9.0 } else { 10.0 },
            600,
            readable_accent(theme, accents[i], strip_bg),
        );
        let (nw, _) = text.measure(names[i], ns, None);
        text.draw(
            dl,
            atlas,
            names[i],
            strip.center().x - nw * 0.5,
            strip.y + 6.0,
            None,
            ns,
        );

        let sm_y = strip.y + 22.0;
        let sm_h = if mobile { 24.0 } else { 20.0 };
        let sm_w = ((strip.w - 10.0) * 0.5).max(16.0);
        let solo_r = Rect::new(strip.x + 4.0, sm_y, sm_w, sm_h);
        let mute_r = Rect::new(strip.x + strip.w - 4.0 - sm_w, sm_y, sm_w, sm_h);

        let s_on = app.daw_solo[i];
        let s_bg = if s_on {
            theme.palette.warning
        } else {
            theme.palette.well
        };
        dl.chamfer_rect(
            solo_r,
            3.5,
            s_bg,
            1.0,
            if s_on {
                theme.palette.warning
            } else {
                theme.palette.primary.with_alpha(0.28)
            },
            ChamferMask::DIAGONAL,
        );
        let ss = mono_style(
            9.5,
            600,
            if s_on {
                theme.palette.ink_on_primary
            } else {
                readable_muted(theme, s_bg)
            },
        );
        let (sw, sh) = text.measure("S", ss, None);
        text.draw(
            dl,
            atlas,
            "S",
            solo_r.center().x - sw * 0.5,
            solo_r.y + (sm_h - sh) * 0.5,
            None,
            ss,
        );
        app.hits.push(HitTarget {
            rect: solo_r,
            id: HitId::DawSolo(i),
            cursor: CursorKind::Pointer,
        });

        let m_on = app.daw_mute[i];
        let m_bg = if m_on {
            theme.palette.danger
        } else {
            theme.palette.well
        };
        dl.chamfer_rect(
            mute_r,
            3.5,
            m_bg,
            1.0,
            if m_on {
                theme.palette.danger
            } else {
                theme.palette.primary.with_alpha(0.28)
            },
            ChamferMask::DIAGONAL,
        );
        let ms = mono_style(
            9.5,
            600,
            if m_on {
                theme.palette.ink_on_primary
            } else {
                readable_muted(theme, m_bg)
            },
        );
        let (mw, mh) = text.measure("M", ms, None);
        text.draw(
            dl,
            atlas,
            "M",
            mute_r.center().x - mw * 0.5,
            mute_r.y + (sm_h - mh) * 0.5,
            None,
            ms,
        );
        app.hits.push(HitTarget {
            rect: mute_r,
            id: HitId::DawMute(i),
            cursor: CursorKind::Pointer,
        });

        let track_top = sm_y + sm_h + 7.0;
        let track_h = (strip.bottom() - track_top - 22.0).max(40.0);
        let track_x = strip.center().x - 8.0;
        let track_r = Rect::new(track_x, track_top, 6.0, track_h);
        dl.rect_rounded(track_r, CornerRadii::all(2.0), theme.palette.well);

        let val = app.daw_faders[i].clamp(0.0, 1.0);
        let fill_h = track_h * val;
        dl.rect_rounded(
            Rect::new(track_r.x, track_r.bottom() - fill_h, track_r.w, fill_h),
            CornerRadii::all(2.0),
            accents[i].with_alpha(0.82),
        );

        let audible = !m_on && (!any_solo || s_on || is_master);
        let vu_pulse = if let Some(vu) = app.live_daw_vu
            && app.audio_enabled
            && app.spectrum_playing
        {
            if audible { vu[i].clamp(0.03, 0.98) } else { 0.02 }
        } else if app.spectrum_playing && audible {
            let phase = t * (4.2 + i as f32 * 0.9) + i as f32 * 1.7;
            (val * (0.58 + 0.36 * phase.sin().abs())).clamp(0.04, 0.98)
        } else if audible {
            val * 0.25
        } else {
            0.02
        };
        let vu_x = track_x + 11.0;
        let vu_bg = Rect::new(vu_x, track_top, 5.0, track_h);
        dl.rect_rounded(vu_bg, CornerRadii::all(2.0), theme.palette.well);
        let vu_h = track_h * vu_pulse;
        let vu_col = if vu_pulse > 0.84 {
            theme.palette.danger
        } else if vu_pulse > 0.65 {
            theme.palette.warning
        } else {
            theme.palette.success
        };
        dl.rect_rounded(
            Rect::new(vu_x, vu_bg.bottom() - vu_h, 5.0, vu_h),
            CornerRadii::all(2.0),
            vu_col,
        );

        let cap_y = track_r.bottom() - fill_h - 7.0;
        let cap_r = Rect::new(
            track_x - 9.0,
            cap_y.clamp(track_top - 3.0, track_r.bottom() - 11.0),
            24.0,
            14.0,
        );
        dl.chamfer_rect(
            cap_r,
            3.0,
            theme.palette.elevated,
            1.0,
            accents[i].with_alpha(0.82),
            ChamferMask::ALL,
        );
        dl.rect(
            Rect::new(cap_r.x + 4.0, cap_r.center().y - 0.75, cap_r.w - 8.0, 1.5),
            theme.palette.warning,
        );

        let hit_fader = Rect::new(strip.x + 2.0, track_top, strip.w - 4.0, track_h);
        app.hits.push(HitTarget {
            rect: hit_fader,
            id: HitId::DawFader(i),
            cursor: CursorKind::Grab,
        });

        let db = -36.0 + val * 42.0;
        let db_txt = format!("{db:+.0}");
        let dbs = mono_style(9.0, 600, readable_muted(theme, strip_bg));
        let (dw, _) = text.measure(&db_txt, dbs, None);
        text.draw(
            dl,
            atlas,
            &db_txt,
            strip.center().x - dw * 0.5,
            strip.bottom() - 16.0,
            None,
            dbs,
        );
    }
}

// ===========================================================================
// 2. Vellum Sculpt — Real-Time PBR 3D Raymarched Viewport (Custom WGSL!)
// ===========================================================================
#[allow(clippy::too_many_arguments)]
fn render_raymarch_studio(
    app: &mut ShowcaseWebApp,
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    frame: Rect,
    compact_hero: bool,
) {
    let mobile = frame.w < 540.0;
    let top_h = 46.0;
    draw_app_chassis(dl, theme, frame, top_h);

    let scenes = if mobile {
        ["METABALL", "GYRO", "CRYSTAL"]
    } else {
        ["LIQUID METABALLS", "KINETIC GYRO", "OCTA CRYSTAL"]
    };
    // Right side Spin + Reset chamfered plates placed first so left scene chips fit remaining width
    let pad_r = if mobile { 8.0 } else { 12.0 };
    let gap = if mobile { 4.0 } else { 6.0 };
    let rst_r = Rect::new(frame.right() - pad_r - 30.0, frame.y + 8.0, 30.0, 30.0);
    draw_app_btn(
        app,
        dl,
        text,
        atlas,
        icons,
        theme,
        rst_r,
        "",
        Some(CoreIcon::Refresh),
        false,
        theme.palette.primary_soft,
        HitId::RaymarchReset,
    );

    let spin_w = if mobile { 54.0 } else { 84.0 };
    let spin_r = Rect::new(rst_r.x - spin_w - gap, frame.y + 8.0, spin_w, 30.0);
    draw_app_btn(
        app,
        dl,
        text,
        atlas,
        icons,
        theme,
        spin_r,
        if app.rm_spin { "ORBIT" } else { "PAUSE" },
        None,
        app.rm_spin,
        if app.rm_spin {
            theme.palette.success
        } else {
            theme.palette.primary_soft
        },
        HitId::RaymarchSpinToggle,
    );

    let mut sx = frame.x + pad_r;
    let scene_avail = (spin_r.x - gap - sx).max(120.0);
    let sw = if mobile {
        ((scene_avail - gap * 2.0) / 3.0).floor().max(48.0)
    } else {
        132.0_f32.min(((scene_avail - gap * 2.0) / 3.0).floor())
    };
    for (i, lbl) in scenes.into_iter().enumerate() {
        let r = Rect::new(sx, frame.y + 8.0, sw, 30.0);
        let sel = app.rm_scene == i;
        draw_app_btn(
            app,
            dl,
            text,
            atlas,
            icons,
            theme,
            r,
            lbl,
            None,
            sel,
            if sel {
                theme.palette.warning
            } else {
                theme.palette.primary_soft
            },
            HitId::RaymarchScene(i),
        );
        sx += sw + gap;
    }

    // Bottom Material & Roughness Dock
    let dock_h = if mobile { 84.0 } else { 54.0 };
    let vp_rect = Rect::new(
        frame.x + 10.0,
        frame.y + top_h + 10.0,
        frame.w - 20.0,
        (frame.h - top_h - dock_h - 24.0).max(160.0),
    );
    app.rm_viewport_rect = vp_rect;

    dl.push_clip(vp_rect);
    if let Some(pass_id) = app.raymarch_pass_id {
        let payload = RaymarchPayload {
            anim_time: app.rm_anim_time,
            yaw: app.rm_yaw,
            pitch: app.rm_pitch,
            zoom: app.rm_zoom,
            roughness: app.rm_roughness,
            scene_id: app.rm_scene as f32,
            mat_id: app.rm_mat as f32,
            theme_light: if theme.scheme == ColorScheme::Light {
                1.0
            } else {
                0.0
            },
            accent_rgb: rgb4(theme.palette.primary),
            gold_rgb: rgb4(theme.palette.warning),
            bg_rgb: rgb4(theme.palette.canvas),
        };
        dl.push_custom(pass_id, vp_rect, bytemuck::bytes_of(&payload));
    }
    dl.pop_clip();

    // Inner tactical border around the 3D render target
    dl.rect_bordered(
        vp_rect,
        CornerRadii::ZERO,
        Color::TRANSPARENT,
        1.0,
        theme.palette.primary.with_alpha(0.45),
    );

    // Z-ordered Space-JARVIS HUD composited ON TOP of the custom 3D WGSL Raymarcher!
    let rm_badge = if vp_rect.w < 420.0 {
        "WGSL // PBR RAYMARCHER"
    } else {
        "CUSTOMDRAWPASS // 48-STEP PBR RAYMARCHER"
    };
    draw_hud_badge(
        dl,
        text,
        atlas,
        icons,
        theme,
        Point::new(vp_rect.x + 10.0, vp_rect.y + 10.0),
        rm_badge,
        theme.palette.warning,
        None,
    );

    // Corner 360° FX Mode 9 Progress Ring showing surface gloss live!
    let ring_sz = if compact_hero { 44.0 } else { 52.0 };
    let ring_r = Rect::new(
        vp_rect.right() - ring_sz - 12.0,
        vp_rect.y + 10.0,
        ring_sz,
        ring_sz,
    );
    dl.rect_rounded(
        ring_r.inset(-4.0),
        CornerRadii::all(ring_sz * 0.5 + 4.0),
        theme.palette.canvas.with_alpha(0.82),
    );
    let rcfg = ProgressRingConfig::default()
        .with_thickness(4.5)
        .with_handle_radius(3.5)
        .with_accent(theme.palette.warning);
    draw_progress_ring_with_config(dl, theme, ring_r, 1.0 - app.rm_roughness, &rcfg);
    let gloss_lbl = format!("{:.0}%", (1.0 - app.rm_roughness) * 100.0);
    let gs = mono_style(9.5, 600, theme.palette.ink_strong);
    let (gw, gh) = text.measure(&gloss_lbl, gs, None);
    text.draw(
        dl,
        atlas,
        &gloss_lbl,
        ring_r.center().x - gw * 0.5,
        ring_r.center().y - gh * 0.5,
        None,
        gs,
    );

    // Subtle bottom-left chamfered camera readout inside viewport
    let cam_hud = format!(
        "DRAG TO ORBIT · YAW {:.1}° · PITCH {:.1}° · GLOSS {:.0}%",
        app.rm_yaw.to_degrees() % 360.0,
        app.rm_pitch.to_degrees(),
        (1.0 - app.rm_roughness) * 100.0
    );
    let hud_pill = Rect::new(
        vp_rect.x + 10.0,
        vp_rect.bottom() - 28.0,
        (vp_rect.w - 20.0).min(380.0),
        22.0,
    );
    dl.chamfer_rect(
        hud_pill,
        4.0,
        theme.palette.canvas.with_alpha(0.84),
        1.0,
        theme.palette.primary.with_alpha(0.45),
        ChamferMask::DIAGONAL,
    );
    text.draw(
        dl,
        atlas,
        &cam_hud,
        hud_pill.x + 8.0,
        hud_pill.y + 4.0,
        Some(hud_pill.w - 16.0),
        mono_style(9.5, 600, theme.palette.ink_strong),
    );

    app.hits.push(HitTarget {
        rect: vp_rect,
        id: HitId::RaymarchViewport,
        cursor: if app.dragging_rm {
            CursorKind::Grabbing
        } else {
            CursorKind::Grab
        },
    });

    // Material chamfered plates + Roughness slider dock
    let dock_y = vp_rect.bottom() + 10.0;
    let mats = ["CHROME", "GOLD", "IRIDESCENT", "HUD ARMOR"];
    let mat_w = if mobile {
        (vp_rect.w - 15.0) * 0.25
    } else {
        100.0
    };
    for (i, lbl) in mats.into_iter().enumerate() {
        let r = Rect::new(vp_rect.x + i as f32 * (mat_w + 5.0), dock_y, mat_w, 32.0);
        let sel = app.rm_mat == i;
        draw_app_btn(
            app,
            dl,
            text,
            atlas,
            icons,
            theme,
            r,
            lbl,
            None,
            sel,
            if sel {
                theme.palette.warning
            } else {
                theme.palette.primary_soft
            },
            HitId::RaymarchMat(i),
        );
    }

    let sl_x = if mobile {
        vp_rect.x
    } else {
        vp_rect.x + 4.0 * (mat_w + 5.0) + 14.0
    };
    let sl_y = if mobile { dock_y + 40.0 } else { dock_y + 5.0 };
    let sl_w = if mobile {
        vp_rect.w
    } else {
        (vp_rect.right() - sl_x).max(90.0)
    };
    if sl_w >= 80.0 {
        let lbl = format!("ROUGHNESS {:.2}", app.rm_roughness);
        text.draw(
            dl,
            atlas,
            &lbl,
            sl_x,
            sl_y - 4.0,
            None,
            mono_style(
                9.5,
                600,
                readable_accent(theme, theme.palette.warning, theme.palette.card),
            ),
        );
        let tr = Rect::new(sl_x, sl_y + 10.0, sl_w, 18.0);
        let frac = ((app.rm_roughness - 0.06) / (0.85 - 0.06)).clamp(0.0, 1.0);
        draw_slider(
            dl,
            theme,
            tr,
            frac,
            app.active_slider.map(|(k, _)| k) == Some(SliderDrag::RaymarchRoughness),
            false,
            false,
        );
        app.hits.push(HitTarget {
            rect: tr.inset_xy(-4.0, -6.0),
            id: HitId::RegisterSlot(119),
            cursor: CursorKind::Pointer,
        });
    }
}

// ===========================================================================
// 3. Vellum Flow — Interactive Vortex Fluid Field (WGSL) + ParticlePool
// ===========================================================================
#[allow(clippy::too_many_arguments)]
fn render_fluid_sim(
    app: &mut ShowcaseWebApp,
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    frame: Rect,
    _compact_hero: bool,
) {
    let mobile = frame.w < 540.0;
    let top_h = 46.0;
    draw_app_chassis(dl, theme, frame, top_h);

    let pals = if mobile {
        ["ACTIVE", "ICE", "VIOLET", "AMBER"]
    } else {
        ["ACTIVE MOOD", "JARVIS ICE", "CYBER VIOLET", "SOLAR AMBER"]
    };
    let pw = if mobile { 74.0 } else { 114.0 };
    let mut px = frame.x + 12.0;
    for (i, lbl) in pals.into_iter().enumerate() {
        let r = Rect::new(px, frame.y + 8.0, pw, 30.0);
        let sel = app.fluid_palette == i;
        draw_app_btn(
            app,
            dl,
            text,
            atlas,
            icons,
            theme,
            r,
            lbl,
            None,
            sel,
            if sel {
                theme.palette.warning
            } else {
                theme.palette.primary_soft
            },
            HitId::FluidPalette(i),
        );
        px += pw + 6.0;
    }

    // Main Interactive Vortex Fluid Viewport + ParticlePool overlay!
    let dock_h = if mobile { 84.0 } else { 52.0 };
    let vp_rect = Rect::new(
        frame.x + 10.0,
        frame.y + top_h + 10.0,
        frame.w - 20.0,
        (frame.h - top_h - dock_h - 24.0).max(160.0),
    );
    app.fluid_viewport_rect = vp_rect;

    dl.push_clip(vp_rect);
    if let Some(pass_id) = app.fluid_pass_id {
        let payload = FluidPayload {
            anim_time: app.fluid_anim_time,
            palette_id: app.fluid_palette as f32,
            turbulence: app.fluid_turbulence,
            energy: 1.0,
            primary_rgb: rgb4(theme.palette.primary),
            gold_rgb: rgb4(theme.palette.warning),
            bg_rgb: rgb4(theme.palette.canvas),
            vortices: app.fluid_vortices,
        };
        dl.push_custom(pass_id, vp_rect, bytemuck::bytes_of(&payload));
    }
    draw_particles(dl, &app.fluid_particles, Some(vp_rect));
    dl.pop_clip();

    dl.rect_bordered(
        vp_rect,
        CornerRadii::ZERO,
        Color::TRANSPARENT,
        1.0,
        theme.palette.primary.with_alpha(0.45),
    );

    let active_vortices = app.fluid_vortices.iter().filter(|v| v[2] > 0.02).count();
    draw_hud_badge(
        dl,
        text,
        atlas,
        icons,
        theme,
        Point::new(vp_rect.x + 10.0, vp_rect.y + 10.0),
        &format!(
            "WGSL CURL FLUID // {} VORTICES · {} SPRITES",
            active_vortices,
            app.fluid_particles.len()
        ),
        theme.palette.success,
        None,
    );

    let hint = "SWIRL POINTER OR TOUCH ACROSS CANVAS · CLICK TO BURST PARTICLES";
    let h_pill = Rect::new(
        vp_rect.x + 10.0,
        vp_rect.bottom() - 28.0,
        (vp_rect.w - 20.0).min(430.0),
        22.0,
    );
    dl.chamfer_rect(
        h_pill,
        4.0,
        theme.palette.canvas.with_alpha(0.84),
        1.0,
        theme.palette.primary.with_alpha(0.45),
        ChamferMask::DIAGONAL,
    );
    text.draw(
        dl,
        atlas,
        hint,
        h_pill.x + 8.0,
        h_pill.y + 4.0,
        Some(h_pill.w - 16.0),
        mono_style(9.5, 600, theme.palette.ink_strong),
    );

    app.hits.push(HitTarget {
        rect: vp_rect,
        id: HitId::FluidViewport,
        cursor: CursorKind::Crosshair,
    });

    // Bottom Dock: 3 Chamfered ParticlePool Burst Triggers + Turbulence Slider
    let dock_y = vp_rect.bottom() + 10.0;
    let bursts = ["SPARKLES", "CONFETTI", "RING POP"];
    let bw = if mobile {
        (vp_rect.w - 10.0) / 3.0
    } else {
        100.0
    };
    for (i, lbl) in bursts.into_iter().enumerate() {
        let r = Rect::new(vp_rect.x + i as f32 * (bw + 6.0), dock_y, bw, 32.0);
        draw_app_btn(
            app,
            dl,
            text,
            atlas,
            icons,
            theme,
            r,
            lbl,
            None,
            false,
            theme.palette.warning,
            HitId::FluidBurst(i),
        );
    }

    let sl_x = if mobile {
        vp_rect.x
    } else {
        vp_rect.x + 3.0 * (bw + 6.0) + 14.0
    };
    let sl_y = if mobile { dock_y + 40.0 } else { dock_y + 4.0 };
    let sl_w = if mobile {
        vp_rect.w
    } else {
        (vp_rect.right() - sl_x).max(90.0)
    };
    if sl_w >= 80.0 {
        let lbl = format!("TURBULENCE {:.2}X", app.fluid_turbulence);
        text.draw(
            dl,
            atlas,
            &lbl,
            sl_x,
            sl_y - 4.0,
            None,
            mono_style(
                9.5,
                600,
                readable_accent(theme, theme.palette.warning, theme.palette.card),
            ),
        );
        let tr = Rect::new(sl_x, sl_y + 10.0, sl_w, 18.0);
        let frac = ((app.fluid_turbulence - 0.4) / (2.0 - 0.4)).clamp(0.0, 1.0);
        draw_slider(
            dl,
            theme,
            tr,
            frac,
            app.active_slider.map(|(k, _)| k) == Some(SliderDrag::FluidTurbulence),
            false,
            false,
        );
        app.hits.push(HitTarget {
            rect: tr.inset_xy(-4.0, -6.0),
            id: HitId::RegisterSlot(120),
            cursor: CursorKind::Pointer,
        });
    }
}

// ===========================================================================
// 4. Meridian Desk — Space-JARVIS Tactical Financial Terminal (Mood-Synchronized)
// ===========================================================================
#[allow(clippy::too_many_arguments)]
fn render_tactical_finance(
    app: &mut ShowcaseWebApp,
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    frame: Rect,
    compact_hero: bool,
) {
    let mobile = frame.w < 540.0;
    let top_h = 46.0;
    draw_app_chassis(dl, theme, frame, top_h);

    let pad = 12.0;
    let x = frame.x + pad;
    let w = frame.w - pad * 2.0;

    // Header strip: Brand badge + Live Tick toggle + Timeframe plates
    let b_r = draw_hud_badge(
        dl,
        text,
        atlas,
        icons,
        theme,
        Point::new(x, frame.y + 10.0),
        if mobile {
            "MERIDIAN"
        } else {
            "MERIDIAN // DESK"
        },
        theme.palette.warning,
        None,
    );

    let feed_r = Rect::new(b_r.right() + 8.0, frame.y + 8.0, if mobile { 74.0 } else { 96.0 }, 30.0);
    draw_app_btn(
        app,
        dl,
        text,
        atlas,
        icons,
        theme,
        feed_r,
        if app.finance_live {
            "LIVE TICK"
        } else {
            "0FPS IDLE"
        },
        None,
        app.finance_live,
        if app.finance_live {
            theme.palette.success
        } else {
            theme.palette.primary_soft
        },
        HitId::FinanceLiveToggle,
    );

    let tfs = ["1H", "24H", "7D", "1Y"];
    let tf_w = if mobile { 36.0 } else { 42.0 };
    let tf_start = x + w - (tf_w * 4.0 + 12.0);
    for (i, tf) in tfs.into_iter().enumerate() {
        let r = Rect::new(tf_start + i as f32 * (tf_w + 4.0), frame.y + 8.0, tf_w, 30.0);
        let sel = app.finance_tf == i;
        draw_app_btn(
            app,
            dl,
            text,
            atlas,
            icons,
            theme,
            r,
            tf,
            None,
            sel,
            if sel {
                theme.palette.warning
            } else {
                theme.palette.primary_soft
            },
            HitId::FinanceTimeframe(i),
        );
    }

    let mut y = frame.y + top_h + 10.0;

    // Main Tactical Chart Well: Live Valuation + Interactive OHLC Candlesticks + Buy/Sell!
    let chart_h = if compact_hero {
        (frame.h * 0.44).clamp(152.0, 196.0)
    } else {
        (frame.h * 0.44).clamp(182.0, 224.0)
    };
    let chart_card = Rect::new(x, y, w, chart_h);
    dl.chamfer_rect(
        chart_card,
        9.0,
        theme.palette.well,
        1.0,
        theme.palette.primary.with_alpha(0.38),
        ChamferMask::DIAGONAL,
    );

    let bal_str = format_usd(app.finance_balance);
    text.draw(
        dl,
        atlas,
        &bal_str,
        chart_card.x + 14.0,
        chart_card.y + 10.0,
        None,
        display_hud(if mobile { 20.0 } else { 25.0 }, 700, theme.palette.ink_strong),
    );

    // Executable BUY / SELL chamfered plates right inside chart header!
    let tb_w = if mobile { 72.0 } else { 96.0 };
    let sell_r = Rect::new(chart_card.right() - 12.0 - tb_w, chart_card.y + 12.0, tb_w, 28.0);
    let buy_r = Rect::new(sell_r.x - 6.0 - tb_w, chart_card.y + 12.0, tb_w, 28.0);
    draw_app_btn(
        app,
        dl,
        text,
        atlas,
        icons,
        theme,
        buy_r,
        if mobile { "BUY +25K" } else { "BUY +$25K" },
        None,
        true,
        theme.palette.success,
        HitId::FinanceTrade(true),
    );
    draw_app_btn(
        app,
        dl,
        text,
        atlas,
        icons,
        theme,
        sell_r,
        if mobile { "SELL -25K" } else { "SELL -$25K" },
        None,
        true,
        theme.palette.danger,
        HitId::FinanceTrade(false),
    );

    // OHLC Hover Inspector line
    let ohlc_str = if let Some(idx) = app.finance_hover_candle
        && let Some(&(o, h, l, c)) = app.finance_candles.get(idx)
    {
        let base = 180.0;
        format!(
            "BAR #{}  O:{:.2}  H:{:.2}  L:{:.2}  C:{:.2}",
            idx + 1,
            base + o * 60.0,
            base + h * 60.0,
            base + l * 60.0,
            base + c * 60.0
        )
    } else {
        let pcts = ["+1.42% (1H)", "+3.84% (24H)", "+8.19% (7D)", "+42.6% (1Y)"];
        format!("{} · HOVER CHART FOR OHLC", pcts[app.finance_tf.min(3)])
    };
    text.draw(
        dl,
        atlas,
        &ohlc_str,
        chart_card.x + 14.0,
        chart_card.y + if mobile { 36.0 } else { 42.0 },
        Some(chart_card.w - 28.0),
        mono_style(
            10.2,
            600,
            readable_accent(theme, theme.palette.success, theme.palette.well),
        ),
    );

    // Interactive Candlestick Plot Area
    let plot = Rect::new(
        chart_card.x + 14.0,
        chart_card.y + 60.0,
        chart_card.w - 28.0,
        chart_card.h - 70.0,
    );
    app.finance_plot_rect = plot;
    for g in 0..=3 {
        let gy = plot.y + plot.h * (g as f32 / 3.0);
        dl.rect(
            Rect::new(plot.x, gy, plot.w, 1.0),
            theme.palette.primary.with_alpha(0.16),
        );
    }

    let n_bars = if mobile { 18usize } else { app.finance_candles.len() };
    let start_i = app.finance_candles.len().saturating_sub(n_bars);
    let step = plot.w / n_bars.max(1) as f32;
    for (vis_i, &(open, hi, lo, close)) in app.finance_candles[start_i..].iter().enumerate() {
        let real_i = start_i + vis_i;
        let hovered = app.finance_hover_candle == Some(real_i);
        let up = close >= open;
        let col = if up {
            theme.palette.success
        } else {
            theme.palette.danger
        };
        let bx = plot.x + vis_i as f32 * step + step * 0.5;
        if hovered {
            dl.rect(
                Rect::new(bx - step * 0.5, plot.y, step, plot.h),
                theme.palette.warning.with_alpha(0.16),
            );
        }
        let y_hi = plot.bottom() - hi.min(0.98) * plot.h;
        let y_lo = plot.bottom() - lo * plot.h;
        let y_top = plot.bottom() - open.max(close) * plot.h;
        let y_bot = plot.bottom() - open.min(close) * plot.h;

        dl.rect(
            Rect::new(bx - 0.75, y_hi, 1.5, (y_lo - y_hi).max(2.0)),
            col.with_alpha(0.82),
        );
        let bw = (step * 0.58).clamp(4.0, 12.0);
        dl.rect_rounded(
            Rect::new(bx - bw * 0.5, y_top, bw, (y_bot - y_top).max(3.0)),
            CornerRadii::all(1.5),
            col,
        );
    }

    y = chart_card.bottom() + 10.0;

    // Bottom split: Left Live Settlement Ledger | Right 270° FX Gauge + 360° FX Mode 9 Ring
    let rem_h = (frame.bottom() - y - pad).max(110.0);
    let ledger_w = if mobile { w } else { (w - 10.0) * 0.60 };
    let ledger = Rect::new(x, y, ledger_w, rem_h);
    dl.chamfer_rect(
        ledger,
        8.0,
        theme.palette.pane,
        1.0,
        theme.palette.primary.with_alpha(0.32),
        ChamferMask::DIAGONAL,
    );

    text.draw(
        dl,
        atlas,
        "SETTLEMENT LEDGER // CLICK BUY OR SELL ABOVE",
        ledger.x + 12.0,
        ledger.y + 9.0,
        Some(ledger.w - 24.0),
        TextStyle::sans_bold(
            10.5,
            readable_accent(theme, theme.palette.primary_soft, theme.palette.pane),
        )
        .with_letter_spacing(0.9),
    );

    let row_h = if mobile { 30.0 } else { 27.0 };
    let mut ty = ledger.y + 30.0;
    for (i, (sym, side, amt, lat)) in app.finance_trades.iter().enumerate() {
        if ty + row_h > ledger.bottom() - 4.0 {
            break;
        }
        let rr = Rect::new(ledger.x + 8.0, ty, ledger.w - 16.0, row_h);
        let sel = app.finance_selected_tx == i;
        let row_bg = if sel {
            theme.palette.card.lerp(theme.palette.warning, 0.16)
        } else {
            theme.palette.pane
        };
        if sel {
            dl.chamfer_rect(
                rr,
                4.0,
                row_bg,
                1.0,
                theme.palette.warning.with_alpha(0.62),
                ChamferMask::DIAGONAL,
            );
        } else if i > 0 {
            dl.rect(
                Rect::new(rr.x, rr.y, rr.w, 1.0),
                theme.palette.primary.with_alpha(0.14),
            );
        }
        let raw_side_col = if *side == "BUY" {
            theme.palette.success
        } else if *side == "SELL" {
            theme.palette.danger
        } else {
            theme.palette.warning
        };
        let side_col = readable_accent(theme, raw_side_col, row_bg);
        let text_y = rr.y + (row_h - 14.0) * 0.5;
        text.draw(
            dl,
            atlas,
            sym,
            rr.x + 8.0,
            text_y,
            None,
            mono_style(10.5, 600, theme.palette.ink_strong),
        );
        text.draw(
            dl,
            atlas,
            side,
            rr.x + 88.0,
            text_y,
            None,
            mono_style(10.0, 600, side_col),
        );
        let as_ = mono_style(10.5, 600, theme.palette.ink);
        let (aw, _) = text.measure(amt, as_, None);
        text.draw(
            dl,
            atlas,
            amt,
            rr.right() - (if mobile { 8.0 } else { 58.0 }) - aw,
            text_y,
            None,
            as_,
        );
        if !mobile {
            text.draw(
                dl,
                atlas,
                lat,
                rr.right() - 48.0,
                text_y,
                None,
                mono_style(9.5, 400, readable_muted(theme, row_bg)),
            );
        }
        app.hits.push(HitTarget {
            rect: rr,
            id: HitId::FinanceTxRow(i),
            cursor: CursorKind::Pointer,
        });
        ty += row_h + 2.0;
    }

    if !mobile {
        let g_panel = Rect::new(x + ledger_w + 10.0, y, w - ledger_w - 10.0, rem_h);
        dl.chamfer_rect(
            g_panel,
            8.0,
            theme.palette.pane,
            1.0,
            theme.palette.primary.with_alpha(0.32),
            ChamferMask::DIAGONAL,
        );
        let g_sz = (g_panel.w * 0.44).min(g_panel.h - 24.0).clamp(72.0, 112.0);
        let g_cfg = RadialGaugeConfig {
            thickness: 8.5,
            value_font_size: 16.5,
            subtitle_font_size: 8.5,
            ..RadialGaugeConfig::default()
        };
        let fill_pct = ((app.finance_balance / 3_500_000.0) as f32).clamp(0.12, 0.98);
        let g1 = Rect::new(
            g_panel.x + (g_panel.w * 0.26) - g_sz * 0.5,
            g_panel.center().y - g_sz * 0.5,
            g_sz,
            g_sz,
        );
        draw_radial_gauge_with_config(dl, text, atlas, theme, g1, fill_pct, "270° ALLOC", &g_cfg);

        // Right gauge: FX Mode 9 360° Progress Ring with signature gold handle dot
        let r_sz = g_sz * 0.92;
        let g2 = Rect::new(
            g_panel.x + (g_panel.w * 0.75) - r_sz * 0.5,
            g_panel.center().y - r_sz * 0.5,
            r_sz,
            r_sz,
        );
        let exp_pct = ((app.finance_trades.len() as f32 * 0.11) + 0.22).clamp(0.15, 0.96);
        let ring_cfg = ProgressRingConfig::default()
            .with_thickness(8.0)
            .with_handle_radius(5.0)
            .with_accent(theme.palette.warning);
        draw_progress_ring_with_config(dl, theme, g2, exp_pct, &ring_cfg);
        let v_txt = format!("{:.0}%", exp_pct * 100.0);
        let vs = display_hud(16.0, 700, theme.palette.ink_strong);
        let (vw, vh) = text.measure(&v_txt, vs, None);
        text.draw(
            dl,
            atlas,
            &v_txt,
            g2.center().x - vw * 0.5,
            g2.center().y - vh * 0.5 - 5.0,
            None,
            vs,
        );
        let sub_t = "360° MARGIN";
        let ss = mono_style(8.0, 600, readable_muted(theme, theme.palette.pane));
        let (sw, _) = text.measure(sub_t, ss, None);
        text.draw(
            dl,
            atlas,
            sub_t,
            g2.center().x - sw * 0.5,
            g2.center().y + 9.0,
            None,
            ss,
        );
    }
}

fn format_usd(v: f64) -> String {
    let whole = v.floor() as i64;
    let cents = ((v - whole as f64) * 100.0).round() as i64;
    let s = whole.to_string();
    let mut with_commas = String::with_capacity(s.len() + 3);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            with_commas.push(',');
        }
        with_commas.push(ch);
    }
    let rev: String = with_commas.chars().rev().collect();
    format!("${rev}.{cents:02}")
}

// ===========================================================================
// 5. Prism Graph — Tactical Blueprint Node Graph CAD + Live Shader Output!
// ===========================================================================
#[allow(clippy::too_many_arguments)]
fn render_node_graph_cad(
    app: &mut ShowcaseWebApp,
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    frame: Rect,
    compact_hero: bool,
) {
    let mobile = frame.w < 540.0;
    let top_h = 40.0;
    draw_app_chassis(dl, theme, frame, top_h);

    let cad_hdr = if mobile {
        "PRISM GRAPH CAD // DRAG NODES OR TOGGLE BYPASS"
    } else {
        "PRISM GRAPH CAD // DRAG NODES, TOGGLE BYPASS, OR CYCLE PARAMS -> LIVE OUTPUT"
    };
    text.draw(
        dl,
        atlas,
        cad_hdr,
        frame.x + 14.0,
        frame.y + 12.0,
        Some(frame.w - 28.0),
        mono_style(
            10.2,
            600,
            readable_accent(theme, theme.palette.primary_soft, theme.palette.pane),
        ),
    );

    let canvas = Rect::new(
        frame.x + 10.0,
        frame.y + top_h + 10.0,
        frame.w - 20.0,
        frame.h - top_h - (if compact_hero { 58.0 } else { 68.0 }),
    );
    app.cad_canvas_rect = canvas;

    dl.chamfer_rect(
        canvas,
        8.0,
        theme.palette.well,
        1.0,
        theme.palette.primary.with_alpha(0.32),
        ChamferMask::DIAGONAL,
    );

    dl.push_clip(canvas);
    // Tactical dot-matrix grid driven by active mood primary
    let grid_step = 24.0;
    let mut gx = canvas.x + 12.0;
    while gx < canvas.right() {
        let mut gy = canvas.y + 12.0;
        while gy < canvas.bottom() {
            dl.rect(
                Rect::new(gx, gy, 2.0, 2.0),
                theme.palette.primary.with_alpha(0.24),
            );
            gy += grid_step;
        }
        gx += grid_step;
    }

    let nw = if frame.w < 460.0 {
        104.0
    } else if mobile {
        118.0
    } else if compact_hero {
        130.0
    } else {
        162.0
    };
    let nh = if mobile { 78.0 } else { 88.0 };

    let mut rects = [Rect::ZERO; 4];
    for (i, slot) in rects.iter_mut().enumerate() {
        let nx = canvas.x + app.cad_nodes[i].x.clamp(0.01, 0.98) * (canvas.w - nw).max(20.0);
        let ny = canvas.y + app.cad_nodes[i].y.clamp(0.02, 0.98) * (canvas.h - nh).max(20.0);
        *slot = Rect::new(nx, ny, nw, nh);
    }

    // Theme-harmonized node accents (follow every Space-JARVIS mood live!)
    let node_accents = [
        theme.palette.primary_soft,
        theme.palette.info,
        theme.palette.success,
        theme.palette.warning,
    ];

    // Smooth stepped orthogonal wires with animated glowing gold/white pulses!
    let t = app.elapsed_secs as f32;
    let links = [
        (0usize, 2usize, node_accents[0]),
        (1, 2, node_accents[1]),
        (2, 3, node_accents[3]),
    ];
    for (li, (src, dst, col)) in links.into_iter().enumerate() {
        let active = !app.cad_nodes[src].bypassed && !app.cad_nodes[dst].bypassed;
        let wire_col = if active {
            col
        } else {
            theme.palette.ink_muted.with_alpha(0.35)
        };
        let ax = rects[src].right();
        let ay = rects[src].center().y;
        let bx = rects[dst].x;
        let by = rects[dst].center().y;
        let mid_x = (ax + bx) * 0.5;
        let h1_x = ax.min(mid_x);
        dl.rect(
            Rect::new(h1_x, ay - 1.25, (mid_x - ax).abs().max(2.0), 2.5),
            wire_col,
        );
        let v_y = ay.min(by);
        dl.rect(
            Rect::new(mid_x - 1.25, v_y, 2.5, (by - ay).abs().max(2.5)),
            wire_col,
        );
        let h2_x = mid_x.min(bx);
        dl.rect(
            Rect::new(h2_x, by - 1.25, (bx - mid_x).abs().max(2.0), 2.5),
            wire_col,
        );

        if active && !app.reduced_motion {
            let speed = match app.cad_nodes[0].param_idx {
                0 => 0.45,
                2 => 1.35,
                _ => 0.85,
            };
            let p = (t * speed + li as f32 * 0.33) % 1.0;
            let (px, py) = if p < 0.35 {
                let u = p / 0.35;
                (ax + (mid_x - ax) * u, ay)
            } else if p < 0.65 {
                let u = (p - 0.35) / 0.30;
                (mid_x, ay + (by - ay) * u)
            } else {
                let u = (p - 0.65) / 0.35;
                (mid_x + (bx - mid_x) * u, by)
            };
            dl.sparkle_diamond(px, py, 6.0, theme.palette.warning, 0.96);
        }
    }

    // Render chamfered draggable shader nodes
    for (i, &r) in rects.iter().enumerate() {
        let node = &app.cad_nodes[i];
        let acc = node_accents[i];
        let sel = app.cad_selected == i;
        let border_col = if sel {
            theme.palette.warning
        } else if node.bypassed {
            theme.palette.ink_muted.with_alpha(0.45)
        } else {
            acc.with_alpha(0.75)
        };
        dl.chamfer_rect(
            r,
            7.0,
            theme.palette.card.with_alpha(0.95),
            if sel { 1.6 } else { 1.0 },
            border_col,
            ChamferMask::DIAGONAL,
        );
        dl.rect(
            Rect::new(r.x + 1.0, r.y + 1.0, r.w - 2.0, 21.0),
            acc.with_alpha(if node.bypassed { 0.12 } else { 0.24 }),
        );
        text.draw(
            dl,
            atlas,
            node.title,
            r.x + 8.0,
            r.y + 4.0,
            Some(r.w - 32.0),
            mono_style(10.0, 600, theme.palette.ink_strong),
        );

        if i == 3 {
            // LIVE MINIATURE GPU OUTPUT driven by nodes 0..2 + active Space-JARVIS mood!
            let prev_r = Rect::new(r.x + 8.0, r.y + 26.0, r.w - 16.0, r.h - 33.0);
            let osc_on = !app.cad_nodes[0].bypassed;
            let mask_on = !app.cad_nodes[1].bypassed;
            let blend_on = !app.cad_nodes[2].bypassed;
            let rad = if !mask_on {
                CornerRadii::ZERO
            } else {
                match app.cad_nodes[1].param_idx {
                    1 => CornerRadii::new(14.0, 3.0, 14.0, 3.0),
                    2 => CornerRadii::ZERO,
                    _ => CornerRadii::new(8.0, 8.0, 3.0, 3.0),
                }
            };
            let pulse = if osc_on && !app.reduced_motion {
                let mult = [1.0, 2.2, 4.2][app.cad_nodes[0].param_idx % 3];
                0.5 + 0.5 * (t * mult).sin()
            } else {
                0.5
            };
            let (c_top, c_bot) = if !blend_on {
                (theme.palette.elevated, theme.palette.well)
            } else {
                match app.cad_nodes[2].param_idx {
                    1 => (
                        theme.palette.warning.lerp(theme.palette.primary, pulse),
                        theme.palette.well,
                    ),
                    2 => (theme.palette.ink_strong, theme.palette.card),
                    _ => (
                        theme.palette.primary.lerp(theme.palette.warning, pulse * 0.65),
                        theme.palette.pane,
                    ),
                }
            };
            if node.bypassed {
                dl.rect_rounded(prev_r, CornerRadii::all(3.0), theme.palette.well);
            } else {
                dl.rect_shadow(
                    prev_r,
                    rad,
                    c_top,
                    c_bot,
                    Color::TRANSPARENT,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.18,
                    0.0,
                    1.0,
                    theme.palette.warning.with_alpha(0.55),
                    false,
                );
                if osc_on {
                    dl.sparkle_diamond(
                        prev_r.x + prev_r.w * (0.2 + 0.6 * pulse),
                        prev_r.center().y,
                        8.0,
                        theme.palette.ink_strong,
                        0.92,
                    );
                }
            }
        } else {
            let sub_s = TextStyle::sans(10.0, readable_muted(theme, theme.palette.card));
            let sub_txt = text.truncate_to_width(node.subtitle, sub_s, r.w - 14.0, "…");
            text.draw(dl, atlas, &sub_txt, r.x + 7.0, r.y + 27.0, None, sub_s);

            let val_s = mono_style(9.8, 600, readable_accent(theme, acc, theme.palette.card));
            let val_full = format!("{}: {}", node.param_label, node.current_val());
            let val_txt = text.truncate_to_width(&val_full, val_s, r.w - 14.0, "…");
            text.draw(dl, atlas, &val_txt, r.x + 7.0, r.y + 49.0, None, val_s);
        }

        if i > 0 {
            dl.round_rect(Rect::new(r.x - 4.0, r.center().y - 4.0, 8.0, 8.0), 4.0, acc);
        }
        if i < 3 {
            dl.round_rect(
                Rect::new(r.right() - 4.0, r.center().y - 4.0, 8.0, 8.0),
                4.0,
                acc,
            );
        }

        let byp_r = Rect::new(r.right() - 24.0, r.y + 2.0, 22.0, 18.0);
        dl.chamfer_rect(
            byp_r,
            3.0,
            if node.bypassed {
                theme.palette.well
            } else {
                acc
            },
            1.0,
            acc.with_alpha(0.65),
            ChamferMask::DIAGONAL,
        );
        app.hits.push(HitTarget {
            rect: r,
            id: HitId::CadNodeDrag(i),
            cursor: CursorKind::Grab,
        });
        app.hits.push(HitTarget {
            rect: byp_r,
            id: HitId::CadNodeBypass(i),
            cursor: CursorKind::Pointer,
        });
    }
    dl.pop_clip();

    // Bottom Inspector Status Bar + Interactive Cycle Param plate
    let bar_y = canvas.bottom() + 8.0;
    let bar_h = (frame.bottom() - bar_y - 8.0).max(28.0);
    let cyc_w = if mobile { 104.0 } else { 142.0 };
    let bar_r = Rect::new(frame.x + 10.0, bar_y, frame.w - 26.0 - cyc_w, bar_h);
    dl.chamfer_rect(
        bar_r,
        5.0,
        theme.palette.pane,
        1.0,
        theme.palette.primary.with_alpha(0.32),
        ChamferMask::DIAGONAL,
    );
    let sel_i = app.cad_selected.min(3);
    let sel_n = &app.cad_nodes[sel_i];
    let sel_acc = node_accents[sel_i];
    let status = format!(
        "[{}] {}={} · ({:.2},{:.2}) · {}",
        sel_n.title,
        sel_n.param_label,
        sel_n.current_val(),
        sel_n.x,
        sel_n.y,
        if sel_n.bypassed { "BYPASSED" } else { "LIVE" }
    );
    text.draw(
        dl,
        atlas,
        &status,
        bar_r.x + 10.0,
        bar_r.y + (bar_r.h - 14.0) * 0.5,
        Some(bar_r.w - 18.0),
        mono_style(
            10.0,
            600,
            readable_accent(theme, sel_acc, theme.palette.pane),
        ),
    );

    let cyc_r = Rect::new(bar_r.right() + 6.0, bar_y, cyc_w, bar_h);
    let clbl = format!("CYCLE {}", sel_n.param_label.to_uppercase());
    draw_app_btn(
        app,
        dl,
        text,
        atlas,
        icons,
        theme,
        cyc_r,
        &clbl,
        None,
        true,
        theme.palette.warning,
        HitId::CadParamCycle(sel_i),
    );
}

// ===========================================================================
// 6. Vellum Track — Tactical Code Workspace + HoverPillTracker + HUD Notes
// ===========================================================================
#[allow(clippy::too_many_arguments)]
fn render_code_workspace(
    app: &mut ShowcaseWebApp,
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    frame: Rect,
    compact_hero: bool,
) {
    let mobile = frame.w < 540.0;
    let top_h = 46.0;
    draw_app_chassis(dl, theme, frame, top_h);

    let filters = if mobile {
        ["ALL (5)", "OPEN", "ACTIVE", "SHIPPED"]
    } else {
        ["ALL (5)", "OPEN", "IN PROGRESS", "SHIPPED"]
    };
    let mut fx = frame.x + 12.0;
    let f_gap = 6.0;
    let fw = if mobile {
        ((frame.w - 24.0 - f_gap * 3.0) / 4.0).max(62.0)
    } else {
        100.0
    };
    for (i, fl) in filters.into_iter().enumerate() {
        let r = Rect::new(fx, frame.y + 8.0, fw, 30.0);
        let sel = app.ide_filter == i;
        draw_app_btn(
            app,
            dl,
            text,
            atlas,
            icons,
            theme,
            r,
            fl,
            None,
            sel,
            if sel {
                theme.palette.warning
            } else {
                theme.palette.primary_soft
            },
            HitId::IdeFilter(i),
        );
        fx += fw + f_gap;
    }

    let issues: [(&str, &str, &str, usize, Color); 5] = [
        (
            "VEL-104",
            "Zero-alloc SpatialBatcher flat-scratch arenas",
            "SHIPPED",
            3,
            theme.palette.success,
        ),
        (
            "VEL-112",
            "FX Mode 12-15 Space-JARVIS HUD SDF & radar",
            "SHIPPED",
            3,
            theme.palette.success,
        ),
        (
            "VEL-128",
            "Tactile spring choreography & ParticlePool",
            "SHIPPED",
            3,
            theme.palette.success,
        ),
        (
            "VEL-135",
            "Multi-window fullscreen / always-on-top / focus",
            "IN PROGRESS",
            2,
            theme.palette.info,
        ),
        (
            "VEL-141",
            "Android JNI RegisterNatives IME bridge",
            "OPEN",
            1,
            theme.palette.warning,
        ),
    ];

    let body_y = frame.y + top_h + 10.0;
    let body_h = frame.bottom() - body_y - 10.0;
    let split = !mobile && !compact_hero;
    let list_w = if split {
        (frame.w - 30.0) * 0.54
    } else {
        frame.w - 24.0
    };

    // Collect visible rows and drive Vellum's real `HoverPillTracker` gliding spring highlight!
    let mut visible_rows = Vec::new();
    let mut iy = body_y;
    for (i, item) in issues.into_iter().enumerate() {
        if app.ide_filter != 0 && app.ide_filter != item.3 {
            continue;
        }
        if iy + 40.0 > frame.bottom() - (if split { 10.0 } else { 114.0 }) {
            break;
        }
        visible_rows.push((i, item, Rect::new(frame.x + 12.0, iy, list_w, 42.0)));
        iy += 48.0;
    }

    let hovered_row_rect = visible_rows
        .iter()
        .find(|(i, _, _)| app.hovered_hit == Some(HitId::IdeIssueRow(*i)))
        .map(|(_, _, r)| *r);
    let reduced = app.reduced_motion || app.motion_intensity.is_reduced();
    app.ide_hover_pill.set_target_row(hovered_row_rect, reduced);
    if let Some((pill_r, a)) = app.ide_hover_pill.rect_and_alpha(frame.x + 12.0, list_w) {
        dl.chamfer_rect(
            pill_r,
            6.0,
            theme.palette.primary.with_alpha(0.18 * a),
            0.0,
            Color::TRANSPARENT,
            ChamferMask::DIAGONAL,
        );
    }

    for (i, (id, title, status, _, col), row) in visible_rows {
        let sel = app.ide_selected == i;
        let row_bg = if sel {
            theme.palette.elevated.with_alpha(0.95)
        } else {
            theme.palette.pane.with_alpha(0.82)
        };
        dl.chamfer_rect(
            row,
            6.0,
            row_bg,
            1.0,
            if sel {
                theme.palette.warning
            } else {
                theme.palette.primary.with_alpha(0.24)
            },
            ChamferMask::DIAGONAL,
        );
        if sel {
            dl.rect(
                Rect::new(row.x, row.y + 7.0, 2.5, row.h - 14.0),
                theme.palette.warning,
            );
        }
        dl.round_rect(Rect::new(row.x + 10.0, row.center().y - 4.0, 8.0, 8.0), 4.0, col);
        text.draw(
            dl,
            atlas,
            id,
            row.x + 26.0,
            row.y + 13.0,
            None,
            mono_style(10.5, 600, readable_muted(theme, row_bg)),
        );
        let title_s = TextStyle::sans_medium(12.2, theme.palette.ink_strong);
        let max_tw = (row.w - 186.0).max(60.0);
        let trunc = text.truncate_to_width(title, title_s, max_tw, "…");
        text.draw(dl, atlas, &trunc, row.x + 88.0, row.y + 12.0, None, title_s);

        let st_s = mono_style(9.8, 600, readable_accent(theme, col, row_bg));
        let (sw, _) = text.measure(status, st_s, None);
        text.draw(dl, atlas, status, row.right() - 12.0 - sw, row.y + 13.0, None, st_s);

        app.hits.push(HitTarget {
            rect: row,
            id: HitId::IdeIssueRow(i),
            cursor: CursorKind::Pointer,
        });
    }

    // Detail & Real Live Comment Feed + Composer (fully Space-JARVIS themed!)
    let detail_r = if split {
        Rect::new(
            frame.x + 18.0 + list_w,
            body_y,
            frame.w - list_w - 30.0,
            body_h,
        )
    } else {
        Rect::new(frame.x + 12.0, frame.bottom() - 104.0, frame.w - 24.0, 94.0)
    };
    dl.chamfer_rect(
        detail_r,
        8.0,
        theme.palette.pane.with_alpha(0.92),
        1.0,
        theme.palette.primary.with_alpha(0.32),
        ChamferMask::DIAGONAL,
    );

    let sel_idx = app.ide_selected.min(4);
    let (id, title, status, _, col) = issues[sel_idx];
    let notes = &app.ide_notes[sel_idx];
    if split {
        let dx = detail_r.x + 14.0;
        let dw = detail_r.w - 28.0;
        text.draw(
            dl,
            atlas,
            &format!("{id} // {status} · {} NOTES", notes.len()),
            dx,
            detail_r.y + 14.0,
            None,
            mono_style(10.5, 600, readable_accent(theme, col, theme.palette.pane)),
        );
        let h_st = TextStyle::sans_bold(15.0, theme.palette.ink_strong);
        let (_, th) = text.measure_wrapped(title, h_st, dw);
        text.draw_wrapped(dl, atlas, title, dx, detail_r.y + 34.0, dw, h_st);

        // Live comment cards inside a scrollable Space-JARVIS HUD feed!
        let feed_top = detail_r.y + 42.0 + th + 6.0;
        let feed_bot = detail_r.bottom() - 56.0;
        let feed_r = Rect::new(dx, feed_top, dw, (feed_bot - feed_top).max(40.0));
        let card_w = (dw - 14.0).max(80.0);
        let ns = TextStyle::sans(12.0, theme.palette.ink);
        let mut heights = Vec::with_capacity(notes.len());
        let mut total_feed_h = 4.0_f32;
        for note in notes.iter().rev() {
            let (_, nh) = text.measure_wrapped(note, ns, card_w - 20.0);
            let ch = nh + 18.0;
            heights.push(ch);
            total_feed_h += ch + 6.0;
        }
        let feed_cfg = hud_card_scroll_config();
        let feed_lay =
            ScrollArea::layout(feed_r, total_feed_h, &feed_cfg, &mut app.ide_notes_scroll);
        let feed_scroll_y = app.ide_notes_scroll.offset().max(0.0);

        dl.push_clip(feed_r);
        let mut ny = feed_top - feed_scroll_y;
        for (ni, (note, &card_h)) in notes.iter().rev().zip(heights.iter()).enumerate() {
            if ny + card_h >= feed_r.y && ny <= feed_r.bottom() {
                dl.chamfer_rect(
                    Rect::new(dx, ny, card_w, card_h),
                    5.0,
                    if ni == 0 {
                        theme.palette.card.lerp(theme.palette.primary, 0.14)
                    } else {
                        theme.palette.well
                    },
                    1.0,
                    if ni == 0 {
                        theme.palette.warning.with_alpha(0.55)
                    } else {
                        theme.palette.primary.with_alpha(0.24)
                    },
                    ChamferMask::DIAGONAL,
                );
                text.draw_wrapped(dl, atlas, note, dx + 10.0, ny + 8.0, card_w - 20.0, ns);
            }
            ny += card_h + 6.0;
        }
        dl.pop_clip();
        if feed_lay.scrollable {
            app.ide_notes_scroll_layout = Some(feed_lay);
            draw_hud_scrollbar(dl, theme, &feed_lay, &app.ide_notes_scroll);
        }
    } else {
        let latest = notes.last().map(|s| s.as_str()).unwrap_or("No notes yet");
        let hdr = format!("{id} ({} notes): {latest}", notes.len());
        let hs = mono_style(10.0, 600, readable_accent(theme, col, theme.palette.pane));
        let trunc = text.truncate_to_width(&hdr, hs, detail_r.w - 24.0, "…");
        text.draw(dl, atlas, &trunc, detail_r.x + 12.0, detail_r.y + 10.0, None, hs);
    }

    let inp_y = detail_r.bottom() - 48.0;
    let post_w = 74.0;
    let inp_r = Rect::new(
        detail_r.x + 10.0,
        inp_y,
        (detail_r.w - post_w - 26.0).max(100.0),
        36.0,
    );
    app.ide_comment_rect = inp_r;
    let opts = TextInputDrawOptions::default();
    app.ide_comment_hit = draw_text_input(dl, text, atlas, theme, inp_r, &mut app.ide_comment, &opts);
    app.hits.push(HitTarget {
        rect: inp_r,
        id: HitId::IdeCommentInput,
        cursor: CursorKind::Text,
    });

    let post_r = Rect::new(inp_r.right() + 6.0, inp_y, post_w, 36.0);
    draw_app_btn(
        app,
        dl,
        text,
        atlas,
        icons,
        theme,
        post_r,
        "POST",
        None,
        true,
        theme.palette.warning,
        HitId::IdePostComment,
    );
}
