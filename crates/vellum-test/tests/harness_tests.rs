use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use vellum_app::{EventCtx, FrameCtx, InitCtx, VellumApp};
use vellum_core::{
    Color, ColorScheme, InputState, Key, Modifiers, MouseButton, NamedKey, Point, Rect, UiEvent,
};
use vellum_render::{CoreIcon, CustomDrawContext, CustomDrawPass, CustomPrepareContext};
use vellum_text::TextStyle;
use vellum_theme::Theme;
use vellum_test::{
    HeadlessHarness, InputScript, PixelDiffConfig, assert_rgba_match, cancel_file_hover,
    change_theme, click, compare_rgba, double_click, drag, drop_file, hover_file, load_png,
    move_to, press_key, resize_event, right_click, save_png, scroll, type_text,
};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn unique_temp_dir(label: &str) -> PathBuf {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "vellum-test-{label}-pid{}-{seq}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).expect("create temp test dir");
    dir
}

struct SolidAccentPass {
    pipeline: Option<wgpu::RenderPipeline>,
}

impl SolidAccentPass {
    fn new() -> Self {
        Self { pipeline: None }
    }
}

impl CustomDrawPass for SolidAccentPass {
    fn prepare(&mut self, ctx: &CustomPrepareContext<'_>) {
        if self.pipeline.is_some() {
            return;
        }
        let shader = ctx
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("vellum_test_custom_pass"),
                source: wgpu::ShaderSource::Wgsl(
                    r#"
                    @vertex
                    fn vs_main(@builtin(vertex_index) idx: u32) -> @builtin(position) vec4<f32> {
                        var pos = array<vec2<f32>, 3>(
                            vec2<f32>(-1.0, -1.0),
                            vec2<f32>(3.0, -1.0),
                            vec2<f32>(-1.0, 3.0)
                        );
                        return vec4<f32>(pos[idx], 0.0, 1.0);
                    }

                    @fragment
                    fn fs_main() -> @location(0) vec4<f32> {
                        return vec4<f32>(0.0, 0.85, 0.45, 1.0);
                    }
                    "#
                    .into(),
                ),
            });
        let layout = ctx
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("vellum_test_custom_pl"),
                bind_group_layouts: &[],
                push_constant_ranges: &[],
            });
        self.pipeline = Some(ctx.device.create_render_pipeline(
            &wgpu::RenderPipelineDescriptor {
                label: Some("vellum_test_custom_rp"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_main"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: ctx.format,
                        blend: Some(wgpu::BlendState::REPLACE),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview: None,
                cache: None,
            },
        ));
    }

    fn draw(&mut self, ctx: &mut CustomDrawContext<'_, '_>) {
        if let Some(ref pipeline) = self.pipeline {
            ctx.render_pass.set_pipeline(pipeline);
            ctx.render_pass.draw(0..3, 0..1);
        }
    }
}

