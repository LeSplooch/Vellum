#![forbid(unsafe_code)]

use serde_json::json;
use vellum_app::{AppConfig, EventCtx, FrameCtx, HeadlessRunner, VellumApp, WakeProxy};
use vellum_core::{
    A11yNode, A11yRole, FocusId, Key, Modifiers, MouseButton, NamedKey, Rect, Size, UiEvent,
};
use vellum_devtools::{
    ActionStep, DevCommand, DevEvent, DevResult, HighlightOverlay, RecordAction, ViewportSpec,
};
use vellum_text::TextStyle;

struct DemoDevApp {
    clicks: u32,
    status: String,
    btn_rect: Rect,
}

impl DemoDevApp {
    fn new() -> Self {
        Self {
            clicks: 0,
            status: "IDLE".into(),
            btn_rect: Rect::new(40.0, 90.0, 160.0, 44.0),
        }
    }
}

impl VellumApp for DemoDevApp {
    fn on_event(&mut self, event: UiEvent, _ctx: &mut EventCtx<'_>) -> bool {
        if let UiEvent::PointerDown {
            x,
            y,
            button: MouseButton::Left,
        } = event
            && self.btn_rect.contains(x, y)
        {
            self.clicks += 1;
            self.status = format!("CLICKED_{}", self.clicks);
            return true;
        }
        false
    }

    fn render(&mut self, ctx: &mut FrameCtx<'_>) {
        ctx.draw.rect_bordered(
            self.btn_rect,
            8.0,
            ctx.theme.palette.primary,
            1.5,
            ctx.theme.palette.ink_on_primary,
        );
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            "Launch Action",
            self.btn_rect.x + 18.0,
            self.btn_rect.y + 13.0,
            None,
            TextStyle::sans_semibold(14.0, ctx.theme.palette.ink_on_primary),
        );
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            &self.status,
            40.0,
            32.0,
            None,
            TextStyle::mono(14.0, ctx.theme.palette.ink),
        );
        ctx.a11y.push(A11yNode::new(
            FocusId::from_str("demo:launch"),
            A11yRole::Button,
            "Launch Action",
            self.btn_rect,
        ));
        if self.clicks == 1 {
            ctx.devtools_log("info", "First launch click handled");
        }
    }

    fn devtools_state(&self) -> Option<serde_json::Value> {
        Some(json!({
            "clicks": self.clicks,
            "status": self.status,
        }))
    }

    fn on_devtools_command(
        &mut self,
        command: &str,
        args: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        match command {
            "set_status" => {
                self.status = args["status"].as_str().unwrap_or("CUSTOM").to_string();
                Ok(json!({ "status": self.status }))
            }
            other => Err(format!("unknown command {other}")),
        }
    }
}

