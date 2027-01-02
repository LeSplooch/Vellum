//! Curated, model-ergonomic MCP tool definitions and handlers for Vellum DevTools.
//!
//! Each tool returns structured JSON text content plus inline MCP PNG `image` blocks whenever
//! visual output (screenshots, Set-of-Marks overlays, or diff heatmaps) is produced.

use std::path::Path;

use serde_json::{Value, json};
use vellum::core::Rect;
use vellum_devtools::{
    ActionStep, CatalogSection, DevCommand, DevResult, HighlightOverlay, RecordAction,
    ViewportSpec, build_catalog, check_builtin_shaders, check_wgsl_source,
};

use crate::manager::SessionManager;

/// Single MCP content block (`text` or inline `image`).
#[derive(Debug, Clone)]
pub enum ToolContent {
    Text(String),
    Image { mime_type: String, data_base64: String },
}

impl ToolContent {
    pub fn to_json(&self) -> Value {
        match self {
            Self::Text(text) => json!({ "type": "text", "text": text }),
            Self::Image {
                mime_type,
                data_base64,
            } => json!({
                "type": "image",
                "mimeType": mime_type,
                "data": data_base64,
            }),
        }
    }
}

/// Output of executing a single MCP tool call.
#[derive(Debug, Clone)]
pub struct ToolCallOutput {
    pub content: Vec<ToolContent>,
    pub is_error: bool,
}

impl ToolCallOutput {
    pub fn json_ok(val: &Value) -> Self {
        let text = serde_json::to_string_pretty(val).unwrap_or_else(|_| val.to_string());
        Self {
            content: vec![ToolContent::Text(text)],
            is_error: false,
        }
    }

    pub fn json_with_image(val: &Value, png_base64: String) -> Self {
        let text = serde_json::to_string_pretty(val).unwrap_or_else(|_| val.to_string());
        Self {
            content: vec![
                ToolContent::Text(text),
                ToolContent::Image {
                    mime_type: "image/png".into(),
                    data_base64: png_base64,
                },
            ],
            is_error: false,
        }
    }

    pub fn err(message: impl Into<String>) -> Self {
        Self {
            content: vec![ToolContent::Text(message.into())],
            is_error: true,
        }
    }
}

