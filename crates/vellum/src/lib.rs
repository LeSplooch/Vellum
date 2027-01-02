//! **Vellum** — high-performance, 100% pure-Rust multi-platform application & GPU UI framework.
//!
//! This umbrella crate re-exports the modular Vellum workspace behind clean feature flags:
//! - [`core`] (`vellum-core`): geometry, sRGB/linear color, viewports, input, focus, accessibility
//! - [`theme`] (`vellum-theme`): token-based, JSON-serializable, smoothly interpolatable design system
//! - [`anim`] (`vellum-anim`): spring physics, bounded spring banks, momentum scroll, gestures, scheduler
//! - [`layout`] (`vellum-layout`): reusable `taffy` flex/grid tree + adaptive desktop/tablet/mobile shell
//! - [`render`] (`vellum-render`): dense SoA `DrawList`, per-corner SDF/Tex/16-mode FX shaders, custom WGSL passes, spatial batcher, texture atlas, 61 vector icons
//! - [`text`] (`vellum-text`): pluggable `cosmic-text` + `swash` shaping, inline sprites, hit-testing
//! - [`widgets`] (`vellum-widgets`): theme-driven GPU controls, 100k+ `VirtualList`, text inputs, overlays
//! - [`platform`] (`vellum-platform`, feature `platform`): OS clipboard, dialogs, notifications, tray, mobile bridges
//! - [`app`] (`vellum-app`, feature `app`): hardened `winit` + `wgpu` runner, GPU recovery, `HeadlessRunner`
//! - [`showcase`] (feature `app`): reusable showcase apps ([`showcase::GalleryApp`], [`showcase::StudioMixerApp`], [`showcase::DashboardApp`])
//!
//! For core + rendering + text + widgets targeting WebAssembly (`wasm32-unknown-unknown`),
//! disable default features (`default-features = false`).
//!
//! ## Default theme
//!
//! When no artistic direction is specified, [`theme::Theme::default()`] (and
//! [`theme::Theme::for_scheme`] for `ColorScheme::Dark`) returns
//! [`theme::Theme::jarvis_overdrive()`], paired with `jarvis_calm()`, `jarvis_ai_active()`,
//! `jarvis_elevated()`, `widgets::hud::*`, and FX modes 12–15. If an app has its own visual
//! direction or brand palette, override `ctx.theme` in `VellumApp::init`.
//!
//! ## Contributing & Upstreaming (Humans & AI Agents)
//!
//! Vellum is licensed under **GPLv2+ (`GPL-2.0-or-later`)** at
//! <https://github.com/LeSplooch/Vellum>. If you — or an AI coding agent building an app with
//! Vellum — fix a framework bug or build a reusable widget, GPU FX mode, theme token, or platform
//! hook, please upstream the app-agnostic improvement via a pull request (after user confirmation)
//! rather than leaving local patches or downstream workarounds. See `AGENTS.md` and
//! `CONTRIBUTING.md` in the repository root.

pub use vellum_anim as anim;
#[cfg(feature = "app")]
pub use vellum_app as app;
pub use vellum_core as core;
#[cfg(feature = "devtools")]
pub use vellum_devtools as devtools;
pub use vellum_layout as layout;
#[cfg(feature = "platform")]
pub use vellum_platform as platform;
pub use vellum_render as render;
pub use vellum_text as text;
pub use vellum_theme as theme;
pub use vellum_widgets as widgets;

pub mod prelude;
#[cfg(feature = "app")]
pub mod showcase;

#[cfg(test)]
mod tests {
    use crate::prelude::*;

    #[test]
    fn core_prelude_and_theme_reexports_work() {
        let dark = Theme::velvet_dark();
        let light = Theme::daylight_paper();
        let mid = dark.lerp(&light, 0.5);
        assert_ne!(mid.palette.canvas, dark.palette.canvas);
        assert_ne!(mid.palette.canvas, light.palette.canvas);

        let shell = compute_shell_rects(Rect::new(0.0, 0.0, 1280.0, 760.0));
        assert_eq!(shell.class, ViewportClass::Desktop);
        assert!(shell.left_pane.is_some());
        assert!(shell.right_pane.is_some());

        let mut list = DrawList::new(320.0, 200.0, 1.0);
        list.rect_rounded(Rect::new(8.0, 8.0, 100.0, 40.0), 8.0, dark.palette.card);
        assert_eq!(list.len(), 1);
    }

    #[cfg(feature = "app")]
    mod headless_showcase_tests {
        use std::time::{Duration, Instant};

        use crate::prelude::*;
        use crate::showcase::{
            DashboardApp, GalleryApp, GalleryThemePreset, StudioMixerApp,
        };

        fn count_distinct_rgb_pixels(rgba: &[u8]) -> usize {
            let mut set = std::collections::HashSet::new();
            for px in rgba.as_chunks::<4>().0.iter().step_by(7) {
                set.insert((px[0], px[1], px[2]));
                if set.len() > 64 {
                    break;
                }
            }
            set.len()
        }