#[test]
fn headless_harness_render_frame_metrics_resize_theme_time_and_custom_pass() {
    let mut harness = HeadlessHarness::new(320, 200);
    let custom_id = harness
        .renderer_mut()
        .register_custom_pass(SolidAccentPass::new());

    // Render identical scene twice without advancing time -> bit-exact deterministic output.
    let f1 = harness.render_frame(|f| {
        f.draw
            .rect_rounded(Rect::new(16.0, 16.0, 140.0, 64.0), 12.0, f.theme.palette.primary);
        f.draw.icon(
            f.atlas,
            f.icons,
            CoreIcon::Sparkles,
            Rect::new(28.0, 32.0, 24.0, 24.0),
            f.theme.palette.ink_on_primary,
        );
        f.text.draw(
            f.draw,
            f.atlas,
            "Vellum",
            60.0,
            36.0,
            None,
            TextStyle::sans_bold(16.0, f.theme.palette.ink_on_primary),
        );
        f.draw.push_clip(Rect::new(180.0, 20.0, 100.0, 60.0));
        f.draw
            .push_custom(custom_id, Rect::new(180.0, 20.0, 100.0, 60.0), &[]);
        f.draw.pop_clip();
    });

    assert_eq!(f1.width, 320);
    assert_eq!(f1.height, 200);
    assert_eq!(f1.rgba.len(), 320 * 200 * 4);
    assert!(f1.draw_ops >= 3);
    assert!(f1.draw_list_bytes > 0);
    assert_eq!(f1.batch_stats.custom_draws, 1);
    assert!(f1.batch_stats.sdf_instances >= 1);
    assert!(f1.batch_stats.tex_instances >= 1);

    let bg = harness.theme().palette.canvas;
    assert!(
        f1.non_background_pixel_count(bg, 3) > 8_000,
        "expected substantial drawn area above canvas background"
    );
    let mean = f1.mean_rgb();
    assert!(mean[0] > 0.0 && mean[1] > 0.0 && mean[2] > 0.0);

    // Custom WGSL pass fills (180..280, 20..80) with bright green-teal (linear 0, 0.85, 0.45).
    let custom_px = f1.pixel(220, 50);
    assert!(
        custom_px[1] > 220 && custom_px[0] < 10 && custom_px[2] > 150,
        "unexpected custom pass pixel: {custom_px:?}"
    );

    let f2 = harness.render_frame(|f| {
        f.draw
            .rect_rounded(Rect::new(16.0, 16.0, 140.0, 64.0), 12.0, f.theme.palette.primary);
        f.draw.icon(
            f.atlas,
            f.icons,
            CoreIcon::Sparkles,
            Rect::new(28.0, 32.0, 24.0, 24.0),
            f.theme.palette.ink_on_primary,
        );
        f.text.draw(
            f.draw,
            f.atlas,
            "Vellum",
            60.0,
            36.0,
            None,
            TextStyle::sans_bold(16.0, f.theme.palette.ink_on_primary),
        );
        f.draw.push_clip(Rect::new(180.0, 20.0, 100.0, 60.0));
        f.draw
            .push_custom(custom_id, Rect::new(180.0, 20.0, 100.0, 60.0), &[]);
        f.draw.pop_clip();
    });
    let report = assert_rgba_match(320, 200, &f1.rgba, &f2.rgba, &PixelDiffConfig::strict());
    assert_eq!(report.mismatched_pixels, 0);
    assert!(report.psnr_db.is_infinite());

    // Verify theme switching, time advancement, and HiDPI resize.
    harness.set_theme(Theme::daylight_paper());
    harness.advance_time(0.25);
    assert!((harness.time_s() - 0.25).abs() < 1e-6);
    harness.resize(160, 100, 2.0);
    let f_light = harness.render_frame(|f| {
        assert!((f.time_s - 0.25).abs() < 1e-6);
        assert_eq!(f.scale_factor, 2.0);
        f.draw
            .rect_rounded(Rect::new(10.0, 10.0, 80.0, 40.0), 8.0, f.theme.palette.card);
    });
    assert_eq!(f_light.width, 320);
    assert_eq!(f_light.height, 200);
    // Daylight paper canvas is light, so mean luminance is much higher than the default dark theme.
    assert!(f_light.mean_rgb()[0] > f1.mean_rgb()[0] + 100.0);
}

#[derive(Default)]
struct CounterApp {
    init_calls: u32,
    clicks: u32,
    typed: String,
    dropped_files: Vec<PathBuf>,
    last_scheme: Option<ColorScheme>,
}

impl VellumApp for CounterApp {
    fn init(&mut self, _ctx: &mut InitCtx<'_>) {
        self.init_calls += 1;
    }

    fn on_event(&mut self, event: UiEvent, ctx: &mut EventCtx<'_>) -> bool {
        match event {
            UiEvent::PointerDown {
                button: MouseButton::Left,
                ..
            } => {
                self.clicks += 1;
                true
            }
            UiEvent::TextInput { text } => {
                self.typed.push_str(&text);
                true
            }
            UiEvent::FileDropped(path) => {
                self.dropped_files.push(path);
                true
            }
            UiEvent::ThemeChanged(scheme) => {
                if scheme.is_light() {
                    *ctx.theme = Theme::daylight_paper();
                } else {
                    *ctx.theme = Theme::velvet_dark();
                }
                true
            }
            _ => false,
        }
    }

    fn on_theme_changed(&mut self, scheme: ColorScheme) {
        self.last_scheme = Some(scheme);
    }