/// Returns the complete MCP `tools/list` schema array for all 15 Vellum tools.
pub fn tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "vellum_sessions",
            "description": "Discover live authenticated Vellum apps (launched with VELLUM_DEVTOOLS=1), start/stop instant offline headless GPU showcase sandboxes (gallery, dashboard, studio_mixer), or launch/stop a Cargo Vellum example/binary with DevTools enabled.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ["list", "start_sandbox", "stop_sandbox", "launch", "stop_launch"],
                        "default": "list",
                        "description": "Operation to perform."
                    },
                    "showcase": {
                        "type": "string",
                        "enum": ["gallery", "dashboard", "studio_mixer"],
                        "description": "Built-in Vellum showcase for action='start_sandbox'."
                    },
                    "width": { "type": "number", "description": "Initial logical width in dp for start_sandbox (default 1280)." },
                    "height": { "type": "number", "description": "Initial logical height in dp for start_sandbox (default 800)." },
                    "target": { "type": "string", "description": "Cargo target for action='launch', e.g. 'example:tactical_hud' or 'bin:my_app'." },
                    "package": { "type": "string", "description": "Optional Cargo package (-p) for action='launch'." },
                    "working_dir": { "type": "string", "description": "Optional Cargo workspace directory for action='launch'." },
                    "args": { "type": "array", "items": { "type": "string" }, "description": "Optional CLI arguments forwarded after `--`." },
                    "wait_secs": { "type": "integer", "description": "Timeout in seconds waiting for launched app to register (default 45)." },
                    "session_id": { "type": "string", "description": "Target session_id for stop_sandbox or stop_launch." }
                }
            }
        }),
        json!({
            "name": "vellum_inspect",
            "description": "Inspect the current frame of a live or sandboxed Vellum app: semantic A11yTree nodes, every captured rendered text span (exact logical bounds, font, color, truncation/clip/tofu flags), keyboard focus state, viewport/scale/insets, theme summary, GPU batching/atlas stats, app custom devtools_state, and pending human F12 feedback pins.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "session_id": { "type": "string", "description": "Optional session ID (auto-selects newest live app or active sandbox)." },
                    "include_draw_ops": { "type": "boolean", "default": false, "description": "Include per-op DrawList entries (SDF/Tex/FX/Custom)." },
                    "include_text": { "type": "boolean", "default": true, "description": "Include captured rendered text spans." },
                    "include_a11y": { "type": "boolean", "default": true, "description": "Include A11yTree nodes." },
                    "include_app_state": { "type": "boolean", "default": true, "description": "Include VellumApp::devtools_state() JSON." },
                    "max_draw_ops": { "type": "integer", "default": 150, "description": "Cap on returned draw_ops when include_draw_ops=true." }
                }
            }
        }),
        json!({
            "name": "vellum_screenshot",
            "description": "Capture an exact GPU-rendered PNG screenshot of the live or sandboxed Vellum app (zero OS screen-capture permissions required). Set annotate=true to overlay numbered Set-of-Marks badges (#1, #2, ...) that can be targeted directly in vellum_act(click_target='#3'). Returns an inline image plus metadata.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "session_id": { "type": "string" },
                    "annotate": { "type": "boolean", "default": false, "description": "Overlay numbered Set-of-Marks (#1..#N) boxes and return the mark table." },
                    "region": {
                        "type": "object",
                        "properties": {
                            "x": { "type": "number" },
                            "y": { "type": "number" },
                            "w": { "type": "number" },
                            "h": { "type": "number" }
                        },
                        "required": ["x", "y", "w", "h"],
                        "description": "Optional logical-dp crop region."
                    },
                    "max_dim": { "type": "integer", "description": "Optional maximum output dimension in pixels (downscales proportionally if larger)." },
                    "save_path": { "type": "string", "description": "Optional file path where the PNG will also be written." }
                }
            }
        }),
        json!({
            "name": "vellum_act",
            "description": "Drive one or more UI interactions against a live or sandboxed Vellum app and return an immediate state & pixel diff (focus changes, added/removed text, A11y mutations, pixel change ratio) so you immediately know whether an action worked or hit a dead control.",
            "inputSchema": {
                "type": "object",
                "required": ["steps"],
                "properties": {
                    "session_id": { "type": "string" },
                    "steps": {
                        "type": "array",
                        "description": "Ordered sequence of actions. Each object has `action`: click | click_target | right_click | double_click | hover | drag | scroll | type_text | press_key | focus | resize | set_insets | wait_frames | advance_time | app_command.",
                        "items": { "type": "object" }
                    },
                    "settle_frames": { "type": "integer", "default": 1, "description": "Number of frames to step after executing steps before diffing." },
                    "capture_diff": { "type": "boolean", "default": true, "description": "Measure before/after pixel change ratio." }
                }
            }
        }),
        json!({
            "name": "vellum_audit",
            "description": "Run Vellum's deterministic automated UX, layout, visual, accessibility, and performance audit on the current screen: detects viewport overflows, overlapping text/controls, horizontal clipping, truncation, missing glyph tofu (.notdef), real pixel-sampled WCAG 2.1 AA contrast failures (with OKLCH-suggested fixes), small mobile touch targets, A11y gaps, and GPU batching/atlas/jank issues. Returns a 0-100 health score.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "session_id": { "type": "string" },
                    "check_contrast": { "type": "boolean", "default": true },
                    "check_layout": { "type": "boolean", "default": true },
                    "check_tofu": { "type": "boolean", "default": true },
                    "check_touch_targets": { "type": "boolean", "default": true },
                    "check_a11y": { "type": "boolean", "default": true },
                    "check_perf": { "type": "boolean", "default": true }
                }
            }
        }),
        json!({
            "name": "vellum_pick",
            "description": "GPU X-Ray element inspector at logical coordinates (x, y): returns the exact rendered RGBA8/hex pixel, matching A11yNodes, matching rendered text spans, and every DrawList primitive (SDF/Tex/FX/Custom) stacked in Z-order under that point.",
            "inputSchema": {
                "type": "object",
                "required": ["x", "y"],
                "properties": {
                    "session_id": { "type": "string" },
                    "x": { "type": "number", "description": "Logical X coordinate in dp." },
                    "y": { "type": "number", "description": "Logical Y coordinate in dp." }
                }
            }
        }),
        json!({
            "name": "vellum_diff",
            "description": "Visual pixel-regression workflow: save a named RGBA8 baseline snapshot (action='save'), list baselines (action='list'), or compare the current frame against a saved baseline (action='compare') returning PSNR dB, MAE, mismatch ratio, max delta, and an inline magenta/crimson diff heatmap PNG.",
            "inputSchema": {
                "type": "object",
                "required": ["action"],
                "properties": {
                    "session_id": { "type": "string" },
                    "action": { "type": "string", "enum": ["save", "compare", "list"] },
                    "name": { "type": "string", "description": "Baseline name (required for save and compare)." },
                    "channel_tolerance": { "type": "integer", "default": 2, "description": "Per-channel tolerance (0..=255) for compare." },
                    "max_mismatched_ratio": { "type": "number", "default": 0.001, "description": "Allowed mismatched pixel ratio (0.0..=1.0) for pass/fail." },
                    "save_diff_path": { "type": "string", "description": "Optional path to write the diff heatmap PNG." }
                }
            }
        }),
        json!({
            "name": "vellum_theme",
            "description": "Inspect or hot-tune the live Vellum Theme without recompiling: read active tokens (action='get'), switch to any of 8 built-in presets (action='preset'), or live-patch palette/spacing/radii/typography fields (action='patch', accepting CSS '#RRGGBB'/'#RRGGBBAA' hex strings). Always returns a pasteable Rust snippet.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "session_id": { "type": "string" },
                    "action": { "type": "string", "enum": ["get", "preset", "patch"], "default": "get" },
                    "preset": {
                        "type": "string",
                        "description": "Preset name for action='preset': jarvis_overdrive, jarvis_calm, jarvis_ai_active, jarvis_elevated, velvet_dark, daylight_paper, obsidian_studio, high_contrast."
                    },
                    "patch": {
                        "type": "object",
                        "description": "Partial Theme JSON patch for action='patch', e.g. {\"palette\":{\"primary\":\"#14C8E0\",\"card\":\"#101822\"}}."
                    }
                }
            }
        }),
        json!({
            "name": "vellum_highlight",
            "description": "Bidirectional visual communication on a live Vellum window: draw labeled tactical HUD holo-brackets over specific rects (action='set') so the human immediately sees what you are referring to, clear highlights (action='clear'), or open the in-app F12 HUD / Pick Mode (action='toggle_overlay', inspect_mode=true) so the human can click a widget to pin feedback for you.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "session_id": { "type": "string" },
                    "action": { "type": "string", "enum": ["set", "clear", "toggle_overlay"], "default": "set" },
                    "highlights": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["rect", "label"],
                            "properties": {
                                "rect": {
                                    "type": "object",
                                    "required": ["x", "y", "w", "h"],
                                    "properties": {
                                        "x": { "type": "number" },
                                        "y": { "type": "number" },
                                        "w": { "type": "number" },
                                        "h": { "type": "number" }
                                    }
                                },
                                "label": { "type": "string" },
                                "tone": { "type": "string", "enum": ["primary", "warning", "danger", "success", "info"] }
                            }
                        }
                    },
                    "ttl_secs": { "type": "number", "description": "Optional auto-clear duration in seconds." },
                    "visible": { "type": "boolean", "description": "For toggle_overlay: show/hide floating DevTools HUD bar." },
                    "inspect_mode": { "type": "boolean", "description": "For toggle_overlay: enable/disable interactive human element picker." }
                }
            }
        }),
        json!({
            "name": "vellum_inbox",
            "description": "Read bidirectional events pushed from the live Vellum app: human-pinned widgets & feedback notes from F12 Pick Mode, app-emitted devtools_log entries, GPU/surface recovery errors, jank spikes, and theme changes.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "session_id": { "type": "string" },
                    "since_seq": { "type": "integer", "description": "Return only events with seq > since_seq." },
                    "limit": { "type": "integer", "default": 50 }
                }
            }
        }),
        json!({
            "name": "vellum_viewport_matrix",
            "description": "Sweep the Vellum app across multiple responsive viewports (defaults to Mobile 360x800, Tablet 768x1024, Desktop 1280x800), run the full layout/contrast/tofu/perf audit at each breakpoint, optionally capture screenshots, and restore the original viewport automatically.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "session_id": { "type": "string" },
                    "viewports": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["name", "width", "height"],
                            "properties": {
                                "name": { "type": "string" },
                                "width": { "type": "number" },
                                "height": { "type": "number" },
                                "scale_factor": { "type": "number", "default": 1.0 }
                            }
                        }
                    },
                    "audit": { "type": "boolean", "default": true },
                    "capture_screenshots": { "type": "boolean", "default": false },
                    "annotate": { "type": "boolean", "default": false }
                }
            }
        }),
        json!({
            "name": "vellum_record_test",
            "description": "Record real human or agent interactions inside a live Vellum app (action='start') and convert them into a clean, compilable pure-Rust vellum_test::HeadlessHarness + InputScript regression test (action='stop').",
            "inputSchema": {
                "type": "object",
                "required": ["action"],
                "properties": {
                    "session_id": { "type": "string" },
                    "action": { "type": "string", "enum": ["start", "stop", "status", "clear"] },
                    "test_name": { "type": "string", "default": "recorded_ui_flow", "description": "Rust test function name generated on stop." }
                }
            }
        }),
        json!({
            "name": "vellum_shader_check",
            "description": "Validate WGSL shader code in 100% safe Rust using naga: checks WGSL syntax/types, counts exact vertex->fragment inter-stage scalar components against Vellum's <= 30 budget (hard WebGL2/GLES3 max 31), compiles to WebGL2 GLSL ES 3.00, and detects ARM Mali S0032 unsafe inline arrays. Pass inline `source`, a `.wgsl` file `path`, or `builtins: true` to validate Vellum's sdf.wgsl, tex.wgsl, and fx.wgsl.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "source": { "type": "string", "description": "Inline WGSL shader source code." },
                    "name": { "type": "string", "description": "Optional label for inline shader diagnostics." },
                    "path": { "type": "string", "description": "Path to a `.wgsl` file on disk." },
                    "builtins": { "type": "boolean", "default": false, "description": "Validate Vellum's built-in sdf.wgsl, tex.wgsl, and fx.wgsl." }
                }
            }
        }),
        json!({
            "name": "vellum_telemetry",
            "description": "Return deep GPU and frame profiling telemetry from a Vellum app: PerfRing CPU/GPU p50/p95/max latencies, jank counts, SpatialBatcher draw-run merge ratio, DrawList byte footprint, TextureAtlas fill %, TextCacheStats hit rate/culls, and GPU adapter/backend info.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "session_id": { "type": "string" }
                }
            }
        }),
        json!({
            "name": "vellum_catalog",
            "description": "Query Vellum's live, code-backed design system & capabilities catalog: all 8 Theme presets with measured WCAG contrast ratios, all 18 FX shader modes, 5 SDF modes, all 61 CoreIcon names, widget primitives, responsive breakpoints, and framework invariants.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "section": {
                        "type": "string",
                        "enum": ["all", "themes", "fx_modes", "sdf_modes", "icons", "widgets", "invariants"],
                        "default": "all"
                    }
                }
            }
        }),
    ]
}

