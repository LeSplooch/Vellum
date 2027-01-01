#![cfg(feature = "app")]

use std::path::PathBuf;

use vellum::prelude::*;
use vellum::showcase::{DashboardApp, GalleryApp, GalleryThemePreset, StudioMixerApp};
use vellum_test::{
    HeadlessHarness, InputScript, PixelDiffConfig, RenderedFrame, assert_rgba_match, compare_rgba,
};

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 800;

fn dump_screenshot_if_requested(frame: &RenderedFrame, filename: &str) {
    if let Ok(dir) = std::env::var("VELLUM_DUMP_SCREENSHOTS_DIR") {
        let dir = dir.trim();
        if !dir.is_empty() {
            let path = PathBuf::from(dir).join(filename);
            frame
                .save_png(&path)
                .unwrap_or_else(|e| panic!("failed saving screenshot {}: {e}", path.display()));
        }
    }
}

fn mean_luminance(frame: &RenderedFrame) -> f32 {
    let [r, g, b] = frame.mean_rgb();
    (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255.0
}

fn render_gallery_once(preset: GalleryThemePreset) -> (HeadlessHarness, GalleryApp, RenderedFrame) {
    let mut harness = HeadlessHarness::with_theme(WIDTH, HEIGHT, preset.theme());
    let mut app = GalleryApp::for_preset(preset);
    let frame = harness.render_app(&mut app, &[]);
    (harness, app, frame)
}

fn assert_strict_determinism(label: &str, a: &RenderedFrame, b: &RenderedFrame) {
    assert_eq!((a.width, a.height), (WIDTH, HEIGHT), "{label} frame A size");
    assert_eq!((b.width, b.height), (WIDTH, HEIGHT), "{label} frame B size");
    let report = assert_rgba_match(
        WIDTH,
        HEIGHT,
        &a.rgba,
        &b.rgba,
        &PixelDiffConfig::strict(),
    );
    assert_eq!(
        report.max_channel_delta, 0,
        "{label} must be 100% deterministic across fresh renders"
    );
    assert_eq!(report.mismatched_pixels, 0);
}

fn assert_gallery_preset_visuals(
    preset: GalleryThemePreset,
    screenshot_name: &str,
    expected_luma_range: (f32, f32),
) {
    let (mut harness, mut app, frame_a) = render_gallery_once(preset);
    let (_, _, frame_b) = render_gallery_once(preset);

    assert_strict_determinism(screenshot_name, &frame_a, &frame_b);
    dump_screenshot_if_requested(&frame_a, screenshot_name);

    assert_eq!(app.active_preset(), Some(preset));
    assert_eq!(app.virtual_row_count(), GalleryApp::VIRTUAL_ROWS);
    assert!(
        frame_a.draw_ops < 3_000,
        "{screenshot_name}: 10k virtual list must stay O(visible), got {} ops",
        frame_a.draw_ops
    );
    assert!(
        frame_a.non_background_pixel_count(preset.theme().palette.canvas, 8) > 150_000,
        "{screenshot_name}: expected rich UI coverage on 1280x800 canvas"
    );

    let luma = mean_luminance(&frame_a);
    assert!(
        luma >= expected_luma_range.0 && luma <= expected_luma_range.1,
        "{screenshot_name}: mean luminance {luma:.3} outside expected range {:?}",
        expected_luma_range
    );

    // Interactive InputScript: scroll the 10,000-row VirtualList in the right pane,
    // click the "Mid" jump button, and click the Typography tab in the center well.
    let shell = compute_shell_rects(Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32));
    let right = shell.right_pane.expect("desktop right pane");
    let center = shell.center_well;

    let scroll_script = InputScript::new()
        .move_to(right.center().x, right.center().y)
        .scroll(0.0, 320.0)
        .build();
    harness.advance_time(0.06);
    let after_scroll = harness.render_app(&mut app, &scroll_script);
    let scroll_diff = compare_rgba(WIDTH, HEIGHT, &frame_a.rgba, &after_scroll.rgba, 0);
    assert!(
        scroll_diff.mismatched_pixels > 5_000,
        "{screenshot_name}: scrolling 10k VirtualList should change rendered pixels (got {} changed)",
        scroll_diff.mismatched_pixels
    );

    // Click the second tab ("Typography") inside the center well top tab bar.
    let pad = harness.theme().spacing.pane_padding.clamp(10.0, 18.0);
    let tab_y = center.y + pad + 19.0;
    let tab_x = center.x + pad + (center.w - pad * 2.0) * 0.50;
    let tab_script = InputScript::new().click(tab_x, tab_y).build();
    harness.advance_time(0.05);
    let after_tab = harness.render_app(&mut app, &tab_script);
    let tab_diff = compare_rgba(WIDTH, HEIGHT, &after_scroll.rgba, &after_tab.rgba, 0);
    assert!(
        tab_diff.mismatched_pixels > 15_000,
        "{screenshot_name}: switching to Typography tab should change center well pixels (got {} changed)",
        tab_diff.mismatched_pixels
    );
}

