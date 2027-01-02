//! 100% safe-Rust Model Context Protocol (MCP) JSON-RPC 2.0 stdio server supporting
//! Tools, Resources, Prompts, and both newline-delimited and Content-Length framing.

use std::io::{BufRead, Write};

use serde_json::{Value, json};
use vellum_devtools::{CatalogSection, build_catalog};

use crate::manager::SessionManager;
use crate::tools::{dispatch_tool, tool_definitions};

const SUPPORTED_PROTOCOL_VERSION: &str = "2025-03-26";

/// Stateful MCP JSON-RPC 2.0 server backed by [`SessionManager`].
pub struct McpServer {
    pub sessions: SessionManager,
}

impl Default for McpServer {
    fn default() -> Self {
        Self::new()
    }
}

impl McpServer {
    pub fn new() -> Self {
        Self {
            sessions: SessionManager::new(),
        }
    }

    /// Runs the MCP JSON-RPC stdio event loop until EOF on `reader`.
    pub fn run_stdio<R: BufRead, W: Write>(&mut self, mut reader: R, mut writer: W) -> Result<(), String> {
        while let Some((raw_msg, framed_with_headers)) = read_next_message(&mut reader)? {
            let trimmed = raw_msg.trim();
            if trimmed.is_empty() {
                continue;
            }
            let req: Value = match serde_json::from_str(trimmed) {
                Ok(v) => v,
                Err(e) => {
                    let err_resp = json!({
                        "jsonrpc": "2.0",
                        "id": Value::Null,
                        "error": {
                            "code": -32700,
                            "message": format!("Parse error: {e}")
                        }
                    });
                    write_message(&mut writer, &err_resp, framed_with_headers)?;
                    continue;
                }
            };

            if let Some(resp) = self.handle_jsonrpc(&req) {
                write_message(&mut writer, &resp, framed_with_headers)?;
            }
        }
        Ok(())
    }

    /// Handles a single parsed JSON-RPC 2.0 request/notification value.
    /// Returns `None` for notifications (messages without an `"id"` field).
    pub fn handle_jsonrpc(&mut self, req: &Value) -> Option<Value> {
        let id = req.get("id").cloned();
        let method = req.get("method").and_then(Value::as_str).unwrap_or("");
        let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

        // Notifications carry no `id` and expect no reply.
        let id = match id {
            Some(v) if !v.is_null() || method == "initialize" => v,
            _ => return None,
        };

        let result: Result<Value, (i64, String)> = match method {
            "initialize" => {
                let client_proto = params
                    .get("protocolVersion")
                    .and_then(Value::as_str)
                    .unwrap_or(SUPPORTED_PROTOCOL_VERSION);
                let negotiated = if client_proto == "2024-11-05" || client_proto == "2025-03-26" {
                    client_proto
                } else {
                    SUPPORTED_PROTOCOL_VERSION
                };
                Ok(json!({
                    "protocolVersion": negotiated,
                    "capabilities": {
                        "tools": { "listChanged": false },
                        "resources": { "subscribe": false, "listChanged": false },
                        "prompts": { "listChanged": false }
                    },
                    "serverInfo": {
                        "name": "vellum-mcp",
                        "version": env!("CARGO_PKG_VERSION")
                    },
                    "instructions": "Vellum DevTools MCP server: inspect live Vellum apps (VELLUM_DEVTOOLS=1) or instant headless GPU showcase sandboxes, take Set-of-Marks annotated screenshots, drive semantic UI interactions with state+pixel diffs, run WCAG/layout/tofu/perf audits, GPU X-ray pick, live-tune themes, paint live HUD highlights for the human, read F12 human feedback pins, generate Rust vellum-test repros, and check WGSL/WebGL2/Mali shader budgets."
                }))
            }
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tool_definitions() })),
            "tools/call" => {
                let tool_name = params
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let tool_args = params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let out = dispatch_tool(&mut self.sessions, tool_name, &tool_args);
                Ok(json!({
                    "content": out.content.iter().map(|c| c.to_json()).collect::<Vec<_>>(),
                    "isError": out.is_error,
                }))
            }
            "resources/list" => Ok(json!({ "resources": resource_definitions() })),
            "resources/read" => {
                let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
                self.read_resource(uri)
            }
            "prompts/list" => Ok(json!({ "prompts": prompt_definitions() })),
            "prompts/get" => {
                let name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                get_prompt(name, &args)
            }
            other => Err((-32601, format!("Method not found: '{other}'"))),
        };

        Some(match result {
            Ok(res) => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": res,
            }),
            Err((code, message)) => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {
                    "code": code,
                    "message": message,
                }
            }),
        })
    }

    fn read_resource(&mut self, uri: &str) -> Result<Value, (i64, String)> {
        let payload = match uri {
            "vellum://sessions" => json!({
                "sessions": self.sessions.list_sessions(),
            }),
            "vellum://catalog/themes" => json!(build_catalog(CatalogSection::Themes)),
            "vellum://catalog/fx" => json!(build_catalog(CatalogSection::FxModes)),
            "vellum://catalog/icons" => json!(build_catalog(CatalogSection::Icons)),
            "vellum://catalog/widgets" => json!(build_catalog(CatalogSection::Widgets)),
            "vellum://invariants" => json!(build_catalog(CatalogSection::Invariants)),
            other => {
                return Err((-32602, format!("Unknown Vellum resource URI: '{other}'")));
            }
        };
        let text = serde_json::to_string_pretty(&payload).unwrap_or_else(|_| payload.to_string());
        Ok(json!({
            "contents": [{
                "uri": uri,
                "mimeType": "application/json",
                "text": text,
            }]
        }))
    }
}