/// Dispatches an MCP `tools/call` invocation against `mgr`.
pub fn dispatch_tool(mgr: &mut SessionManager, name: &str, args: &Value) -> ToolCallOutput {
    match name {
        "vellum_sessions" => handle_sessions(mgr, args),
        "vellum_inspect" => handle_inspect(mgr, args),
        "vellum_screenshot" => handle_screenshot(mgr, args),
        "vellum_act" => handle_act(mgr, args),
        "vellum_audit" => handle_audit(mgr, args),
        "vellum_pick" => handle_pick(mgr, args),
        "vellum_diff" => handle_diff(mgr, args),
        "vellum_theme" => handle_theme(mgr, args),
        "vellum_highlight" => handle_highlight(mgr, args),
        "vellum_inbox" => handle_inbox(mgr, args),
        "vellum_viewport_matrix" => handle_viewport_matrix(mgr, args),
        "vellum_record_test" => handle_record_test(mgr, args),
        "vellum_shader_check" => handle_shader_check(args),
        "vellum_telemetry" => handle_telemetry(mgr, args),
        "vellum_catalog" => handle_catalog(args),
        other => ToolCallOutput::err(format!(
            "Unknown tool '{other}'. Call tools/list to see all 15 Vellum DevTools MCP tools."
        )),
    }
}

