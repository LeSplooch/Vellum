//! Cross-platform CLI for `vellum-mcp`: runs the MCP stdio server by default (`serve`),
//! plus direct developer/CI subcommands (`doctor`, `setup`, `sessions`, `inspect`,
//! `screenshot`, `audit`, `pick`, `inbox`, `shader-check`, `sandbox`, `catalog`).

use std::io::{self, BufReader};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::{Value, json};
use vellum::render::Renderer;
use vellum_devtools::{
    CatalogSection, DevCommand, DevResult, build_catalog, check_builtin_shaders, check_wgsl_source,
    discover_live_sessions,
};

use crate::EMBEDDED_SKILLS;
use crate::manager::SessionManager;
use crate::mcp::McpServer;

/// Dispatches CLI arguments for the `vellum-mcp` binary.
pub fn run_cli(args: &[String]) -> Result<ExitCode, String> {
    if args.is_empty() || args[0] == "serve" {
        let stdin = io::stdin();
        let stdout = io::stdout();
        let mut server = McpServer::new();
        server.run_stdio(BufReader::new(stdin.lock()), stdout.lock())?;
        return Ok(ExitCode::SUCCESS);
    }

    match args[0].as_str() {
        "-h" | "--help" | "help" => {
            print_help();
            Ok(ExitCode::SUCCESS)
        }
        "-V" | "--version" | "version" => {
            println!("vellum-mcp {}", env!("CARGO_PKG_VERSION"));
            Ok(ExitCode::SUCCESS)
        }
        "doctor" => cmd_doctor(&args[1..]),
        "setup" => cmd_setup(&args[1..]),
        "sessions" => cmd_sessions(),
        "inspect" => cmd_inspect(&args[1..]),
        "screenshot" => cmd_screenshot(&args[1..]),
        "audit" => cmd_audit(&args[1..]),
        "pick" => cmd_pick(&args[1..]),
        "inbox" => cmd_inbox(&args[1..]),
        "shader-check" => cmd_shader_check(&args[1..]),
        "sandbox" => cmd_sandbox(&args[1..]),
        "catalog" => cmd_catalog(&args[1..]),
        other => Err(format!(
            "Unknown subcommand '{other}'. Run `vellum-mcp --help` for usage."
        )),
    }
}

fn print_help() {
    println!(
        "vellum-mcp {} — 100% safe-Rust cross-platform MCP server & DevTools CLI for Vellum\n\
         \n\
         USAGE:\n\
           vellum-mcp [COMMAND] [OPTIONS]\n\
         \n\
         COMMANDS:\n\
           serve                         Run MCP JSON-RPC 2.0 server over stdio (default)\n\
           doctor [--json]               Verify GPU adapter, built-in shaders, and live sessions\n\
           setup [OPTIONS]               Print MCP registration config & optionally install Agent Skills\n\
             --client <claude|codex|antigravity|cursor|t3|generic>\n\
             --install-skills <dir>      Write embedded vellum-dev & vellum-ui-qa skills into <dir>\n\
           sessions                      List live authenticated Vellum apps (VELLUM_DEVTOOLS=1)\n\
           inspect [--session <id>] [--draw-ops]\n\
           screenshot [--session <id>] --out <file.png> [--annotate]\n\
           audit [--session <id>]        Run layout/WCAG/tofu/perf audit (exits 2 if errors > 0)\n\
           pick <x> <y> [--session <id>] GPU X-Ray hit test at logical (x, y)\n\
           inbox [--session <id>]        Read human F12 pins, console logs, and GPU alerts\n\
           shader-check [--builtins | <file.wgsl>]\n\
           sandbox <gallery|dashboard|studio_mixer> [--audit] [--screenshot <file.png>] [--annotate] [--width <dp>] [--height <dp>]\n\
           catalog [all|themes|fx_modes|sdf_modes|icons|widgets|invariants]\n\
           version                       Print version\n",
        env!("CARGO_PKG_VERSION")
    );
}