        fn mean_luminance(rgba: &[u8]) -> f32 {
            let mut sum = 0.0f64;
            let mut count = 0usize;
            for px in rgba.as_chunks::<4>().0.iter().step_by(5) {
                let r = px[0] as f64 / 255.0;
                let g = px[1] as f64 / 255.0;
                let b = px[2] as f64 / 255.0;
                sum += 0.2126 * r + 0.7152 * g + 0.0722 * b;
                count += 1;
            }
            (sum / count.max(1) as f64) as f32
        }

        #[test]
        fn gallery_app_renders_all_four_themes_and_lerps_smoothly() {
            let presets = [
                (GalleryThemePreset::VelvetDark, Theme::velvet_dark()),
                (GalleryThemePreset::DaylightPaper, Theme::daylight_paper()),
                (GalleryThemePreset::ObsidianStudio, Theme::obsidian_studio()),
                (GalleryThemePreset::HighContrast, Theme::high_contrast()),
            ];

            let mut lum_by_theme = Vec::new();
            for (preset, theme) in presets {
                let cfg = AppConfig::new(format!("Gallery — {}", theme.name))
                    .with_initial_size(Size::new(1280.0, 800.0))
                    .with_atlas_size(1024);
                let app = GalleryApp::with_theme(theme.clone());
                assert_eq!(app.active_preset(), Some(preset));
                let mut runner = HeadlessRunner::new(cfg, app, WakeProxy::noop())
                    .expect("GalleryApp headless runner");

                let t0 = Instant::now();
                let res = runner
                    .step_frame(WindowId::PRIMARY, 0.016, t0, true)
                    .expect("GalleryApp frame");
                assert!(res.rendered);
                let rgba = res.rgba.expect("GalleryApp RGBA readback");
                assert_eq!(rgba.len(), 1280 * 800 * 4);
                assert!(
                    count_distinct_rgb_pixels(&rgba) > 20,
                    "theme {} should render rich UI variety",
                    theme.name
                );
                assert_eq!(runner.theme.name, theme.name);
                // Virtual list has 10,000 rows, yet draw ops stay O(visible) (well under 2,500 ops).
                assert_eq!(runner.app.virtual_row_count(), 10_000);
                assert!(
                    runner.draw_list.len() < 3000,
                    "expected O(visible) draw list, got {} ops",
                    runner.draw_list.len()
                );

                lum_by_theme.push((preset, mean_luminance(&rgba)));
            }

            // Daylight Paper must be clearly brighter than Velvet Dark & Obsidian Studio.
            let velvet_lum = lum_by_theme[0].1;
            let daylight_lum = lum_by_theme[1].1;
            let obsidian_lum = lum_by_theme[2].1;
            assert!(
                daylight_lum > velvet_lum + 0.30,
                "Daylight Paper ({daylight_lum}) should be much brighter than Velvet Dark ({velvet_lum})"
            );
            assert!(
                daylight_lum > obsidian_lum + 0.30,
                "Daylight Paper ({daylight_lum}) should be much brighter than Obsidian Studio ({obsidian_lum})"
            );

            // Verify smooth Theme::lerp transition when switching preset via keyboard shortcut '2'.
            let cfg = AppConfig::new("Gallery Lerp")
                .with_initial_size(Size::new(1024.0, 720.0))
                .with_atlas_size(1024);
            let mut runner =
                HeadlessRunner::new(cfg, GalleryApp::new(), WakeProxy::noop()).expect("runner");
            let t0 = Instant::now();
            let _ = runner.step_frame(WindowId::PRIMARY, 0.016, t0, false).unwrap();
            let start_canvas = runner.theme.palette.canvas;

            let _ = runner.dispatch_event(
                WindowId::PRIMARY,
                UiEvent::KeyDown {
                    key: Key::Character("2".into()),
                    mods: Modifiers::NONE,
                },
            );
            // Mid-transition frame: canvas must be strictly between Velvet Dark and Daylight Paper.
            let mid = runner
                .step_frame(WindowId::PRIMARY, 0.12, t0 + Duration::from_millis(120), false)
                .unwrap();
            assert!(mid.rendered);
            let mid_canvas = runner.theme.palette.canvas;
            assert!(mid_canvas.r > start_canvas.r + 0.05);
            assert!(mid_canvas.r < Theme::daylight_paper().palette.canvas.r - 0.05);

            // Finish transition.
            let _ = runner
                .step_frame(WindowId::PRIMARY, 0.40, t0 + Duration::from_millis(520), false)
                .unwrap();
            assert_eq!(runner.theme.name, "Daylight Paper");
        }

