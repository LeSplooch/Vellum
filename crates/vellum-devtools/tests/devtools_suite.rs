#![forbid(unsafe_code)]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use serde_json::json;
use vellum_core::{A11yNode, A11yRole, Color, Edges, FocusId, Key, Modifiers, MouseButton, NamedKey, Rect, Size, UiEvent};
use vellum_devtools::{
    AnnotationTarget, AtlasSummary, AuditCategory, AuditInput, AuditOptions, AuditSeverity,
    BatchSummary, CatalogSection, DevCommand, DevResult, DevtoolsBridge, DevtoolsClient,
    RecordedEvent, SessionManifest, TextCacheSummary, WireRequest, WireResponse,
    annotate_rgba_with_marks, apply_theme_patch, apply_theme_preset, build_catalog,
    check_builtin_shaders, check_wgsl_source, compare_rgba_and_encode, constant_time_eq,
    generate_rust_repro_test, run_audit, sanitize_test_ident,
};
use vellum_text::CapturedTextSpan;
use vellum_theme::Theme;

fn temp_test_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "vellum-devtools-test-{tag}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn loopback_bridge_authenticates_rejects_http_and_cleans_up_manifest() {
    let dir = temp_test_dir("bridge");
    let wakes = Arc::new(AtomicUsize::new(0));
    let wakes_cb = Arc::clone(&wakes);

    let bridge = DevtoolsBridge::start_in_dir(
        "Security Test App",
        Some("sec-app".into()),
        Arc::new(move || {
            wakes_cb.fetch_add(1, Ordering::SeqCst);
        }),
        dir.clone(),
    )
    .expect("bridge start");

    // Public summary must NEVER contain the bearer token.
    let summary_json = serde_json::to_string(&bridge.summary()).unwrap();
    assert!(!summary_json.contains(&bridge.manifest().token));
    assert!(constant_time_eq(
        bridge.manifest().token.as_bytes(),
        bridge.manifest().token.as_bytes()
    ));
    assert!(!constant_time_eq(b"abc", b"abd"));
    assert!(!constant_time_eq(b"abc", b"abcd"));

    // Discovery finds our live bridge.
    let discovered = vellum_devtools::session::discover_live_sessions_in(&dir);
    assert_eq!(discovered.len(), 1);
    assert_eq!(discovered[0].session_id, bridge.summary().session_id);

    // 1. HTTP verb (browser CSRF / DNS rebinding probe) must be dropped immediately without reply.
    {
        let mut raw = TcpStream::connect(bridge.addr()).unwrap();
        raw.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
        raw.write_all(b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .unwrap();
        let mut buf = [0u8; 64];
        let n = raw.read(&mut buf).unwrap_or(0);
        assert_eq!(n, 0, "HTTP request must be dropped silently");
    }

    // 2. Wrong bearer token must return structured `unauthorized` error and never reach the UI queue.
    {
        let mut raw = TcpStream::connect(bridge.addr()).unwrap();
        raw.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let bad_req = WireRequest {
            id: 7,
            token: "0000000000000000000000000000000000000000000000000000000000000000".into(),
            command: DevCommand::Ping,
        };
        let mut line = serde_json::to_string(&bad_req).unwrap();
        line.push('\n');
        raw.write_all(line.as_bytes()).unwrap();
        let mut reply = String::new();
        raw.read_to_string(&mut reply).unwrap();
        let resp: WireResponse = serde_json::from_str(reply.trim()).unwrap();
        assert!(!resp.ok);
        assert_eq!(resp.error.unwrap().code, "unauthorized");
        assert!(!bridge.has_pending());
    }

    // 3. Valid authenticated client reaches the UI queue and gets a typed response.
    let manifest = bridge.manifest().clone();
    let summary_expected = bridge.summary();
    let client_handle = thread::spawn(move || {
        let client = DevtoolsClient::from_manifest(&manifest).unwrap();
        client.send(DevCommand::Ping).unwrap()
    });

    // Simulate UI thread polling & replying.
    let mut replied = false;
    for _ in 0..100 {
        let pending = bridge.drain_pending();
        if !pending.is_empty() {
            for req in pending {
                let (id, cmd, responder) = req.into_parts();
                assert!(matches!(cmd, DevCommand::Ping));
                responder.respond(WireResponse::ok(id, DevResult::Pong(summary_expected.clone())));
                replied = true;
            }
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert!(replied);
    assert!(wakes.load(Ordering::SeqCst) >= 1);

    let pong = client_handle.join().unwrap();
    match pong {
        DevResult::Pong(s) => assert_eq!(s.app_title, "Security Test App"),
        other => panic!("Expected Pong, got {other:?}"),
    }

    // 4. Stale manifest on a closed port is automatically pruned on discovery.
    let stale = SessionManifest {
        session_id: "stale-dead-session".into(),
        pid: 999_999,
        app_title: "Dead App".into(),
        addr: "127.0.0.1:1".into(),
        token: "dead".into(),
        protocol_version: 1,
        started_at_unix_ms: 1,
        workspace_hint: None,
        capabilities: vec![],
    };
    let stale_path = vellum_devtools::session::write_session_manifest_in(&dir, &stale).unwrap();
    assert!(stale_path.exists());
    let live_after_prune = vellum_devtools::session::discover_live_sessions_in(&dir);
    assert_eq!(live_after_prune.len(), 1);
    assert!(!stale_path.exists(), "stale dead manifest should be pruned");

    // 5. Dropping the bridge deletes its manifest file cleanly.
    let sid = bridge.summary().session_id;
    drop(bridge);
    assert!(!dir.join(format!("{sid}.json")).exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn auditor_detects_overflow_overlap_tofu_low_contrast_and_mobile_touch_targets() {
    let w = 360u32;
    let h = 640u32;
    // Solid dark charcoal framebuffer (#202024).
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for _ in 0..(w * h) {
        rgba.extend_from_slice(&[0x20, 0x20, 0x24, 0xFF]);
    }

    let a11y_nodes = vec![
        // Tiny mobile button (18x18 < 40dp) with empty label
        A11yNode::new(FocusId::from_str("tiny"), A11yRole::Button, "", Rect::new(10.0, 10.0, 18.0, 18.0)),
        // Overflowing button past 360px right edge
        A11yNode::new(FocusId::from_str("over"), A11yRole::Button, "Overflow", Rect::new(310.0, 80.0, 80.0, 44.0)),
        // Overlapping sibling buttons
        A11yNode::new(FocusId::from_str("a"), A11yRole::Button, "Save", Rect::new(20.0, 160.0, 100.0, 44.0)),
        A11yNode::new(FocusId::from_str("b"), A11yRole::Button, "Cancel", Rect::new(90.0, 165.0, 100.0, 44.0)),
    ];

    let captured_text = vec![
        // Low-contrast dark gray text (#333338) on #202024 background + tofu glyph!
        CapturedTextSpan {
            text: "Broken □ label".into(),
            bounds: Rect::new(20.0, 260.0, 140.0, 20.0),
            clip_rect: Rect::new(0.0, 0.0, 360.0, 640.0),
            clipped: false,
            font_size: 13.0,
            weight: 400,
            italic: false,
            family: "sans".into(),
            color: Color::from_hex(0x333338),
            had_tofu: true,
            wrapped: false,
            truncated: false,
        },
        // Overlapping second text span
        CapturedTextSpan {
            text: "Colliding text".into(),
            bounds: Rect::new(40.0, 264.0, 120.0, 20.0),
            clip_rect: Rect::new(0.0, 0.0, 360.0, 640.0),
            clipped: false,
            font_size: 13.0,
            weight: 400,
            italic: false,
            family: "sans".into(),
            color: Color::WHITE,
            had_tofu: false,
            wrapped: false,
            truncated: false,
        },
    ];

    let report = run_audit(
        &AuditInput {
            viewport: Size::new(w as f32, h as f32),
            scale_factor: 1.0,
            insets: Edges::ZERO,
            a11y_nodes: &a11y_nodes,
            captured_text: &captured_text,
            rgba: Some((&rgba, w, h)),
            batch: &BatchSummary {
                total_ops: 300,
                draw_runs: 200,
                batch_ratio: 1.5,
                ..Default::default()
            },
            atlas: &AtlasSummary {
                width: 2048,
                height: 2048,
                used_height: 1900,
                usage_pct: 92.7,
                external_count: 0,
                external_bytes: 0,
            },
            text_cache: &TextCacheSummary::default(),
            jank_33ms: 2,
        },
        AuditOptions::default(),
    );

    assert!(report.score < 50);
    assert!(report.findings.iter().any(|f| f.category == AuditCategory::LayoutOverflow));
    assert!(report.findings.iter().any(|f| f.category == AuditCategory::Overlap));
    assert!(report.findings.iter().any(|f| f.category == AuditCategory::TofuGlyph));
    assert!(report.findings.iter().any(|f| f.category == AuditCategory::TouchTarget));
    assert!(report.findings.iter().any(|f| f.category == AuditCategory::Accessibility));
    assert!(report.findings.iter().any(|f| f.category == AuditCategory::Performance));

    let contrast_finding = report
        .findings
        .iter()
        .find(|f| f.category == AuditCategory::Contrast)
        .expect("must flag low-contrast text");
    assert_eq!(contrast_finding.severity, AuditSeverity::Error);
    let suggested_hex = contrast_finding.details.as_ref().unwrap()["suggested_fg_hex"]
        .as_str()
        .unwrap();
    let suggested_col = Color::parse_hex(suggested_hex).unwrap();
    assert!(
        suggested_col.contrast_ratio(Color::from_hex(0x202024)) >= 4.5,
        "suggested OKLCH color {suggested_hex} must satisfy WCAG AA >= 4.5"
    );
}

#[test]
fn annotator_visual_diff_theme_patch_codegen_and_catalog_work() {
    // 1. Set-of-Marks annotator + pixel diff heatmap.
    let w = 160u32;
    let h = 120u32;
    let base = vec![0x14u8; (w * h * 4) as usize];
    let targets = vec![AnnotationTarget {
        kind: "Button".into(),
        label: "Deploy".into(),
        focus_id: Some(FocusId::from_str("deploy")),
        bounds: Rect::new(24.0, 32.0, 88.0, 32.0),
    }];
    let (annotated, marks) = annotate_rgba_with_marks(&base, w, h, 1.0, &targets);
    assert_eq!(marks.len(), 1);
    assert_eq!(marks[0].mark, 1);
    assert_ne!(annotated, base);

    let same = compare_rgba_and_encode(w, h, &base, &base, 0).unwrap();
    assert_eq!(same.mismatched_pixels, 0);
    assert!(same.psnr_db >= 99.0);

    let diff = compare_rgba_and_encode(w, h, &base, &annotated, 0).unwrap();
    assert!(diff.mismatched_pixels > 50);
    assert!(!diff.diff_png_base64.is_empty());

    // 2. Theme preset + CSS hex live patching.
    let calm = apply_theme_preset("jarvis-calm").unwrap();
    assert_eq!(calm.name, Theme::jarvis_calm().name);
    let patched = apply_theme_patch(
        &calm,
        &json!({
            "name": "Custom Tactical",
            "palette": {
                "primary": "#FF8800",
                "canvas": "#0A0C10FF"
            }
        }),
    )
    .unwrap();
    assert_eq!(patched.name, "Custom Tactical");
    assert_eq!(patched.palette.primary.to_hex_rgb(), "#FF8800");

    // 3. Repro-to-Rust test codegen coalescing.
    assert_eq!(sanitize_test_ident("123 Login & Checkout Flow!"), "_123_login_checkout_flow");
    let code = generate_rust_repro_test(
        "Submit Search Query",
        "DashboardApp::new()",
        Size::new(1280.0, 800.0),
        1.0,
        &[
            RecordedEvent {
                offset_ms: 10,
                event: UiEvent::PointerMove { x: 10.0, y: 10.0 },
                target_hint: None,
            },
            RecordedEvent {
                offset_ms: 20,
                event: UiEvent::PointerMove { x: 40.0, y: 40.0 },
                target_hint: None,
            },
            RecordedEvent {
                offset_ms: 30,
                event: UiEvent::PointerDown {
                    x: 40.0,
                    y: 40.0,
                    button: MouseButton::Left,
                },
                target_hint: Some("TextInput:Search".into()),
            },
            RecordedEvent {
                offset_ms: 60,
                event: UiEvent::PointerUp {
                    x: 41.0,
                    y: 40.0,
                    button: MouseButton::Left,
                },
                target_hint: None,
            },
            RecordedEvent {
                offset_ms: 100,
                event: UiEvent::TextInput {
                    text: "eu-west-1".into(),
                },
                target_hint: None,
            },
            RecordedEvent {
                offset_ms: 140,
                event: UiEvent::KeyDown {
                    key: Key::Named(NamedKey::Enter),
                    mods: Modifiers::NONE,
                },
                target_hint: None,
            },
        ],
    );
    assert!(code.contains("fn submit_search_query()"));
    assert!(code.contains(".click(40.0, 40.0) // target: TextInput:Search"));
    assert!(code.contains(".type_text(\"eu-west-1\")"));
    assert!(code.contains(".press_key(NamedKey::Enter, Modifiers::NONE)"));

    // 4. Live Vellum catalog completeness.
    let catalog = build_catalog(CatalogSection::All);
    assert_eq!(catalog.themes.len(), 8);
    assert_eq!(catalog.fx_modes.len(), 18);
    assert_eq!(catalog.sdf_modes.len(), 5);
    assert_eq!(catalog.core_icons.len(), 61);
    assert!(catalog.themes.iter().all(|t| t.ink_on_canvas_contrast >= 4.5));
}

#[test]
fn shader_check_validates_builtins_and_catches_budget_and_mali_violations() {
    let builtins = check_builtin_shaders();
    assert_eq!(builtins.len(), 3);
    for r in &builtins {
        assert!(r.valid_wgsl, "{} failed WGSL validation: {:?}", r.shader_name, r.diagnostics);
        assert!(r.valid_webgl2_glsl, "{} failed WebGL2 GLSL: {:?}", r.shader_name, r.diagnostics);
        assert!(r.mali_s0032_safe, "{} failed Mali S0032: {:?}", r.shader_name, r.diagnostics);
        assert!(
            r.within_component_budget,
            "{} exceeded 30-component budget: {:?}",
            r.shader_name,
            r.entry_budgets
        );
    }

    // Overflowing inter-stage budget (8 x vec4 = 32 > 31).
    let bloated_wgsl = r#"
        struct VOut {
            @builtin(position) pos: vec4<f32>,
            @location(0) a: vec4<f32>,
            @location(1) b: vec4<f32>,
            @location(2) c: vec4<f32>,
            @location(3) d: vec4<f32>,
            @location(4) e: vec4<f32>,
            @location(5) f: vec4<f32>,
            @location(6) g: vec4<f32>,
            @location(7) h: vec4<f32>,
        };
        @vertex fn vs_main(@builtin(vertex_index) idx: u32) -> VOut {
            var o: VOut;
            o.pos = vec4<f32>(0.0, 0.0, 0.0, 1.0);
            o.a = vec4<f32>(1.0); o.b = vec4<f32>(1.0); o.c = vec4<f32>(1.0); o.d = vec4<f32>(1.0);
            o.e = vec4<f32>(1.0); o.f = vec4<f32>(1.0); o.g = vec4<f32>(1.0); o.h = vec4<f32>(1.0);
            return o;
        }
        @fragment fn fs_main(in: VOut) -> @location(0) vec4<f32> {
            return in.a * 0.1 + in.b * 0.1 + in.c * 0.1 + in.d * 0.1 + in.e * 0.1 + in.f * 0.1 + in.g * 0.1 + in.h * 0.1;
        }
    "#;
    let bloated_report = check_wgsl_source("bloated.wgsl", bloated_wgsl);
    assert!(bloated_report.valid_wgsl);
    assert!(!bloated_report.within_component_budget);
    assert_eq!(bloated_report.entry_budgets[0].inter_stage_components, 32);

    // Invalid WGSL syntax.
    let broken_report = check_wgsl_source("broken.wgsl", "@vertex fn oops( {");
    assert!(!broken_report.valid_wgsl);
    assert!(!broken_report.diagnostics.is_empty());
}