fn opt_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str)
}

fn opt_bool(args: &Value, key: &str, default: bool) -> bool {
    args.get(key).and_then(Value::as_bool).unwrap_or(default)
}

fn opt_f32(args: &Value, key: &str) -> Option<f32> {
    args.get(key).and_then(Value::as_f64).map(|v| v as f32)
}

fn opt_u32(args: &Value, key: &str) -> Option<u32> {
    args.get(key)
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
}

fn handle_sessions(mgr: &mut SessionManager, args: &Value) -> ToolCallOutput {
    let action = opt_str(args, "action").unwrap_or("list");
    match action {
        "list" => {
            let sessions = mgr.list_sessions();
            ToolCallOutput::json_ok(&json!({
                "count": sessions.len(),
                "sessions": sessions,
            }))
        }
        "start_sandbox" => {
            let showcase = opt_str(args, "showcase").unwrap_or("gallery");
            let w = opt_f32(args, "width");
            let h = opt_f32(args, "height");
            match mgr.start_sandbox(showcase, w, h) {
                Ok(summary) => ToolCallOutput::json_ok(&json!({
                    "started": true,
                    "session": summary,
                })),
                Err(e) => ToolCallOutput::err(e),
            }
        }
        "stop_sandbox" => {
            let Some(sid) = opt_str(args, "session_id") else {
                return ToolCallOutput::err("stop_sandbox requires `session_id`.");
            };
            match mgr.stop_sandbox(sid) {
                Ok(stopped) => ToolCallOutput::json_ok(&json!({
                    "session_id": sid,
                    "stopped": stopped,
                })),
                Err(e) => ToolCallOutput::err(e),
            }
        }
        "launch" => {
            let Some(target) = opt_str(args, "target") else {
                return ToolCallOutput::err(
                    "launch requires `target` (e.g. 'example:tactical_hud' or 'bin:my_app').",
                );
            };
            let package = opt_str(args, "package");
            let working_dir = opt_str(args, "working_dir");
            let wait_secs = args.get("wait_secs").and_then(Value::as_u64).unwrap_or(45);
            let extra_args: Vec<String> = args
                .get("args")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(ToString::to_string)
                        .collect()
                })
                .unwrap_or_default();
            match mgr.launch_cargo_app(target, package, working_dir, &extra_args, wait_secs) {
                Ok(summary) => ToolCallOutput::json_ok(&json!({
                    "launched": true,
                    "session": summary,
                })),
                Err(e) => ToolCallOutput::err(e),
            }
        }
        "stop_launch" => {
            let Some(sid) = opt_str(args, "session_id") else {
                return ToolCallOutput::err("stop_launch requires `session_id`.");
            };
            match mgr.stop_launched(sid) {
                Ok(stopped) => ToolCallOutput::json_ok(&json!({
                    "session_id": sid,
                    "stopped": stopped,
                })),
                Err(e) => ToolCallOutput::err(e),
            }
        }
        other => ToolCallOutput::err(format!(
            "Unknown vellum_sessions action '{other}'. Valid: list, start_sandbox, stop_sandbox, launch, stop_launch."
        )),
    }
}