fn flag_value(args: &[String], flag: &str) -> Option<String> {
    let mut i = 0;
    while i < args.len() {
        if args[i] == flag {
            return args.get(i + 1).cloned();
        }
        if let Some(rest) = args[i].strip_prefix(&format!("{flag}=")) {
            return Some(rest.to_string());
        }
        i += 1;
    }
    None
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

fn cmd_doctor(args: &[String]) -> Result<ExitCode, String> {
    let json_mode = has_flag(args, "--json");
    let exe = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "vellum-mcp".into());
    let gpu_probe = match Renderer::new_headless(256) {
        Ok(r) => json!({ "ok": true, "format": format!("{:?}", r.format()) }),
        Err(e) => json!({ "ok": false, "error": e }),
    };
    let shader_reports = check_builtin_shaders();
    let shaders_ok = shader_reports.iter().all(|r| {
        r.valid_wgsl && r.valid_webgl2_glsl && r.mali_s0032_safe && r.within_component_budget
    });
    let live_sessions: Vec<_> = discover_live_sessions()
        .into_iter()
        .map(|m| m.to_summary())
        .collect();
    let runtime_dir = vellum_devtools::devtools_runtime_dir();

    let payload = json!({
        "version": env!("CARGO_PKG_VERSION"),
        "binary": exe,
        "safe_rust": true,
        "platform": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "runtime_dir": runtime_dir.display().to_string(),
        "gpu_headless": gpu_probe,
        "builtin_shaders_ok": shaders_ok,
        "builtin_shaders": shader_reports,
        "live_sessions_count": live_sessions.len(),
        "live_sessions": live_sessions,
        "embedded_skills": EMBEDDED_SKILLS.iter().map(|(p, _)| *p).collect::<Vec<_>>(),
    });

    if json_mode {
        println!(
            "{}",
            serde_json::to_string_pretty(&payload).unwrap_or_else(|_| payload.to_string())
        );
    } else {
        println!("Vellum DevTools Doctor (vellum-mcp {})", env!("CARGO_PKG_VERSION"));
        println!("  Binary:          {exe}");
        println!("  Platform:        {}/{}", std::env::consts::OS, std::env::consts::ARCH);
        println!("  Runtime dir:     {}", runtime_dir.display());
        println!(
            "  Headless GPU:    {}",
            if gpu_probe["ok"].as_bool().unwrap_or(false) {
                format!("OK ({})", gpu_probe["format"].as_str().unwrap_or("unknown"))
            } else {
                format!("FAIL ({})", gpu_probe["error"].as_str().unwrap_or("unknown"))
            }
        );
        println!(
            "  Built-in WGSL:   {} (sdf.wgsl, tex.wgsl, fx.wgsl: WebGL2 GLSL ES 3.00 + <=30 budget + Mali S0032)",
            if shaders_ok { "OK" } else { "FAIL" }
        );
        println!("  Live sessions:   {}", live_sessions.len());
        for s in &live_sessions {
            println!("    - {} [{}] ({})", s.session_id, s.app_title, s.addr);
        }
        println!("  Embedded skills: vellum-dev, vellum-ui-qa");
        println!("\nNext: run `vellum-mcp setup --client generic` to register the MCP server in your AI harness.");
    }

    if shaders_ok && gpu_probe["ok"].as_bool().unwrap_or(false) {
        Ok(ExitCode::SUCCESS)
    } else {
        Ok(ExitCode::from(2))
    }
}

fn cmd_setup(args: &[String]) -> Result<ExitCode, String> {
    let client = flag_value(args, "--client").unwrap_or_else(|| "generic".into());
    let exe = std::env::current_exe()
        .ok()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "vellum-mcp".into());

    if let Some(skills_dir) = flag_value(args, "--install-skills") {
        let base = PathBuf::from(&skills_dir);
        let written = install_embedded_skills(&base)?;
        println!("Installed {} Vellum skill file(s) into {}:", written.len(), base.display());
        for p in &written {
            println!("  - {}", p.display());
        }
        println!();
    }

    match client.to_ascii_lowercase().as_str() {
        "claude" | "claude-code" => {
            println!("# Claude Code — register Vellum MCP server:");
            println!("claude mcp add vellum -- \"{exe}\" serve");
            println!("\n# Or commit/use project-root .mcp.json:");
            print_mcp_json(&exe);
        }
        "codex" => {
            println!("# OpenAI Codex CLI — add to ~/.codex/config.toml:");
            println!("[mcp_servers.vellum]\ncommand = {exe:?}\nargs = [\"serve\"]");
        }
        "antigravity" => {
            println!("# Google Antigravity — add to your MCP server config:");
            print_mcp_json(&exe);
            println!("\n# Install Vellum Agent Skills:");
            println!("vellum-mcp setup --install-skills ~/.local/share/vellum-skills");
        }
        "t3" | "t3-code" => {
            println!("# T3 Code — register via t3_mcp_server_update:");
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "name": "vellum",
                    "command": exe,
                    "args": ["serve"]
                }))
                .unwrap()
            );
        }
        "cursor" | "windsurf" | "generic" => {
            println!("# Standard MCP JSON configuration (.mcp.json / mcp_config.json):");
            print_mcp_json(&exe);
            println!("\n# Launch any Vellum app with live DevTools enabled:");
            println!("VELLUM_DEVTOOLS=1 cargo run -p vellum --example tactical_hud");
            println!("\n# Install bundled Agent Skills (vellum-dev + vellum-ui-qa):");
            println!("vellum-mcp setup --install-skills <your-harness-skills-dir>");
        }
        other => {
            return Err(format!(
                "Unknown client '{other}'. Valid values: claude, codex, antigravity, cursor, t3, generic."
            ));
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// Writes all embedded Vellum skills (`vellum-dev` and `vellum-ui-qa`) cleanly into `dest_dir`.
pub fn install_embedded_skills(dest_dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    for &(rel, content) in EMBEDDED_SKILLS {
        let target = dest_dir.join(rel);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed creating {}: {e}", parent.display()))?;
        }
        std::fs::write(&target, content)
            .map_err(|e| format!("Failed writing {}: {e}", target.display()))?;
        out.push(target);
    }
    Ok(out)
}