    fn render(&mut self, ctx: &mut FrameCtx<'_>) {
        let accent = if self.clicks > 0 {
            ctx.theme.palette.success
        } else {
            ctx.theme.palette.primary
        };
        ctx.draw
            .rect_rounded(Rect::new(20.0, 20.0, 200.0, 80.0), 12.0, accent);
        let label = format!("Clicks: {} {}", self.clicks, self.typed);
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            &label,
            34.0,
            48.0,
            None,
            TextStyle::sans_bold(15.0, ctx.theme.palette.ink_on_primary),
        );
    }
}

#[test]
fn headless_harness_render_app_calls_init_once_and_dispatches_events() {
    let mut harness = HeadlessHarness::with_theme(300, 160, Theme::velvet_dark());
    let mut app = CounterApp::default();

    let frame1 = harness.render_app(&mut app, &[]);
    assert_eq!(app.init_calls, 1, "init must be called on first render_app");
    assert_eq!(app.clicks, 0);

    let events = InputScript::new()
        .click(60.0, 50.0)
        .type_text("OK")
        .drop_file("/tmp/demo.txt")
        .change_theme(ColorScheme::Light)
        .resize_event(360.0, 180.0)
        .build();

    let frame2 = harness.render_app(&mut app, &events);
    assert_eq!(
        app.init_calls, 1,
        "init must NOT be called again on subsequent render_app calls"
    );
    assert_eq!(app.clicks, 1);
    assert_eq!(app.typed, "OK");
    assert_eq!(app.dropped_files, vec![PathBuf::from("/tmp/demo.txt")]);
    assert_eq!(app.last_scheme, Some(ColorScheme::Light));
    assert_eq!(frame2.width, 360);
    assert_eq!(frame2.height, 180);
    // Background switched from Velvet Dark canvas to Daylight Paper canvas, and card switched
    // from primary (warm gold) to success (green-dominant) after the click event.
    let bg1 = frame1.pixel(5, 5);
    let bg2 = frame2.pixel(5, 5);
    assert!(
        bg1[0] < 35 && bg1[1] < 35 && bg1[2] < 45,
        "frame1 background should be dark canvas, got {bg1:?}"
    );
    assert!(
        bg2[0] > 220 && bg2[1] > 220 && bg2[2] > 215,
        "frame2 background should be light canvas, got {bg2:?}"
    );
    let card1 = frame1.pixel(180, 70);
    let card2 = frame2.pixel(180, 70);
    assert!(
        card1[0] > card1[2] + 60,
        "frame1 card should be warm primary accent, got {card1:?}"
    );
    assert!(
        card2[1] > card2[0] + 20,
        "frame2 card should be green success accent after click, got {card2:?}"
    );
    let luma1 = (frame1.mean_rgb()[0] + frame1.mean_rgb()[1] + frame1.mean_rgb()[2]) / 3.0;
    let luma2 = (frame2.mean_rgb()[0] + frame2.mean_rgb()[1] + frame2.mean_rgb()[2]) / 3.0;
    assert!(
        luma2 > luma1 + 100.0,
        "light theme frame2 luma ({luma2:.1}) must be >100 brighter than dark frame1 ({luma1:.1})"
    );

    // reset_app_init() causes init() to run again on the next render_app call.
    harness.reset_app_init();
    let _ = harness.render_app(&mut app, &[]);
    assert_eq!(app.init_calls, 2);
}