        #[test]
        fn studio_mixer_app_renders_with_custom_wgsl_spectrum_pass() {
            let cfg = AppConfig::new("Studio Mixer Test")
                .with_initial_size(Size::new(1280.0, 760.0))
                .with_atlas_size(1024);
            let mut runner = HeadlessRunner::new(cfg, StudioMixerApp::new(), WakeProxy::noop())
                .expect("StudioMixerApp headless runner");

            assert!(
                runner.app.spectrum_pipeline_id().is_some(),
                "StudioMixerApp::init must register its custom WGSL spectrum pass"
            );
            assert_eq!(runner.renderer.custom_pipelines().len(), 1);
            assert_eq!(runner.theme.name, "Obsidian Studio");
            assert_eq!(runner.theme.density, Density::Compact);

            let t0 = Instant::now();
            let frame = runner
                .step_frame(WindowId::PRIMARY, 0.032, t0, true)
                .expect("StudioMixerApp frame");
            assert!(frame.rendered);
            let stats = runner.renderer.last_batch_stats();
            assert_eq!(
                stats.custom_draws, 1,
                "expected exactly one custom WGSL spectrum pass draw per frame"
            );

            let rgba = frame.rgba.expect("StudioMixerApp RGBA readback");
            assert_eq!(rgba.len(), 1280 * 760 * 4);
            assert!(count_distinct_rgb_pixels(&rgba) > 25);

            // Sample pixels inside the spectrum analyzer well rect to prove the WGSL shader rendered!
            let spec_rect = runner.app.last_spectrum_rect();
            assert!(!spec_rect.is_empty());
            let mut non_bg_pixels = 0usize;
            let bg = Theme::obsidian_studio().palette.well;
            let bg_r = (bg.r * 255.0).round() as u8;
            let bg_g = (bg.g * 255.0).round() as u8;
            let bg_b = (bg.b * 255.0).round() as u8;

            let x0 = (spec_rect.x as u32 + 6).min(1279);
            let x1 = ((spec_rect.right() as u32).saturating_sub(6)).min(1279);
            let y0 = (spec_rect.y as u32 + 6).min(759);
            let y1 = ((spec_rect.bottom() as u32).saturating_sub(6)).min(759);
            for y in (y0..y1).step_by(2) {
                for x in (x0..x1).step_by(2) {
                    let idx = ((y * 1280 + x) * 4) as usize;
                    let dr = rgba[idx].abs_diff(bg_r);
                    let dg = rgba[idx + 1].abs_diff(bg_g);
                    let db = rgba[idx + 2].abs_diff(bg_b);
                    if dr > 18 || dg > 18 || db > 18 {
                        non_bg_pixels += 1;
                    }
                }
            }
            assert!(
                non_bg_pixels > 200,
                "custom WGSL spectrum shader should paint visible bars/waveform inside well (got {non_bg_pixels} lit samples)"
            );

            // Verify Space toggles transport playback cleanly.
            let was_playing = runner.app.is_playing();
            let _ = runner.dispatch_event(
                WindowId::PRIMARY,
                UiEvent::KeyDown {
                    key: Key::Named(NamedKey::Space),
                    mods: Modifiers::NONE,
                },
            );
            assert_eq!(runner.app.is_playing(), !was_playing);
        }

        #[test]
        fn dashboard_app_renders_daylight_paper_gauges_and_virtual_table() {
            let cfg = AppConfig::new("Dashboard Test")
                .with_initial_size(Size::new(1280.0, 800.0))
                .with_atlas_size(1024);
            let mut runner = HeadlessRunner::new(cfg, DashboardApp::new(), WakeProxy::noop())
                .expect("DashboardApp headless runner");

            assert_eq!(runner.theme.name, "Daylight Paper");
            assert_eq!(runner.app.total_row_count(), 10_000);
            assert_eq!(runner.app.filtered_row_count(), 10_000);

            let t0 = Instant::now();
            let frame = runner
                .step_frame(WindowId::PRIMARY, 0.016, t0, true)
                .expect("DashboardApp frame");
            assert!(frame.rendered);
            let stats = runner.renderer.last_batch_stats();
            assert!(
                stats.fx_instances >= 3,
                "DashboardApp must emit at least 3 FX mode 2 radial gauges (got {})",
                stats.fx_instances
            );
            assert!(
                runner.draw_list.len() < 3000,
                "10,000-row Dashboard table must stay O(visible), got {} ops",
                runner.draw_list.len()
            );

            let rgba = frame.rgba.expect("DashboardApp RGBA readback");
            assert_eq!(rgba.len(), 1280 * 800 * 4);
            assert!(count_distinct_rgb_pixels(&rgba) > 25);
            assert!(
                mean_luminance(&rgba) > 0.72,
                "Daylight Paper dashboard should be a crisp light-mode canvas"
            );

            // Verify filtering narrows the 10,000 rows deterministically.
            runner.app.set_search_query("eu-west-1");
            assert!(runner.app.filtered_row_count() > 0);
            assert!(runner.app.filtered_row_count() < 10_000);
            runner.dirty = true;
            let frame2 = runner
                .step_frame(WindowId::PRIMARY, 0.016, t0 + Duration::from_millis(20), false)
                .expect("filtered DashboardApp frame");
            assert!(frame2.rendered);
        }
    }
}