fn print_mcp_json(exe: &str) {
    let cfg = json!({
        "mcpServers": {
            "vellum": {
                "command": exe,
                "args": ["serve"]
            }
        }
    });
    println!("{}", serde_json::to_string_pretty(&cfg).unwrap());
}

fn cmd_sessions() -> Result<ExitCode, String> {
    let mut mgr = SessionManager::new();
    let sessions = mgr.list_sessions();
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "count": sessions.len(),
            "sessions": sessions,
        }))
        .unwrap()
    );
    Ok(ExitCode::SUCCESS)
}

fn cmd_inspect(args: &[String]) -> Result<ExitCode, String> {
    let mut mgr = SessionManager::new();
    let session = flag_value(args, "--session");
    let include_draw_ops = has_flag(args, "--draw-ops");
    let (_, res) = mgr.execute(
        session.as_deref(),
        DevCommand::Inspect {
            include_draw_ops,
            include_text: true,
            include_a11y: true,
            include_app_state: true,
            max_draw_ops: Some(200),
        },
    )?;
    println!("{}", serde_json::to_string_pretty(&res).unwrap());
    Ok(ExitCode::SUCCESS)
}

fn cmd_screenshot(args: &[String]) -> Result<ExitCode, String> {
    let mut mgr = SessionManager::new();
    let session = flag_value(args, "--session");
    let out_path = flag_value(args, "--out")
        .ok_or_else(|| "screenshot requires `--out <path.png>`".to_string())?;
    let annotate = has_flag(args, "--annotate");
    let (_, res) = mgr.execute(
        session.as_deref(),
        DevCommand::Screenshot {
            annotate,
            region: None,
            max_dim: None,
        },
    )?;
    let DevResult::Screenshot(shot) = res else {
        return Err("Unexpected screenshot response".into());
    };
    let written = SessionManager::write_png_base64(Path::new(&out_path), &shot.png_base64)?;
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "saved_path": written.display().to_string(),
            "width": shot.width,
            "height": shot.height,
            "annotations": shot.annotations,
        }))
        .unwrap()
    );
    Ok(ExitCode::SUCCESS)
}

fn cmd_audit(args: &[String]) -> Result<ExitCode, String> {
    let mut mgr = SessionManager::new();
    let session = flag_value(args, "--session");
    let (_, res) = mgr.execute(
        session.as_deref(),
        DevCommand::Audit {
            check_contrast: true,
            check_layout: true,
            check_tofu: true,
            check_touch_targets: true,
            check_a11y: true,
            check_perf: true,
        },
    )?;
    let DevResult::Audit(report) = res else {
        return Err("Unexpected audit response".into());
    };
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
    if report.errors > 0 {
        Ok(ExitCode::from(2))
    } else {
        Ok(ExitCode::SUCCESS)
    }
}

fn cmd_pick(args: &[String]) -> Result<ExitCode, String> {
    if args.len() < 2 {
        return Err("pick requires `<x> <y>` logical coordinates".into());
    }
    let x: f32 = args[0]
        .parse()
        .map_err(|_| format!("Invalid x coordinate '{}'", args[0]))?;
    let y: f32 = args[1]
        .parse()
        .map_err(|_| format!("Invalid y coordinate '{}'", args[1]))?;
    let session = flag_value(&args[2..], "--session");
    let mut mgr = SessionManager::new();
    let (_, res) = mgr.execute(session.as_deref(), DevCommand::Pick { x, y })?;
    println!("{}", serde_json::to_string_pretty(&res).unwrap());
    Ok(ExitCode::SUCCESS)
}