#[test]
fn gallery_velvet_dark() {
    assert_gallery_preset_visuals(
        GalleryThemePreset::VelvetDark,
        "gallery_velvet_dark.png",
        (0.05, 0.35),
    );
}

#[test]
fn gallery_daylight_paper() {
    assert_gallery_preset_visuals(
        GalleryThemePreset::DaylightPaper,
        "gallery_daylight_paper.png",
        (0.70, 0.98),
    );
}

#[test]
fn gallery_obsidian_studio() {
    assert_gallery_preset_visuals(
        GalleryThemePreset::ObsidianStudio,
        "gallery_obsidian_studio.png",
        (0.03, 0.32),
    );
}

#[test]
fn gallery_high_contrast() {
    assert_gallery_preset_visuals(
        GalleryThemePreset::HighContrast,
        "gallery_high_contrast.png",
        (0.01, 0.35),
    );
}

#[test]
fn gallery_all_four_themes_have_distinct_visual_palettes() {
    let (_, _, velvet) = render_gallery_once(GalleryThemePreset::VelvetDark);
    let (_, _, daylight) = render_gallery_once(GalleryThemePreset::DaylightPaper);
    let (_, _, obsidian) = render_gallery_once(GalleryThemePreset::ObsidianStudio);
    let (_, _, high_contrast) = render_gallery_once(GalleryThemePreset::HighContrast);

    let l_velvet = mean_luminance(&velvet);
    let l_daylight = mean_luminance(&daylight);
    let l_obsidian = mean_luminance(&obsidian);
    let l_hc = mean_luminance(&high_contrast);

    assert!(
        l_daylight > l_velvet + 0.40,
        "Daylight Paper ({l_daylight:.3}) must be much brighter than Velvet Dark ({l_velvet:.3})"
    );
    assert!(
        l_daylight > l_obsidian + 0.40,
        "Daylight Paper ({l_daylight:.3}) must be much brighter than Obsidian Studio ({l_obsidian:.3})"
    );
    assert!(
        l_daylight > l_hc + 0.40,
        "Daylight Paper ({l_daylight:.3}) must be much brighter than High Contrast ({l_hc:.3})"
    );

    let frames = [
        ("Velvet Dark", &velvet),
        ("Daylight Paper", &daylight),
        ("Obsidian Studio", &obsidian),
        ("High Contrast", &high_contrast),
    ];
    for i in 0..frames.len() {
        for j in (i + 1)..frames.len() {
            let (name_a, fa) = frames[i];
            let (name_b, fb) = frames[j];
            let diff = compare_rgba(WIDTH, HEIGHT, &fa.rgba, &fb.rgba, 4);
            assert!(
                diff.mismatch_ratio > 0.35,
                "{name_a} vs {name_b} should look visually distinct (mismatch_ratio={:.3}, mae={:.2})",
                diff.mismatch_ratio,
                diff.mean_abs_error
            );
            assert!(
                diff.mean_abs_error > 4.0,
                "{name_a} vs {name_b} should have meaningful palette separation (mae={:.2})",
                diff.mean_abs_error
            );
        }
    }
}

fn render_studio_mixer_once() -> (HeadlessHarness, StudioMixerApp, RenderedFrame) {
    let mut harness = HeadlessHarness::with_theme(WIDTH, HEIGHT, Theme::obsidian_studio());
    let mut app = StudioMixerApp::new();
    harness.advance_time(0.45);
    let frame = harness.render_app(&mut app, &[]);
    (harness, app, frame)
}