fn handle_inspect(mgr: &mut SessionManager, args: &Value) -> ToolCallOutput {
    let cmd = DevCommand::Inspect {
        include_draw_ops: opt_bool(args, "include_draw_ops", false),
        include_text: opt_bool(args, "include_text", true),
        include_a11y: opt_bool(args, "include_a11y", true),
        include_app_state: opt_bool(args, "include_app_state", true),
        max_draw_ops: args
            .get("max_draw_ops")
            .and_then(Value::as_u64)
            .map(|v| (v as usize).min(500)),
    };
    match mgr.execute(opt_str(args, "session_id"), cmd) {
        Ok((sid, DevResult::Inspection(insp))) => ToolCallOutput::json_ok(&json!({
            "session_id": sid,
            "inspection": insp,
        })),
        Ok(_) => ToolCallOutput::err("Unexpected response type from Inspect"),
        Err(e) => ToolCallOutput::err(e),
    }
}

fn handle_screenshot(mgr: &mut SessionManager, args: &Value) -> ToolCallOutput {
    let region: Option<Rect> = match args.get("region") {
        Some(v) if !v.is_null() => match serde_json::from_value(v.clone()) {
            Ok(r) => Some(r),
            Err(e) => {
                return ToolCallOutput::err(format!(
                    "Invalid `region` object (expected {{x, y, w, h}}): {e}"
                ));
            }
        },
        _ => None,
    };
    let cmd = DevCommand::Screenshot {
        annotate: opt_bool(args, "annotate", false),
        region,
        max_dim: opt_u32(args, "max_dim"),
    };
    match mgr.execute(opt_str(args, "session_id"), cmd) {
        Ok((sid, DevResult::Screenshot(shot))) => {
            let saved_to = if let Some(path) = opt_str(args, "save_path") {
                match SessionManager::write_png_base64(Path::new(path), &shot.png_base64) {
                    Ok(p) => Some(p.display().to_string()),
                    Err(e) => return ToolCallOutput::err(e),
                }
            } else {
                None
            };
            let meta = json!({
                "session_id": sid,
                "width": shot.width,
                "height": shot.height,
                "logical_size": shot.logical_size,
                "scale_factor": shot.scale_factor,
                "mean_rgb": shot.mean_rgb,
                "saved_path": saved_to,
                "annotations": shot.annotations,
            });
            ToolCallOutput::json_with_image(&meta, shot.png_base64)
        }
        Ok(_) => ToolCallOutput::err("Unexpected response type from Screenshot"),
        Err(e) => ToolCallOutput::err(e),
    }
}