#[test]
fn headless_runner_full_devtools_roundtrip_and_f12_human_pin() {
    let cfg = AppConfig::new("Demo Dev App")
        .with_initial_size(Size::new(640.0, 400.0))
        .with_atlas_size(512);
    let mut runner =
        HeadlessRunner::new(cfg, DemoDevApp::new(), WakeProxy::noop()).expect("headless runner");

    // Normal capture is disabled by default (zero steady-state overhead).
    assert!(!runner.text.is_capture_enabled());

    // 1. Inspect captures A11yTree, exact text spans, and custom devtools_state.
    let DevResult::Inspection(insp) = runner
        .handle_devtools_command(DevCommand::Inspect {
            include_draw_ops: true,
            include_text: true,
            include_a11y: true,
            include_app_state: true,
            max_draw_ops: Some(50),
        })
        .unwrap()
    else {
        panic!("expected Inspection");
    };
    assert_eq!(insp.a11y_nodes.len(), 1);
    assert!(insp.captured_text.iter().any(|t| t.text == "Launch Action"));
    assert!(insp.captured_text.iter().any(|t| t.text == "IDLE"));
    assert_eq!(insp.app_state.as_ref().unwrap()["clicks"], 0);
    assert!(!runner.text.is_capture_enabled(), "capture must reset to false after inspect");

    // 2. Annotated Set-of-Marks screenshot produces #1 mark + valid PNG.
    let DevResult::Screenshot(shot) = runner
        .handle_devtools_command(DevCommand::Screenshot {
            annotate: true,
            region: None,
            max_dim: None,
        })
        .unwrap()
    else {
        panic!("expected Screenshot");
    };
    assert_eq!(shot.width, 640);
    assert_eq!(shot.height, 400);
    assert_eq!(shot.annotations.len(), 1);
    assert_eq!(shot.annotations[0].mark, 1);
    assert!(!shot.png_base64.is_empty());

    // 3. Semantic ClickTarget("#1") triggers button, logs into inbox, and reports state + pixel diff!
    let DevResult::Act(diff) = runner
        .handle_devtools_command(DevCommand::Act {
            steps: vec![ActionStep::ClickTarget { query: "#1".into() }],
            settle_frames: 1,
            capture_diff: true,
        })
        .unwrap()
    else {
        panic!("expected Act");
    };
    assert_eq!(diff.executed_steps, 1);
    assert!(diff.added_text.contains(&"CLICKED_1".to_string()));
    assert!(diff.removed_text.contains(&"IDLE".to_string()));
    assert!(diff.pixel_changed_ratio.unwrap_or(0.0) > 0.0);

    // 4. GPU X-Ray Pick at button center returns A11yNode + DrawOps + pixel hex.
    let DevResult::Pick(pick) = runner
        .handle_devtools_command(DevCommand::Pick { x: 100.0, y: 112.0 })
        .unwrap()
    else {
        panic!("expected Pick");
    };
    assert_eq!(pick.a11y_hits.len(), 1);
    assert_eq!(pick.a11y_hits[0].label, "Launch Action");
    assert!(!pick.draw_hits.is_empty());
    assert!(pick.pixel_hex.starts_with('#'));

    // 5. Custom AppCommand mutates app state deterministically.
    let DevResult::AppCommandResult { value } = runner
        .handle_devtools_command(DevCommand::AppCommand {
            name: "set_status".into(),
            args: json!({ "status": "READY_FOR_QA" }),
        })
        .unwrap()
    else {
        panic!("expected AppCommandResult");
    };
    assert_eq!(value["status"], "READY_FOR_QA");

    // 6. Live theme preset + hex patch works without recompiling.
    let DevResult::Theme(t_res) = runner
        .handle_devtools_command(DevCommand::SetThemePreset {
            preset: "daylight_paper".into(),
        })
        .unwrap()
    else {
        panic!("expected Theme");
    };
    assert_eq!(t_res.summary.name, "Daylight Paper");

    // 7. ViewportMatrix sweeps mobile/desktop and restores original 640x400 viewport cleanly.
    let DevResult::ViewportMatrix(mat) = runner
        .handle_devtools_command(DevCommand::ViewportMatrix {
            viewports: vec![
                ViewportSpec {
                    name: "phone".into(),
                    width: 360.0,
                    height: 640.0,
                    scale_factor: 1.0,
                    insets: None,
                },
                ViewportSpec {
                    name: "desktop".into(),
                    width: 1280.0,
                    height: 800.0,
                    scale_factor: 1.0,
                    insets: None,
                },
            ],
            audit: true,
            capture_screenshots: false,
            annotate: false,
        })
        .unwrap()
    else {
        panic!("expected ViewportMatrix");
    };
    assert_eq!(mat.entries.len(), 2);
    assert_eq!(mat.restored_viewport, Size::new(640.0, 400.0));
    assert_eq!(runner.viewport, Size::new(640.0, 400.0));

    // 8. Bidirectional F12 HUD: AI toggles inspect_mode, human clicks button + types note + Enter -> lands in inbox!
    let _ = runner
        .handle_devtools_command(DevCommand::SetHighlights {
            highlights: vec![HighlightOverlay {
                rect: Rect::new(40.0, 90.0, 160.0, 44.0),
                label: "Primary CTA".into(),
                tone: Some("warning".into()),
            }],
            ttl_secs: Some(10.0),
        })
        .unwrap();
    assert!(runner.devtools.has_visual_overlay());

    let DevResult::OverlayAck {
        visible,
        inspect_mode,
    } = runner
        .handle_devtools_command(DevCommand::ToggleOverlay {
            visible: Some(true),
            inspect_mode: Some(true),
        })
        .unwrap()
    else {
        panic!("expected OverlayAck");
    };
    assert!(visible && inspect_mode);

    // Human clicks the button while inspect_mode is active (consumed, does not fire app click!).
    let click_out = runner.devtools.intercept_event(&UiEvent::PointerDown {
        x: 100.0,
        y: 112.0,
        button: MouseButton::Left,
    });
    assert!(click_out.consumed);
    let _ = runner.devtools.intercept_event(&UiEvent::TextInput {
        text: "Make this button wider".into(),
    });
    let _ = runner.devtools.intercept_event(&UiEvent::KeyDown {
        key: Key::Named(NamedKey::Enter),
        mods: Modifiers::NONE,
    });

    // 9. Repro recorder records real interactions and generates compilable Rust test code.
    let _ = runner
        .handle_devtools_command(DevCommand::ToggleOverlay {
            visible: Some(false),
            inspect_mode: Some(false),
        })
        .unwrap();
    let _ = runner
        .handle_devtools_command(DevCommand::RecordControl {
            action: RecordAction::Start,
            test_name: None,
        })
        .unwrap();
    let _ = runner.devtools.intercept_event(&UiEvent::PointerDown {
        x: 100.0,
        y: 112.0,
        button: MouseButton::Left,
    });
    let _ = runner.devtools.intercept_event(&UiEvent::PointerUp {
        x: 100.0,
        y: 112.0,
        button: MouseButton::Left,
    });
    let DevResult::Record(rec) = runner
        .handle_devtools_command(DevCommand::RecordControl {
            action: RecordAction::Stop,
            test_name: Some("click_launch_repro".into()),
        })
        .unwrap()
    else {
        panic!("expected Record");
    };
    assert_eq!(rec.event_count, 2);
    let rust_code = rec.generated_rust_test.expect("generated rust test");
    assert!(rust_code.contains("fn click_launch_repro()"));
    assert!(rust_code.contains(".click(100.0, 112.0)"));

    // 10. DrainEvents returns BOTH the app console log AND the human F12 pin with its note!
    let DevResult::Events { events, .. } = runner
        .handle_devtools_command(DevCommand::DrainEvents {
            since_seq: None,
            limit: Some(50),
        })
        .unwrap()
    else {
        panic!("expected Events");
    };
    assert!(events.iter().any(|e| matches!(
        e,
        DevEvent::ConsoleLog { message, .. } if message.contains("First launch click")
    )));
    assert!(events.iter().any(|e| matches!(
        e,
        DevEvent::HumanPin { pin, .. } if pin.note == "Make this button wider"
    )));
}
