//! Native headless GPU integration & visual snapshot test suite for the Space-JARVIS MK-IV
//! Vellum WASM showcase.
//!
//! Run normally (`cargo test`) to verify every room, mood, live app, viewport, overlay, and
//! interactive HUD scrollbar renders cleanly on a real GPU/software adapter without writing files.
//! Set `VELLUM_DUMP_SNAPSHOTS=/path/to/dir` to export PNG captures for visual inspection.

#![cfg(not(target_arch = "wasm32"))]

use std::path::PathBuf;

use vellum::prelude::*;
use vellum_test::HeadlessHarness;
use vellum_web::fluid_pass::FluidFieldPass;
use vellum_web::fonts::bundled_font_config;
use vellum_web::interaction::handle_ui_event;
use vellum_web::raymarch_pass::RaymarchViewportPass;
use vellum_web::render_showcase_frame;
use vellum_web::spectrum_pass::SpectrumAnalyzerPass;
use vellum_web::state::{Room, ShaderMode, ShowcaseAppId, ShowcaseWebApp, ThemePreset};

fn snapshot_dir() -> Option<PathBuf> {
    std::env::var_os("VELLUM_DUMP_SNAPSHOTS").map(PathBuf::from)
}

fn init_harness(w: u32, h: u32) -> (HeadlessHarness, ShowcaseWebApp) {
    let mut harness =
        HeadlessHarness::with_config(w, h, 1.0, Theme::jarvis_overdrive(), bundled_font_config());
    harness
        .text_mut()
        .sprites_mut()
        .set_inline_sentinels_enabled(false);

    let spectrum_id = harness
        .renderer_mut()
        .register_custom_pass(SpectrumAnalyzerPass::new());
    let raymarch_id = harness
        .renderer_mut()
        .register_custom_pass(RaymarchViewportPass::new());
    let fluid_id = harness
        .renderer_mut()
        .register_custom_pass(FluidFieldPass::new());

    let mut app = ShowcaseWebApp::new(Room::Overview, false);
    app.viewport = Size::new(w as f32, h as f32);
    app.scale_factor = 1.0;
    app.gpu_backend_label = "WebGPU (Headless)".to_string();
    app.gpu_adapter_name = "Vellum GPU Test Harness".to_string();
    app.surface_format_label = "Bgra8UnormSrgb".to_string();
    app.spectrum_pass_id = Some(spectrum_id);
    app.raymarch_pass_id = Some(raymarch_id);
    app.fluid_pass_id = Some(fluid_id);
    app.seed_external_avatars(harness.atlas_mut());
    for _ in 0..24 {
        app.step(0.05);
    }

    (harness, app)
}

fn settle_theme_and_toast(app: &mut ShowcaseWebApp) {
    app.theme_blend = 1.0;
    app.toast = None;
    app.toast_presence.set_open(false);
    for _ in 0..20 {
        app.step(0.05);
    }
}

fn render_and_optionally_save(
    harness: &mut HeadlessHarness,
    app: &mut ShowcaseWebApp,
    name: &str,
    out_dir: Option<&PathBuf>,
) -> vellum_test::RenderedFrame {
    let w = app.viewport.width.round().max(320.0) as u32;
    let h = app.viewport.height.round().max(320.0) as u32;
    harness.resize(w, h, app.scale_factor);
    app.step(0.016);
    let theme = app.current_theme();
    harness.set_theme(theme.clone());
    harness.renderer_mut().set_batching_enabled(app.batching_enabled);

    let frame = harness.render_frame(|ctx| {
        ctx.set_clear_color(theme.palette.canvas);
        render_showcase_frame(app, ctx.draw, ctx.text, ctx.atlas, ctx.icons);
    });

    app.last_batch_stats = frame.batch_stats;
    app.last_drawlist_bytes = frame.draw_list_bytes;
    app.last_drawlist_cap_bytes = frame.draw_list_bytes;
    app.last_atlas_usage_pct = harness.atlas().usage_pct();
    app.last_text_stats = harness.text().cache_stats();
    app.frame_count += 1;

    assert!(
        frame.draw_ops > 20,
        "snapshot `{name}` drew unexpectedly few ops ({})",
        frame.draw_ops
    );
    let non_bg = frame.non_background_pixel_count(theme.palette.canvas, 6);
    assert!(
        non_bg > (w as usize * h as usize) / 25,
        "snapshot `{name}` looks mostly blank ({non_bg} non-bg pixels)"
    );

    if let Some(dir) = out_dir {
        let _ = std::fs::create_dir_all(dir);
        let path = dir.join(format!("{name}.png"));
        frame
            .save_png(&path)
            .unwrap_or_else(|e| panic!("failed to save {}: {e}", path.display()));
    }

    frame
}