fn handle_act(mgr: &mut SessionManager, args: &Value) -> ToolCallOutput {
    let Some(steps_val) = args.get("steps") else {
        return ToolCallOutput::err("vellum_act requires a `steps` array.");
    };
    let steps: Vec<ActionStep> = match serde_json::from_value(steps_val.clone()) {
        Ok(s) => s,
        Err(e) => {
            return ToolCallOutput::err(format!(
                "Invalid `steps` payload: {e}. Example step: {{\"action\":\"click_target\",\"query\":\"Save\"}} or {{\"action\":\"press_key\",\"key\":\"Tab\"}}."
            ));
        }
    };
    let cmd = DevCommand::Act {
        steps,
        settle_frames: opt_u32(args, "settle_frames").unwrap_or(1),
        capture_diff: opt_bool(args, "capture_diff", true),
    };
    match mgr.execute(opt_str(args, "session_id"), cmd) {
        Ok((sid, DevResult::Act(diff))) => ToolCallOutput::json_ok(&json!({
            "session_id": sid,
            "diff": diff,
        })),
        Ok(_) => ToolCallOutput::err("Unexpected response type from Act"),
        Err(e) => ToolCallOutput::err(e),
    }
}

fn handle_audit(mgr: &mut SessionManager, args: &Value) -> ToolCallOutput {
    let cmd = DevCommand::Audit {
        check_contrast: opt_bool(args, "check_contrast", true),
        check_layout: opt_bool(args, "check_layout", true),
        check_tofu: opt_bool(args, "check_tofu", true),
        check_touch_targets: opt_bool(args, "check_touch_targets", true),
        check_a11y: opt_bool(args, "check_a11y", true),
        check_perf: opt_bool(args, "check_perf", true),
    };
    match mgr.execute(opt_str(args, "session_id"), cmd) {
        Ok((sid, DevResult::Audit(report))) => ToolCallOutput::json_ok(&json!({
            "session_id": sid,
            "audit": report,
        })),
        Ok(_) => ToolCallOutput::err("Unexpected response type from Audit"),
        Err(e) => ToolCallOutput::err(e),
    }
}

fn handle_pick(mgr: &mut SessionManager, args: &Value) -> ToolCallOutput {
    let (Some(x), Some(y)) = (opt_f32(args, "x"), opt_f32(args, "y")) else {
        return ToolCallOutput::err("vellum_pick requires numeric `x` and `y` logical coordinates.");
    };
    match mgr.execute(opt_str(args, "session_id"), DevCommand::Pick { x, y }) {
        Ok((sid, DevResult::Pick(pick))) => ToolCallOutput::json_ok(&json!({
            "session_id": sid,
            "pick": pick,
        })),
        Ok(_) => ToolCallOutput::err("Unexpected response type from Pick"),
        Err(e) => ToolCallOutput::err(e),
    }
}

fn handle_diff(mgr: &mut SessionManager, args: &Value) -> ToolCallOutput {
    let action = opt_str(args, "action").unwrap_or("list");
    let sid_opt = opt_str(args, "session_id");
    match action {
        "list" => ToolCallOutput::json_ok(&json!({
            "baselines": mgr.baseline_names(),
        })),
        "save" => {
            let Some(name) = opt_str(args, "name") else {
                return ToolCallOutput::err("vellum_diff(action='save') requires `name`.");
            };
            match mgr.save_baseline(sid_opt, name) {
                Ok((sid, w, h)) => ToolCallOutput::json_ok(&json!({
                    "session_id": sid,
                    "saved_baseline": name,
                    "width": w,
                    "height": h,
                })),
                Err(e) => ToolCallOutput::err(e),
            }
        }
        "compare" => {
            let Some(name) = opt_str(args, "name") else {
                return ToolCallOutput::err("vellum_diff(action='compare') requires `name`.");
            };
            let tol = opt_u32(args, "channel_tolerance").unwrap_or(2).min(255) as u8;
            let max_ratio = args
                .get("max_mismatched_ratio")
                .and_then(Value::as_f64)
                .unwrap_or(0.001)
                .clamp(0.0, 1.0);
            match mgr.compare_baseline(sid_opt, name, tol, max_ratio) {
                Ok((sid, mut summary)) => {
                    let png_b64 = summary.diff_png_base64.take();
                    let saved_diff = if let (Some(p), Some(b64)) =
                        (opt_str(args, "save_diff_path"), png_b64.as_deref())
                    {
                        match SessionManager::write_png_base64(Path::new(p), b64) {
                            Ok(path) => Some(path.display().to_string()),
                            Err(e) => return ToolCallOutput::err(e),
                        }
                    } else {
                        None
                    };
                    let val = json!({
                        "session_id": sid,
                        "diff": summary,
                        "saved_diff_path": saved_diff,
                    });
                    if let Some(b64) = png_b64 {
                        ToolCallOutput::json_with_image(&val, b64)
                    } else {
                        ToolCallOutput::json_ok(&val)
                    }
                }
                Err(e) => ToolCallOutput::err(e),
            }
        }
        other => ToolCallOutput::err(format!(
            "Unknown vellum_diff action '{other}'. Valid: save, compare, list."
        )),
    }
}