#[test]
fn studio_mixer_obsidian_with_custom_wgsl() {
    let (mut harness, mut app, frame_a) = render_studio_mixer_once();
    let (_, _, frame_b) = render_studio_mixer_once();

    assert_strict_determinism("studio_mixer", &frame_a, &frame_b);
    dump_screenshot_if_requested(&frame_a, "studio_mixer.png");

    assert!(
        app.spectrum_pipeline_id().is_some(),
        "StudioMixerApp must register custom WGSL spectrum pass"
    );
    assert_eq!(
        frame_a.batch_stats.custom_draws, 1,
        "StudioMixerApp must emit exactly 1 custom WGSL draw per frame"
    );
    assert!(
        frame_a.batch_stats.fx_instances >= 1,
        "StudioMixerApp must render Master Bus FX mode 2 radial gauge"
    );

    // Verify the custom WGSL spectrum well contains vivid non-background pixels.
    let spec_rect = app.last_spectrum_rect();
    assert!(!spec_rect.is_empty());
    let bg = Theme::obsidian_studio().palette.well.to_rgba8();
    let mut lit_samples = 0usize;
    let x0 = (spec_rect.x as u32 + 8).min(WIDTH - 1);
    let x1 = ((spec_rect.right() as u32).saturating_sub(8)).min(WIDTH - 1);
    let y0 = (spec_rect.y as u32 + 8).min(HEIGHT - 1);
    let y1 = ((spec_rect.bottom() as u32).saturating_sub(8)).min(HEIGHT - 1);
    for y in (y0..y1).step_by(2) {
        for x in (x0..x1).step_by(2) {
            let px = frame_a.pixel(x, y);
            if px[0].abs_diff(bg[0]) > 20 || px[1].abs_diff(bg[1]) > 20 || px[2].abs_diff(bg[2]) > 20
            {
                lit_samples += 1;
            }
        }
    }
    assert!(
        lit_samples > 400,
        "custom WGSL spectrum/oscilloscope should light up analyzer well (got {lit_samples} lit samples)"
    );

    // Interactive InputScript:
    // 1. Drag Channel 1 vertical fader down, click Channel 2 Mute button, and press Space to pause.
    let pad = Theme::obsidian_studio().spacing.pane_padding;
    let gap = Theme::obsidian_studio().spacing.pane_gap;
    let console_y = pad + 52.0 + gap + 194.0 + gap;
    let ch1_x = pad + 10.0 + 53.0;
    let fader_top = console_y + 135.0;
    let fader_bot = HEIGHT as f32 - pad - 55.0;
    let ch2_mute_x = pad + 10.0 + 175.0;
    let ch2_mute_y = console_y + 92.0;

    let script = InputScript::new()
        .drag((ch1_x, fader_top), (ch1_x, fader_bot), 6)
        .click(ch2_mute_x, ch2_mute_y)
        .press_key(Key::Named(NamedKey::Space), Modifiers::NONE)
        .build();
    harness.advance_time(0.10);
    let frame_after = harness.render_app(&mut app, &script);
    assert!(!app.is_playing(), "Space key should toggle transport pause");

    let diff = compare_rgba(WIDTH, HEIGHT, &frame_a.rgba, &frame_after.rgba, 0);
    assert!(
        diff.mismatched_pixels > 10_000,
        "fader drag + mute + transport pause should change rendered pixels measurably (got {})",
        diff.mismatched_pixels
    );
}

fn render_dashboard_once() -> (HeadlessHarness, DashboardApp, RenderedFrame) {
    let mut harness = HeadlessHarness::with_theme(WIDTH, HEIGHT, Theme::daylight_paper());
    let mut app = DashboardApp::new();
    let frame = harness.render_app(&mut app, &[]);
    (harness, app, frame)
}

#[test]
fn dashboard_daylight_paper_gauges_and_virtual_table() {
    let (mut harness, mut app, frame_a) = render_dashboard_once();
    let (_, _, frame_b) = render_dashboard_once();

    assert_strict_determinism("dashboard", &frame_a, &frame_b);
    dump_screenshot_if_requested(&frame_a, "dashboard.png");

    assert_eq!(app.total_row_count(), DashboardApp::TOTAL_ROWS);
    assert_eq!(app.filtered_row_count(), DashboardApp::TOTAL_ROWS);
    assert!(
        frame_a.batch_stats.fx_instances >= 3,
        "DashboardApp must render at least 3 FX mode 2 radial gauges (got {})",
        frame_a.batch_stats.fx_instances
    );
    assert!(
        frame_a.draw_ops < 3_000,
        "Dashboard 10k telemetry table must stay O(visible), got {} ops",
        frame_a.draw_ops
    );
    let luma = mean_luminance(&frame_a);
    assert!(
        luma > 0.72,
        "Dashboard Daylight Paper should be crisp light-mode (luma={luma:.3})"
    );

    // Interactive InputScript 1: Scroll the 10,000-row telemetry virtual table.
    let scroll_script = InputScript::new()
        .move_to(860.0, 520.0)
        .scroll(0.0, 400.0)
        .build();
    harness.advance_time(0.06);
    let after_scroll = harness.render_app(&mut app, &scroll_script);
    let scroll_diff = compare_rgba(WIDTH, HEIGHT, &frame_a.rgba, &after_scroll.rgba, 0);
    assert!(
        scroll_diff.mismatched_pixels > 5_000,
        "scrolling telemetry table should change rendered pixels (got {})",
        scroll_diff.mismatched_pixels
    );

    // Interactive InputScript 2: Click the "Incidents" tab in the top header bar and verify
    // row count narrows + pixels change cleanly.
    let incidents_tab_x = 505.0;
    let incidents_tab_y = 45.0;
    let tab_script = InputScript::new()
        .click(incidents_tab_x, incidents_tab_y)
        .build();
    harness.advance_time(0.05);
    let after_tab = harness.render_app(&mut app, &tab_script);
    assert!(
        app.filtered_row_count() < DashboardApp::TOTAL_ROWS && app.filtered_row_count() > 0,
        "clicking Incidents tab should filter rows (got {})",
        app.filtered_row_count()
    );
    let tab_diff = compare_rgba(WIDTH, HEIGHT, &after_scroll.rgba, &after_tab.rgba, 0);
    assert!(
        tab_diff.mismatched_pixels > 10_000,
        "clicking Incidents tab should visibly update dashboard (got {})",
        tab_diff.mismatched_pixels
    );
}