fn cmd_inbox(args: &[String]) -> Result<ExitCode, String> {
    let session = flag_value(args, "--session");
    let mut mgr = SessionManager::new();
    let (_, res) = mgr.execute(
        session.as_deref(),
        DevCommand::DrainEvents {
            since_seq: None,
            limit: Some(100),
        },
    )?;
    println!("{}", serde_json::to_string_pretty(&res).unwrap());
    Ok(ExitCode::SUCCESS)
}

fn cmd_shader_check(args: &[String]) -> Result<ExitCode, String> {
    if args.is_empty() || has_flag(args, "--builtins") {
        let reports = check_builtin_shaders();
        let all_ok = reports.iter().all(|r| {
            r.valid_wgsl && r.valid_webgl2_glsl && r.mali_s0032_safe && r.within_component_budget
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "all_passed": all_ok,
                "reports": reports,
            }))
            .unwrap()
        );
        return Ok(if all_ok {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(2)
        });
    }
    let path = &args[0];
    let src = std::fs::read_to_string(path)
        .map_err(|e| format!("Failed reading WGSL file '{path}': {e}"))?;
    let report = check_wgsl_source(path, &src);
    let ok = report.valid_wgsl
        && report.valid_webgl2_glsl
        && report.mali_s0032_safe
        && report.within_component_budget;
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "passed": ok,
            "report": report,
        }))
        .unwrap()
    );
    Ok(if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(2)
    })
}

fn cmd_sandbox(args: &[String]) -> Result<ExitCode, String> {
    let showcase = args
        .first()
        .filter(|s| !s.starts_with("--"))
        .map(String::as_str)
        .unwrap_or("gallery");
    let width = flag_value(args, "--width").and_then(|s| s.parse::<f32>().ok());
    let height = flag_value(args, "--height").and_then(|s| s.parse::<f32>().ok());
    let do_audit = has_flag(args, "--audit");
    let annotate = has_flag(args, "--annotate");
    let shot_path = flag_value(args, "--screenshot");

    let mut mgr = SessionManager::new();
    let summary = mgr.start_sandbox(showcase, width, height)?;
    let sid = summary.session_id.clone();

    let mut out = json!({
        "session": summary,
    });
    let mut exit_code = ExitCode::SUCCESS;

    if let Some(ref p) = shot_path {
        let (_, res) = mgr.execute(
            Some(&sid),
            DevCommand::Screenshot {
                annotate,
                region: None,
                max_dim: None,
            },
        )?;
        if let DevResult::Screenshot(shot) = res {
            let written = SessionManager::write_png_base64(Path::new(p), &shot.png_base64)?;
            out["screenshot"] = json!({
                "saved_path": written.display().to_string(),
                "width": shot.width,
                "height": shot.height,
                "annotations_count": shot.annotations.len(),
            });
        }
    }

    if do_audit {
        let (_, res) = mgr.execute(
            Some(&sid),
            DevCommand::Audit {
                check_contrast: true,
                check_layout: true,
                check_tofu: true,
                check_touch_targets: true,
                check_a11y: true,
                check_perf: true,
            },
        )?;
        if let DevResult::Audit(report) = res {
            if report.errors > 0 {
                exit_code = ExitCode::from(2);
            }
            out["audit"] = serde_json::to_value(report).unwrap_or(Value::Null);
        }
    } else if shot_path.is_none() {
        let (_, res) = mgr.execute(
            Some(&sid),
            DevCommand::Inspect {
                include_draw_ops: false,
                include_text: true,
                include_a11y: true,
                include_app_state: true,
                max_draw_ops: None,
            },
        )?;
        out["inspection"] = serde_json::to_value(res).unwrap_or(Value::Null);
    }

    println!("{}", serde_json::to_string_pretty(&out).unwrap());
    Ok(exit_code)
}

fn cmd_catalog(args: &[String]) -> Result<ExitCode, String> {
    let section_str = args.first().map(String::as_str).unwrap_or("all");
    let section = CatalogSection::parse(section_str)?;
    let catalog = build_catalog(section);
    println!("{}", serde_json::to_string_pretty(&catalog).unwrap());
    Ok(ExitCode::SUCCESS)
}