fn handle_theme(mgr: &mut SessionManager, args: &Value) -> ToolCallOutput {
    let action = opt_str(args, "action").unwrap_or("get");
    let cmd = match action {
        "get" => DevCommand::GetTheme,
        "preset" => {
            let Some(preset) = opt_str(args, "preset") else {
                return ToolCallOutput::err("vellum_theme(action='preset') requires `preset`.");
            };
            DevCommand::SetThemePreset {
                preset: preset.to_string(),
            }
        }
        "patch" => {
            let Some(patch) = args.get("patch") else {
                return ToolCallOutput::err("vellum_theme(action='patch') requires `patch` JSON object.");
            };
            DevCommand::PatchTheme {
                patch: patch.clone(),
            }
        }
        other => {
            return ToolCallOutput::err(format!(
                "Unknown vellum_theme action '{other}'. Valid: get, preset, patch."
            ));
        }
    };
    match mgr.execute(opt_str(args, "session_id"), cmd) {
        Ok((sid, DevResult::Theme(res))) => ToolCallOutput::json_ok(&json!({
            "session_id": sid,
            "summary": res.summary,
            "rust_snippet": res.rust_snippet,
            "theme": res.theme,
        })),
        Ok(_) => ToolCallOutput::err("Unexpected response type from Theme"),
        Err(e) => ToolCallOutput::err(e),
    }
}

fn handle_highlight(mgr: &mut SessionManager, args: &Value) -> ToolCallOutput {
    let action = opt_str(args, "action").unwrap_or("set");
    let cmd = match action {
        "set" => {
            let highlights: Vec<HighlightOverlay> = match args.get("highlights") {
                Some(v) => match serde_json::from_value(v.clone()) {
                    Ok(h) => h,
                    Err(e) => return ToolCallOutput::err(format!("Invalid `highlights`: {e}")),
                },
                None => {
                    return ToolCallOutput::err("vellum_highlight(action='set') requires `highlights`.");
                }
            };
            DevCommand::SetHighlights {
                highlights,
                ttl_secs: opt_f32(args, "ttl_secs"),
            }
        }
        "clear" => DevCommand::ClearHighlights,
        "toggle_overlay" => DevCommand::ToggleOverlay {
            visible: args.get("visible").and_then(Value::as_bool),
            inspect_mode: args.get("inspect_mode").and_then(Value::as_bool),
        },
        other => {
            return ToolCallOutput::err(format!(
                "Unknown vellum_highlight action '{other}'. Valid: set, clear, toggle_overlay."
            ));
        }
    };
    match mgr.execute(opt_str(args, "session_id"), cmd) {
        Ok((sid, res)) => ToolCallOutput::json_ok(&json!({
            "session_id": sid,
            "result": res,
        })),
        Err(e) => ToolCallOutput::err(e),
    }
}

fn handle_inbox(mgr: &mut SessionManager, args: &Value) -> ToolCallOutput {
    let cmd = DevCommand::DrainEvents {
        since_seq: args.get("since_seq").and_then(Value::as_u64),
        limit: args
            .get("limit")
            .and_then(Value::as_u64)
            .map(|v| v as usize),
    };
    match mgr.execute(opt_str(args, "session_id"), cmd) {
        Ok((sid, DevResult::Events { events, latest_seq })) => ToolCallOutput::json_ok(&json!({
            "session_id": sid,
            "count": events.len(),
            "latest_seq": latest_seq,
            "events": events,
        })),
        Ok(_) => ToolCallOutput::err("Unexpected response type from DrainEvents"),
        Err(e) => ToolCallOutput::err(e),
    }
}