#[test]
fn compare_rgba_and_assert_rgba_match_including_diff_png_on_mismatch() {
    let width = 16u32;
    let height = 16u32;
    let mut expected = vec![0u8; (width * height * 4) as usize];
    for px in expected.as_chunks_mut::<4>().0 {
        px.copy_from_slice(&[40, 80, 120, 255]);
    }
    let mut slightly_different = expected.clone();
    // Perturb two pixels by channel delta 2 (within tolerant(2, 0.0)).
    slightly_different[0] = 42;
    slightly_different[5] = 78;

    let exact_report = compare_rgba(width, height, &expected, &expected, 0);
    assert_eq!(exact_report.mismatched_pixels, 0);
    assert_eq!(exact_report.max_channel_delta, 0);
    assert_eq!(exact_report.mean_abs_error, 0.0);
    assert!(exact_report.psnr_db.is_infinite());

    let tol_report = assert_rgba_match(
        width,
        height,
        &expected,
        &slightly_different,
        &PixelDiffConfig::tolerant(2, 0.0),
    );
    assert_eq!(tol_report.mismatched_pixels, 0);
    assert_eq!(tol_report.max_channel_delta, 2);
    assert!(tol_report.psnr_db.is_finite() && tol_report.psnr_db > 50.0);

    // Intentional mismatch with explicit diff_png_out inside temp dir.
    let temp_dir = unique_temp_dir("diff-assert");
    let diff_path = temp_dir.join("intentional_diff.png");
    let mut actual = expected.clone();
    // Corrupt pixel (3, 4) strongly and (5, 5) moderately.
    let idx_a = ((4 * width + 3) * 4) as usize;
    actual[idx_a..idx_a + 4].copy_from_slice(&[250, 10, 10, 255]);
    let idx_b = ((5 * width + 5) * 4) as usize;
    actual[idx_b..idx_b + 4].copy_from_slice(&[90, 80, 120, 255]);

    let cfg = PixelDiffConfig::strict().with_diff_png_out(&diff_path);
    let panic_res = catch_unwind(AssertUnwindSafe(|| {
        let _ = assert_rgba_match(width, height, &expected, &actual, &cfg);
    }));
    let err = panic_res.expect_err("intentional mismatch must panic");
    let msg = err
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| err.downcast_ref::<&str>().copied())
        .unwrap_or_default();

    assert!(msg.contains("mismatched_pixels=2"), "msg was: {msg}");
    assert!(msg.contains("max_channel_delta=210"), "msg was: {msg}");
    assert!(msg.contains("psnr_db="), "msg was: {msg}");
    assert!(
        msg.contains(&diff_path.display().to_string()),
        "panic message must include diff PNG path; got: {msg}"
    );
    assert!(diff_path.exists(), "diff PNG must be written on mismatch");

    let (dw, dh, diff_pixels) = load_png(&diff_path).expect("load diff PNG");
    assert_eq!((dw, dh), (width, height));
    // Matching pixel (0, 0) is dim grayscale (R == G == B < 50).
    let match_px = &diff_pixels[0..4];
    assert_eq!(match_px[0], match_px[1]);
    assert_eq!(match_px[1], match_px[2]);
    assert!(match_px[0] < 50 && match_px[3] == 255);
    // Mismatched pixel (3, 4) is bright red/magenta (R == 255, G < 40).
    let bad_px = &diff_pixels[idx_a..idx_a + 4];
    assert_eq!(bad_px[0], 255);
    assert!(bad_px[1] < 40);
    assert_eq!(bad_px[3], 255);

    // Also verify default temp path creation when diff_png_out is None.
    let panic_default = catch_unwind(AssertUnwindSafe(|| {
        let _ = assert_rgba_match(width, height, &expected, &actual, &PixelDiffConfig::strict());
    }));
    let err2 = panic_default.expect_err("default config mismatch must panic");
    let msg2 = err2
        .downcast_ref::<String>()
        .map(String::as_str)
        .unwrap_or_default();
    let auto_path = msg2
        .split("diff_png=")
        .nth(1)
        .expect("panic message must include diff_png=<path>")
        .trim();
    assert!(
        PathBuf::from(auto_path).exists(),
        "auto temp diff PNG must exist at {auto_path}"
    );
    let _ = fs::remove_file(auto_path);
    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn input_script_and_standalone_helpers_produce_expected_event_sequences() {
    assert_eq!(move_to(12.0, 34.0), vec![UiEvent::PointerMove { x: 12.0, y: 34.0 }]);
    assert_eq!(
        click(10.0, 20.0),
        vec![
            UiEvent::PointerMove { x: 10.0, y: 20.0 },
            UiEvent::PointerDown {
                x: 10.0,
                y: 20.0,
                button: MouseButton::Left
            },
            UiEvent::PointerUp {
                x: 10.0,
                y: 20.0,
                button: MouseButton::Left
            },
        ]
    );
    assert_eq!(
        right_click(5.0, 6.0)[1],
        UiEvent::PointerDown {
            x: 5.0,
            y: 6.0,
            button: MouseButton::Right
        }
    );
    assert_eq!(double_click(5.0, 6.0).len(), 5);

    let dragged = drag(Point::new(0.0, 0.0), Point::new(100.0, 50.0), 4);
    assert_eq!(dragged.len(), 7);
    assert_eq!(
        dragged[3],
        UiEvent::PointerMove { x: 50.0, y: 25.0 },
        "midpoint of 4-step drag must be interpolated accurately"
    );
    assert_eq!(
        dragged[6],
        UiEvent::PointerUp {
            x: 100.0,
            y: 50.0,
            button: MouseButton::Left
        }
    );

    assert_eq!(scroll(0.0, -120.0), vec![UiEvent::Scroll { dx: 0.0, dy: -120.0 }]);
    assert!(type_text("").is_empty());
    assert_eq!(
        type_text("hello"),
        vec![UiEvent::TextInput {
            text: "hello".into()
        }]
    );

    let plain_key = press_key(Key::Named(NamedKey::Enter), Modifiers::NONE);
    assert_eq!(
        plain_key,
        vec![
            UiEvent::KeyDown {
                key: Key::Named(NamedKey::Enter),
                mods: Modifiers::NONE
            },
            UiEvent::KeyUp {
                key: Key::Named(NamedKey::Enter),
                mods: Modifiers::NONE
            },
        ]
    );

    let ctrl_s = Modifiers {
        ctrl: true,
        ..Modifiers::NONE
    };
    let mod_key = press_key(Key::from("s"), ctrl_s);
    assert_eq!(mod_key.len(), 4);
    assert_eq!(mod_key[0], UiEvent::ModifiersChanged(ctrl_s));
    assert_eq!(mod_key[3], UiEvent::ModifiersChanged(Modifiers::NONE));

    assert_eq!(
        hover_file(PathBuf::from("/tmp/a.png")),
        vec![UiEvent::FileHovered(PathBuf::from("/tmp/a.png"))]
    );
    assert_eq!(
        drop_file(PathBuf::from("/tmp/a.png")),
        vec![UiEvent::FileDropped(PathBuf::from("/tmp/a.png"))]
    );
    assert_eq!(cancel_file_hover(), vec![UiEvent::FileHoverCancelled]);
    assert_eq!(
        change_theme(ColorScheme::HighContrast),
        vec![UiEvent::ThemeChanged(ColorScheme::HighContrast)]
    );
    assert_eq!(
        resize_event(1024.0, 768.0),
        vec![UiEvent::Resized {
            width: 1024.0,
            height: 768.0,
            scale_factor: 1.0
        }]
    );

    // Chained InputScript drives InputState cleanly end-to-end.
    let script = InputScript::new()
        .move_to(10.0, 15.0)
        .click(20.0, 25.0)
        .right_click(30.0, 35.0)
        .double_click(40.0, 45.0)
        .drag((40.0, 45.0), (80.0, 90.0), 2)
        .scroll(0.0, -40.0)
        .type_text("abc")
        .press_key(Key::Named(NamedKey::Tab), Modifiers::NONE)
        .hover_file("/tmp/in.png")
        .cancel_file_hover()
        .drop_file("/tmp/in.png")
        .change_theme(ColorScheme::Light)
        .resize_event(800.0, 600.0);

    let events = script.build();
    assert_eq!(events.len(), 26);

    let mut state = InputState::new();
    for ev in events {
        state.push(ev);
    }
    assert_eq!(state.pointer_pos(), Point::new(80.0, 90.0));
    assert!(!state.pointer_down);
    assert_eq!(state.drain().len(), 26);
}

#[test]
fn png_save_and_load_roundtrip_is_bit_exact() {
    let temp_dir = unique_temp_dir("png-roundtrip");
    let png_path = temp_dir.join("nested/frame.png");

    let mut harness = HeadlessHarness::new(96, 64);
    let frame = harness.render_frame(|f| {
        f.draw
            .rect_rounded(Rect::new(8.0, 8.0, 80.0, 48.0), 10.0, Color::from_hex(0xFFD07D));
    });

    frame.save_png(&png_path).expect("RenderedFrame::save_png");
    let (w, h, loaded) = load_png(&png_path).expect("load_png");
    assert_eq!((w, h), (frame.width, frame.height));
    assert_eq!(loaded, frame.rgba);

    // Standalone save_png rejects mismatched buffer length cleanly.
    let bad = save_png(temp_dir.join("bad.png"), 4, 4, &[0u8; 12]);
    assert!(bad.is_err());

    let _ = fs::remove_dir_all(&temp_dir);
}
