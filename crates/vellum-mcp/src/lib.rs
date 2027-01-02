#![forbid(unsafe_code)]
//! `vellum-mcp` — 100% safe-Rust cross-platform Model Context Protocol (MCP) server,
//! standalone CLI, built-in headless GPU showcase sandbox, and agent setup/doctor binary
//! for the Vellum GPU UI framework.

pub mod cli;
pub mod manager;
pub mod mcp;
pub mod tools;

/// Embedded Agent Skills shipped directly inside the `vellum-mcp` binary so
/// `vellum-mcp setup --install-skills <dir>` works cleanly from any repository.
pub const EMBEDDED_SKILLS: &[(&str, &str)] = &[
    (
        "vellum-dev/SKILL.md",
        include_str!("../../../skills/vellum-dev/SKILL.md"),
    ),
    (
        "vellum-dev/reference/mcp-tools.md",
        include_str!("../../../skills/vellum-dev/reference/mcp-tools.md"),
    ),
    (
        "vellum-ui-qa/SKILL.md",
        include_str!("../../../skills/vellum-ui-qa/SKILL.md"),
    ),
];