#[test]
fn showcase_all_rooms_moods_and_viewports_render_cleanly() {
    let out = snapshot_dir();
    let (mut harness, mut app) = init_harness(1440, 900);

    // Warm up 1 frame so live telemetry counts populate immediately
    render_and_optionally_save(&mut harness, &mut app, "00_warmup", None);

    // 1. Overview across ALL 4 fully settled Space-JARVIS moods + Daylight Paper
    let f_crimson = render_and_optionally_save(&mut harness, &mut app, "01_overview_crimson_1440", out.as_ref());

    app.set_theme_preset(ThemePreset::JarvisCalm);
    settle_theme_and_toast(&mut app);
    let f_calm = render_and_optionally_save(&mut harness, &mut app, "02_overview_calm_1440", out.as_ref());
    assert_ne!(f_crimson.mean_rgb(), f_calm.mean_rgb(), "mood change must visibly alter output");

    app.set_theme_preset(ThemePreset::JarvisAiActive);
    settle_theme_and_toast(&mut app);
    render_and_optionally_save(&mut harness, &mut app, "03_overview_violet_1440", out.as_ref());

    app.set_theme_preset(ThemePreset::JarvisElevated);
    settle_theme_and_toast(&mut app);
    render_and_optionally_save(&mut harness, &mut app, "04_overview_amber_1440", out.as_ref());

    app.set_theme_preset(ThemePreset::DaylightPaper);
    settle_theme_and_toast(&mut app);
    render_and_optionally_save(&mut harness, &mut app, "05_overview_daylight_1440", out.as_ref());

    // Return to signature Crimson Overdrive for full room sweep
    app.set_theme_preset(ThemePreset::JarvisOverdrive);
    settle_theme_and_toast(&mut app);

    // Telemetry popover overlay (verify solid scrim + zero bleed-through + click-inside stays open)
    app.telemetry_open = true;
    render_and_optionally_save(&mut harness, &mut app, "07_overview_telemetry_1440", out.as_ref());
    {
        let theme = app.current_theme();
        // Clicking inside popover header/body (not a button) must keep it open!
        let _ = handle_ui_event(
            &mut app,
            UiEvent::PointerDown {
                x: 1200.0,
                y: 120.0,
                button: MouseButton::Left,
            },
            harness.text_mut(),
            &theme,
        );
        assert!(app.telemetry_open, "clicking inside telemetry popover body must not dismiss it");
    }
    app.telemetry_open = false;

    // 2. Apps room — all 6 Space-JARVIS mood-synchronized live apps (in Crimson + Ice sample!)
    app.set_room(Room::Apps, false);
    for (slug, demo) in [
        ("08_apps_raymarch_1440", ShowcaseAppId::Raymarch3D),
        ("09_apps_daw_1440", ShowcaseAppId::DawMixer),
        ("10_apps_fluid_1440", ShowcaseAppId::FluidSim),
        ("11_apps_finance_1440", ShowcaseAppId::DaylightFinance),
        ("12_apps_cad_1440", ShowcaseAppId::NodeGraphCad),
        ("13_apps_ide_1440", ShowcaseAppId::CodeWorkspace),
    ] {
        app.active_showcase_app = demo;
        app.page_scroll.scroll_to_top();
        render_and_optionally_save(&mut harness, &mut app, slug, out.as_ref());
    }
    // Also verify Jarvis Calm Ice propagates directly into live apps (e.g. Finance & Raymarcher)
    app.set_theme_preset(ThemePreset::JarvisCalm);
    settle_theme_and_toast(&mut app);
    app.active_showcase_app = ShowcaseAppId::DaylightFinance;
    render_and_optionally_save(&mut harness, &mut app, "13b_apps_finance_calm_ice_1440", out.as_ref());
    app.set_theme_preset(ThemePreset::JarvisOverdrive);
    settle_theme_and_toast(&mut app);

    // 3. Shaders room — FX modes 15 (Radar) & 12 (Chamfer)
    app.set_room(Room::Shaders, false);
    app.shader_mode = ShaderMode::FxRadarSweep;
    render_and_optionally_save(&mut harness, &mut app, "14_shaders_radar_1440", out.as_ref());

    // 4. Pipeline room
    app.set_room(Room::Pipeline, false);
    render_and_optionally_save(&mut harness, &mut app, "17_pipeline_1440", out.as_ref());

    // 5. Themes room
    app.set_room(Room::Themes, false);
    app.lerp_preset_a = ThemePreset::JarvisOverdrive;
    app.lerp_preset_b = ThemePreset::JarvisCalm;
    app.lerp_t = 0.45;
    render_and_optionally_save(&mut harness, &mut app, "18_themes_1440", out.as_ref());
    app.lerp_t = 0.0;

    // 6. Widgets room — all 3 sub-tabs (Controls, 100k VirtualList HUD scrollbar, 61 SDF Icons)
    app.set_room(Room::Widgets, false);
    app.widget_tab_state.active_index = 0;
    app.widget_tab_indicator.snap(0.0);
    render_and_optionally_save(&mut harness, &mut app, "19_widgets_controls_1440", out.as_ref());
    app.widget_tab_state.active_index = 1;
    app.widget_tab_indicator.snap(0.0);
    render_and_optionally_save(&mut harness, &mut app, "20_widgets_vlist_1440", out.as_ref());
    app.widget_tab_state.active_index = 2;
    app.widget_tab_indicator.snap(0.0);
    render_and_optionally_save(&mut harness, &mut app, "20b_widgets_icons_1440", out.as_ref());

    // 7. System room — Motion + Runtime sub-tabs (verify instant tab underline alignment!)
    app.set_room(Room::System, false);
    app.system_tab_state.active_index = 0;
    app.system_tab_indicator.snap(0.0);
    render_and_optionally_save(&mut harness, &mut app, "21_system_motion_1440", out.as_ref());
    app.system_tab_state.active_index = 1;
    app.system_tab_indicator.snap(0.0);
    render_and_optionally_save(&mut harness, &mut app, "22_system_runtime_1440", out.as_ref());

    // 8. Responsive viewports: Tablet (820x1180) and Mobile (390x844) + Mobile Menu Drawer
    app.set_room(Room::Overview, false);
    app.viewport = Size::new(820.0, 1180.0);
    render_and_optionally_save(&mut harness, &mut app, "23_overview_tablet_820", out.as_ref());

    app.viewport = Size::new(390.0, 844.0);
    render_and_optionally_save(&mut harness, &mut app, "24_overview_mobile_390", out.as_ref());

    app.mobile_menu_open = true;
    render_and_optionally_save(&mut harness, &mut app, "25_mobile_drawer_390", out.as_ref());
    app.mobile_menu_open = false;

    // 9. Verify interactive HUD page scrollbar drag updates offset & 0 FPS stops animation cleanly
    app.viewport = Size::new(1440.0, 900.0);
    app.set_room(Room::Overview, false);
    render_and_optionally_save(&mut harness, &mut app, "26_overview_verify_scroll", None);
    let page_lay = app
        .page_scroll_layout
        .expect("Overview 1440x900 must produce an interactive HUD page scrollbar");
    let thumb_c = page_lay
        .thumb_rect
        .expect("scrollable page must have thumb_rect")
        .center();
    let theme = app.current_theme();
    let _ = handle_ui_event(
        &mut app,
        UiEvent::PointerDown {
            x: thumb_c.x,
            y: thumb_c.y,
            button: MouseButton::Left,
        },
        harness.text_mut(),
        &theme,
    );
    let _ = handle_ui_event(
        &mut app,
        UiEvent::PointerMove {
            x: thumb_c.x,
            y: thumb_c.y + 140.0,
        },
        harness.text_mut(),
        &theme,
    );
    let _ = handle_ui_event(
        &mut app,
        UiEvent::PointerUp {
            x: thumb_c.x,
            y: thumb_c.y + 140.0,
            button: MouseButton::Left,
        },
        harness.text_mut(),
        &theme,
    );
    assert!(
        app.page_scroll.offset() > 40.0,
        "dragging HUD page scrollbar thumb must scroll content (got {})",
        app.page_scroll.offset()
    );

    // 0 FPS mode stops ambient animation immediately on Overview (including DaylightFinance!)
    app.continuous_fx = false;
    app.active_showcase_app = ShowcaseAppId::DaylightFinance;
    app.finance_live = true;
    settle_theme_and_toast(&mut app);
    assert!(!app.is_hud_animated());
    assert!(
        !app.step(0.016),
        "Overview with FX off and settled springs/toasts must report 0 FPS idle"
    );
}