fn resource_definitions() -> Vec<Value> {
    vec![
        json!({
            "uri": "vellum://sessions",
            "name": "Active Vellum DevTools Sessions",
            "description": "Live authenticated Vellum apps and in-process headless GPU sandboxes.",
            "mimeType": "application/json"
        }),
        json!({
            "uri": "vellum://catalog/themes",
            "name": "Vellum Theme Presets Catalog",
            "description": "All 8 built-in Vellum themes with hex tokens and measured WCAG contrast ratios.",
            "mimeType": "application/json"
        }),
        json!({
            "uri": "vellum://catalog/fx",
            "name": "Vellum 18-Mode FX Shader Catalog",
            "description": "All 18 built-in fx.wgsl modes, parameter layouts, and primary usages.",
            "mimeType": "application/json"
        }),
        json!({
            "uri": "vellum://catalog/icons",
            "name": "Vellum CoreIcon Catalog",
            "description": "All 61 built-in SDF CoreIcon identifiers.",
            "mimeType": "application/json"
        }),
        json!({
            "uri": "vellum://catalog/widgets",
            "name": "Vellum Widget Primitives Catalog",
            "description": "All vellum-widgets primitives organized by module.",
            "mimeType": "application/json"
        }),
        json!({
            "uri": "vellum://invariants",
            "name": "Vellum Engineering Invariants",
            "description": "Critical architectural invariants (30-component shader budget, zero hardcoded widget colors, WASM-clean core, Windows GL isolation).",
            "mimeType": "application/json"
        }),
    ]
}

fn prompt_definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "audit-live-ui",
            "description": "Run a comprehensive visual, responsive, WCAG contrast, tofu, and interaction audit on a running Vellum app or showcase sandbox.",
            "arguments": [
                { "name": "session_id", "description": "Optional live or sandbox session_id", "required": false }
            ]
        }),
        json!({
            "name": "tune-theme-live",
            "description": "Collaborate interactively with the user to live-tune Vellum theme tokens, verify WCAG contrast, and output pasteable Rust theme code.",
            "arguments": [
                { "name": "direction", "description": "Desired visual mood or palette direction", "required": false }
            ]
        }),
        json!({
            "name": "record-repro-test",
            "description": "Guide the user to reproduce a UI flow in a live Vellum app with recording enabled and generate a deterministic vellum-test Rust regression test.",
            "arguments": [
                { "name": "test_name", "description": "Target Rust test function name", "required": false }
            ]
        }),
        json!({
            "name": "verify-shader-budget",
            "description": "Validate custom or built-in Vellum WGSL shaders for WebGL2/GLES3 30-component inter-stage budget and ARM Mali S0032 safety.",
            "arguments": [
                { "name": "path", "description": "Optional path to a .wgsl shader file (omit to check built-ins)", "required": false }
            ]
        }),
    ]
}

