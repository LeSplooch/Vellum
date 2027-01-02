#![forbid(unsafe_code)]

use std::io::Cursor;

use serde_json::{Value, json};
use vellum_mcp::cli::install_embedded_skills;
use vellum_mcp::mcp::McpServer;

#[test]
fn mcp_server_full_protocol_all_tools_inline_images_and_framing() {
    let mut server = McpServer::new();

    // 1. Initialize handshake & tools/resources/prompts discovery.
    let init = server
        .handle_jsonrpc(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "protocolVersion": "2025-03-26" }
        }))
        .unwrap();
    assert_eq!(init["result"]["serverInfo"]["name"], "vellum-mcp");
    assert_eq!(init["result"]["protocolVersion"], "2025-03-26");

    // Notification without id produces no response.
    assert!(
        server
            .handle_jsonrpc(&json!({
                "jsonrpc": "2.0",
                "method": "notifications/initialized"
            }))
            .is_none()
    );

    let list = server
        .handle_jsonrpc(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }))
        .unwrap();
    let tools = list["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 15, "expected all 15 Vellum MCP tools");

    let resources = server
        .handle_jsonrpc(&json!({ "jsonrpc": "2.0", "id": 3, "method": "resources/list" }))
        .unwrap();
    assert_eq!(resources["result"]["resources"].as_array().unwrap().len(), 6);

    let read_res = server
        .handle_jsonrpc(&json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "resources/read",
            "params": { "uri": "vellum://catalog/themes" }
        }))
        .unwrap();
    assert!(
        read_res["result"]["contents"][0]["text"]
            .as_str()
            .unwrap()
            .contains("jarvis_overdrive")
    );

    let prompts = server
        .handle_jsonrpc(&json!({ "jsonrpc": "2.0", "id": 5, "method": "prompts/list" }))
        .unwrap();
    assert_eq!(prompts["result"]["prompts"].as_array().unwrap().len(), 4);

    let prompt_get = server
        .handle_jsonrpc(&json!({
            "jsonrpc": "2.0",
            "id": 6,
            "method": "prompts/get",
            "params": { "name": "audit-live-ui" }
        }))
        .unwrap();
    assert!(
        prompt_get["result"]["messages"][0]["content"]["text"]
            .as_str()
            .unwrap()
            .contains("vellum_viewport_matrix")
    );

    // 2. Start an instant GPU headless GalleryApp sandbox.
    let start = call_tool(
        &mut server,
        "vellum_sessions",
        json!({ "action": "start_sandbox", "showcase": "gallery", "width": 1024, "height": 720 }),
    );
    assert_eq!(start["isError"], false);
    let started_body: Value =
        serde_json::from_str(start["content"][0]["text"].as_str().unwrap()).unwrap();
    let sid = started_body["session"]["session_id"]
        .as_str()
        .unwrap()
        .to_string();

    // 3. Inspect returns A11y nodes, captured text spans, and GalleryApp custom devtools_state.
    let insp = call_tool(&mut server, "vellum_inspect", json!({ "session_id": sid }));
    assert_eq!(insp["isError"], false);
    let insp_val: Value =
        serde_json::from_str(insp["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(insp_val["inspection"]["app_state"]["app"], "GalleryApp");
    assert!(!insp_val["inspection"]["a11y_nodes"].as_array().unwrap().is_empty());
    assert!(!insp_val["inspection"]["captured_text"].as_array().unwrap().is_empty());

    // 4. Annotated screenshot returns BOTH metadata JSON AND an inline MCP image/png content block!
    let shot = call_tool(
        &mut server,
        "vellum_screenshot",
        json!({ "session_id": sid, "annotate": true }),
    );
    assert_eq!(shot["isError"], false);
    let content_arr = shot["content"].as_array().unwrap();
    assert_eq!(content_arr.len(), 2);
    assert_eq!(content_arr[1]["type"], "image");
    assert_eq!(content_arr[1]["mimeType"], "image/png");
    assert!(content_arr[1]["data"].as_str().unwrap().len() > 200);

    // 5. Save baseline -> run GalleryApp devtools command to switch theme -> compare diff heatmap!
    let save_base = call_tool(
        &mut server,
        "vellum_diff",
        json!({ "session_id": sid, "action": "save", "name": "before_light" }),
    );
    assert_eq!(save_base["isError"], false);

    let act_res = call_tool(
        &mut server,
        "vellum_act",
        json!({
            "session_id": sid,
            "steps": [
                { "action": "app_command", "name": "set_preset", "args": { "preset": "daylight_paper" } }
            ],
            "settle_frames": 2
        }),
    );
    assert_eq!(act_res["isError"], false);
    let act_body: Value =
        serde_json::from_str(act_res["content"][0]["text"].as_str().unwrap()).unwrap();
    assert!(act_body["diff"]["pixel_changed_ratio"].as_f64().unwrap() > 0.25);

    let cmp_res = call_tool(
        &mut server,
        "vellum_diff",
        json!({ "session_id": sid, "action": "compare", "name": "before_light" }),
    );
    assert_eq!(cmp_res["isError"], false);
    assert_eq!(cmp_res["content"][1]["type"], "image");
    assert_eq!(cmp_res["content"][1]["mimeType"], "image/png");

    // 6. Automated UX/WCAG/Layout/Tofu/Perf audit + GPU X-Ray Pick + Telemetry + Shader Check + Catalog.
    let audit = call_tool(&mut server, "vellum_audit", json!({ "session_id": sid }));
    assert_eq!(audit["isError"], false);

    let pick = call_tool(
        &mut server,
        "vellum_pick",
        json!({ "session_id": sid, "x": 120.0, "y": 120.0 }),
    );
    assert_eq!(pick["isError"], false);

    let telemetry = call_tool(&mut server, "vellum_telemetry", json!({ "session_id": sid }));
    assert_eq!(telemetry["isError"], false);

    let shaders = call_tool(&mut server, "vellum_shader_check", json!({ "builtins": true }));
    assert_eq!(shaders["isError"], false);
    let shader_body: Value =
        serde_json::from_str(shaders["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(shader_body["all_passed"], true);

    let catalog = call_tool(&mut server, "vellum_catalog", json!({ "section": "fx_modes" }));
    assert_eq!(catalog["isError"], false);

    // 7. Verify BOTH newline-delimited and Content-Length stdio framing over `run_stdio`.
    let msg1 = r#"{"jsonrpc":"2.0","id":10,"method":"ping"}"#;
    let msg2 = r#"{"jsonrpc":"2.0","id":11,"method":"ping"}"#;
    let framed_input = format!(
        "{msg1}\nContent-Length: {}\r\n\r\n{msg2}",
        msg2.len()
    );
    let mut out_buf = Vec::new();
    server
        .run_stdio(Cursor::new(framed_input.as_bytes()), &mut out_buf)
        .unwrap();
    let out_str = String::from_utf8(out_buf).unwrap();
    assert!(out_str.contains("\"id\":10"));
    assert!(out_str.contains("Content-Length:"));
    assert!(out_str.contains("\"id\":11"));

    // 8. Embedded Agent Skills installer writes all 3 files cleanly.
    let tmp_skills = std::env::temp_dir().join(format!(
        "vellum-mcp-skills-test-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_skills);
    let written = install_embedded_skills(&tmp_skills).unwrap();
    assert_eq!(written.len(), 3);
    assert!(tmp_skills.join("vellum-dev/SKILL.md").exists());
    assert!(tmp_skills.join("vellum-dev/reference/mcp-tools.md").exists());
    assert!(tmp_skills.join("vellum-ui-qa/SKILL.md").exists());
    let _ = std::fs::remove_dir_all(&tmp_skills);
}

fn call_tool(server: &mut McpServer, name: &str, args: Value) -> Value {
    let resp = server
        .handle_jsonrpc(&json!({
            "jsonrpc": "2.0",
            "id": 99,
            "method": "tools/call",
            "params": {
                "name": name,
                "arguments": args
            }
        }))
        .unwrap();
    assert!(
        resp.get("error").is_none(),
        "JSON-RPC error calling {name}: {resp}"
    );
    resp["result"].clone()
}