fn handle_viewport_matrix(mgr: &mut SessionManager, args: &Value) -> ToolCallOutput {
    let viewports: Vec<ViewportSpec> = match args.get("viewports") {
        Some(v) if !v.is_null() => match serde_json::from_value(v.clone()) {
            Ok(vp) => vp,
            Err(e) => return ToolCallOutput::err(format!("Invalid `viewports`: {e}")),
        },
        _ => ViewportSpec::standard_responsive_set(),
    };
    let capture_screenshots = opt_bool(args, "capture_screenshots", false);
    let cmd = DevCommand::ViewportMatrix {
        viewports,
        audit: opt_bool(args, "audit", true),
        capture_screenshots,
        annotate: opt_bool(args, "annotate", false),
    };
    match mgr.execute(opt_str(args, "session_id"), cmd) {
        Ok((sid, DevResult::ViewportMatrix(mut mat))) => {
            let mut images: Vec<ToolContent> = Vec::new();
            for entry in &mut mat.entries {
                if let Some(ref mut shot) = entry.screenshot {
                    let b64 = std::mem::take(&mut shot.png_base64);
                    if !b64.is_empty() {
                        images.push(ToolContent::Image {
                            mime_type: "image/png".into(),
                            data_base64: b64,
                        });
                    }
                }
            }
            let summary = json!({
                "session_id": sid,
                "matrix": mat,
            });
            let text = serde_json::to_string_pretty(&summary).unwrap_or_else(|_| summary.to_string());
            let mut content = vec![ToolContent::Text(text)];
            content.extend(images);
            ToolCallOutput {
                content,
                is_error: false,
            }
        }
        Ok(_) => ToolCallOutput::err("Unexpected response type from ViewportMatrix"),
        Err(e) => ToolCallOutput::err(e),
    }
}

fn handle_record_test(mgr: &mut SessionManager, args: &Value) -> ToolCallOutput {
    let action_str = opt_str(args, "action").unwrap_or("status");
    let action = match action_str {
        "start" => RecordAction::Start,
        "stop" => RecordAction::Stop,
        "status" => RecordAction::Status,
        "clear" => RecordAction::Clear,
        other => {
            return ToolCallOutput::err(format!(
                "Unknown vellum_record_test action '{other}'. Valid: start, stop, status, clear."
            ));
        }
    };
    let cmd = DevCommand::RecordControl {
        action,
        test_name: opt_str(args, "test_name").map(ToString::to_string),
    };
    match mgr.execute(opt_str(args, "session_id"), cmd) {
        Ok((sid, DevResult::Record(rec))) => ToolCallOutput::json_ok(&json!({
            "session_id": sid,
            "record": rec,
        })),
        Ok(_) => ToolCallOutput::err("Unexpected response type from RecordControl"),
        Err(e) => ToolCallOutput::err(e),
    }
}

fn handle_shader_check(args: &Value) -> ToolCallOutput {
    if opt_bool(args, "builtins", false) {
        let reports = check_builtin_shaders();
        let all_pass = reports.iter().all(|r| {
            r.valid_wgsl && r.valid_webgl2_glsl && r.mali_s0032_safe && r.within_component_budget
        });
        return ToolCallOutput::json_ok(&json!({
            "all_passed": all_pass,
            "reports": reports,
        }));
    }
    if let Some(path) = opt_str(args, "path") {
        let src = match std::fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) => return ToolCallOutput::err(format!("Failed reading WGSL file '{path}': {e}")),
        };
        let report = check_wgsl_source(path, &src);
        let passed = report.valid_wgsl
            && report.valid_webgl2_glsl
            && report.mali_s0032_safe
            && report.within_component_budget;
        return ToolCallOutput::json_ok(&json!({
            "passed": passed,
            "report": report,
        }));
    }
    if let Some(src) = opt_str(args, "source") {
        let label = opt_str(args, "name").unwrap_or("inline.wgsl");
        let report = check_wgsl_source(label, src);
        let passed = report.valid_wgsl
            && report.valid_webgl2_glsl
            && report.mali_s0032_safe
            && report.within_component_budget;
        return ToolCallOutput::json_ok(&json!({
            "passed": passed,
            "report": report,
        }));
    }
    ToolCallOutput::err(
        "vellum_shader_check requires one of `builtins: true`, `path: \"...wgsl\"`, or inline `source`.",
    )
}

fn handle_telemetry(mgr: &mut SessionManager, args: &Value) -> ToolCallOutput {
    match mgr.execute(opt_str(args, "session_id"), DevCommand::Telemetry) {
        Ok((sid, DevResult::Telemetry(tel))) => ToolCallOutput::json_ok(&json!({
            "session_id": sid,
            "telemetry": tel,
        })),
        Ok(_) => ToolCallOutput::err("Unexpected response type from Telemetry"),
        Err(e) => ToolCallOutput::err(e),
    }
}

fn handle_catalog(args: &Value) -> ToolCallOutput {
    let section_str = opt_str(args, "section").unwrap_or("all");
    let section = match CatalogSection::parse(section_str) {
        Ok(s) => s,
        Err(e) => return ToolCallOutput::err(e),
    };
    let catalog = build_catalog(section);
    ToolCallOutput::json_ok(&json!(catalog))
}