fn get_prompt(name: &str, args: &Value) -> Result<Value, (i64, String)> {
    let text = match name {
        "audit-live-ui" => {
            let sid = args.get("session_id").and_then(Value::as_str).unwrap_or("(auto)");
            format!(
                "Audit Vellum session {sid}:\n\
                 1. Call vellum_sessions to confirm the target session (or start a sandbox).\n\
                 2. Call vellum_inbox to read any human F12 feedback pins or GPU errors.\n\
                 3. Call vellum_viewport_matrix (360x800, 768x1024, 1280x800, audit=true).\n\
                 4. Call vellum_screenshot(annotate=true) and visually verify hierarchy & spacing.\n\
                 5. Exercise primary interactive controls with vellum_act and inspect ActionDiff for dead buttons.\n\
                 6. Report every Error/Warning with exact rect, contrast/layout fix, and highlight critical items with vellum_highlight."
            )
        }
        "tune-theme-live" => {
            let dir = args
                .get("direction")
                .and_then(Value::as_str)
                .unwrap_or("improved clarity and polish");
            format!(
                "Live-tune the Vellum theme toward: {dir}.\n\
                 1. Inspect current tokens via vellum_theme(action='get') and baseline screenshot via vellum_diff(action='save', name='pre_theme').\n\
                 2. Apply incremental patches with vellum_theme(action='patch', patch=...) using hex colors.\n\
                 3. Run vellum_audit(check_contrast=true) after each adjustment to guarantee WCAG AA contrast.\n\
                 4. Compare before/after with vellum_diff(action='compare', name='pre_theme') and return the generated rust_snippet."
            )
        }
        "record-repro-test" => {
            let test_name = args
                .get("test_name")
                .and_then(Value::as_str)
                .unwrap_or("recorded_ui_repro");
            format!(
                "Record a deterministic Vellum regression test named `{test_name}`:\n\
                 1. Call vellum_record_test(action='start').\n\
                 2. Optionally open the F12 HUD via vellum_highlight(action='toggle_overlay', visible=true) so the human can see REC active.\n\
                 3. Either let the human reproduce the flow or drive it via vellum_act.\n\
                 4. Call vellum_record_test(action='stop', test_name='{test_name}') and integrate the generated vellum_test::HeadlessHarness test."
            )
        }
        "verify-shader-budget" => {
            if let Some(p) = args.get("path").and_then(Value::as_str) {
                format!(
                    "Run vellum_shader_check(path='{p}') and verify valid_wgsl, valid_webgl2_glsl, \
                     mali_s0032_safe, and within_component_budget (<= 30 components, hard WebGL2 max 31). \
                     Fix any reported diagnostics."
                )
            } else {
                "Run vellum_shader_check(builtins=true) to verify Vellum's sdf.wgsl, tex.wgsl, and fx.wgsl \
                 satisfy WebGL2 GLSL ES 3.00 compilation, <= 30 inter-stage scalar components, and zero ARM Mali S0032 array issues."
                    .into()
            }
        }
        other => return Err((-32602, format!("Unknown prompt '{other}'"))),
    };

    Ok(json!({
        "description": format!("Vellum DevTools workflow prompt: {name}"),
        "messages": [{
            "role": "user",
            "content": {
                "type": "text",
                "text": text
            }
        }]
    }))
}

/// Reads either a newline-delimited JSON-RPC message OR an LSP-style `Content-Length:` framed message.
fn read_next_message<R: BufRead>(reader: &mut R) -> Result<Option<(String, bool)>, String> {
    loop {
        let mut line = String::new();
        let n = reader
            .read_line(&mut line)
            .map_err(|e| format!("Failed reading MCP stdin: {e}"))?;
        if n == 0 {
            return Ok(None);
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = trimmed
            .strip_prefix("Content-Length:")
            .or_else(|| trimmed.strip_prefix("content-length:"))
        {
            let content_len: usize = rest
                .trim()
                .parse()
                .map_err(|e| format!("Invalid Content-Length header '{trimmed}': {e}"))?;
            if content_len > 32 * 1024 * 1024 {
                return Err(format!("MCP message too large ({content_len} bytes)"));
            }
            // Consume remaining headers until blank line.
            loop {
                let mut hdr = String::new();
                let hn = reader
                    .read_line(&mut hdr)
                    .map_err(|e| format!("Failed reading MCP headers: {e}"))?;
                if hn == 0 || hdr.trim().is_empty() {
                    break;
                }
            }
            let mut body = vec![0u8; content_len];
            reader
                .read_exact(&mut body)
                .map_err(|e| format!("Failed reading MCP framed body: {e}"))?;
            let text = String::from_utf8(body)
                .map_err(|e| format!("Non-UTF-8 MCP message body: {e}"))?;
            return Ok(Some((text, true)));
        }
        return Ok(Some((trimmed.to_string(), false)));
    }
}

fn write_message<W: Write>(
    writer: &mut W,
    val: &Value,
    framed_with_headers: bool,
) -> Result<(), String> {
    let encoded = serde_json::to_string(val).map_err(|e| format!("JSON serialize error: {e}"))?;
    if framed_with_headers {
        write!(
            writer,
            "Content-Length: {}\r\n\r\n{}",
            encoded.len(),
            encoded
        )
        .map_err(|e| format!("MCP stdout write error: {e}"))?;
    } else {
        writeln!(writer, "{encoded}").map_err(|e| format!("MCP stdout write error: {e}"))?;
    }
    writer
        .flush()
        .map_err(|e| format!("MCP stdout flush error: {e}"))
}
