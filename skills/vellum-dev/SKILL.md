---
name: vellum-dev
description: Use when building, debugging, styling, profiling, or polishing any Vellum GUI application or custom WGSL pass — when you need live screenshots, semantic A11y/text inspection, GPU X-ray picking, live theme hot-tuning, human-pinned feedback from F12 DevTools, automated WCAG/layout/tofu audits, or WebGL2/Mali WGSL shader budget checks. Covers installing and connecting vellum-mcp, the bidirectional live app loop, headless sandbox iteration, and shader verification.
---

# Developing with Vellum DevTools & MCP (`vellum-mcp`)

## Install the tooling first

Before making blind GUI edits in a Vellum repo, ensure `vellum-mcp` (100% safe Rust, Linux/macOS/Windows) is installed and registered in your harness:

```bash
# Inside the Vellum repo:
cargo install --path crates/vellum-mcp

# Or from any downstream project depending on Vellum:
cargo install --git https://github.com/LeSplooch/Vellum vellum-mcp

# Verify GPU, built-in shaders, and active sessions:
vellum-mcp doctor
```

Print exact MCP registration config for your harness (Claude Code, Antigravity, Codex, Cursor, T3 Code):

```bash
vellum-mcp setup --client generic
```

No MCP support in your environment? Every capability is also exposed via CLI (`vellum-mcp sessions`, `inspect`, `screenshot`, `audit`, `pick`, `shader-check`, `sandbox`).

## Choosing your live loop

| Situation | How to connect |
| --- | --- |
| User already has a Vellum app open | Ask them to launch with `VELLUM_DEVTOOLS=1` (or enable `AppConfig::with_devtools(DevtoolsConfig::enabled())`), then call `vellum_sessions` |
| You need to launch the app/example yourself | Call `vellum_sessions(action="launch", target="example:tactical_hud")` (or `bin:<name>`) — injects `VELLUM_DEVTOOLS=1` with a stripped safe environment |
| No display server / quick framework verification | Call `vellum_sessions(action="start_sandbox", showcase="gallery"\|"dashboard"\|"studio_mixer")` for instant offscreen GPU rendering |

## Bidirectional workflow (AI <-> Human)

1. **Observe before editing:** Call `vellum_inspect` + `vellum_screenshot(annotate=true)` + `vellum_audit`. Never guess coordinates when `vellum_act` accepts semantic `#N` annotation marks, `A11yNode` labels, `FocusId`s, or rendered text substrings (`click_target`).
2. **Check the human inbox:** Call `vellum_inbox` regularly during interactive sessions. When the user presses **`F12`** (or `Ctrl+Shift+I`) in a live Vellum app, clicks **PICK**, and clicks any widget to attach a note, it arrives in `vellum_inbox` with exact bounds, `A11yNode`, captured text span, and pixel color.
3. **Point back at the live UI:** Call `vellum_highlight` to draw labeled Space-JARVIS holo-brackets directly on the user's running Vellum window when discussing specific regions or findings, or `vellum_highlight(open_picker=true)` to ask the user to click the widget they mean.
4. **Verify state transitions cleanly:** Every `vellum_act` call returns a state + pixel diff (`added_text`, `removed_text`, `focus_before` -> `focus_after`, `changed_a11y_labels`, `pixel_changed_ratio`). A `0.0` pixel delta + unchanged focus/text after a click flags a dead button immediately.
5. **Tune themes without recompiling:** Use `vellum_theme` (`get`, `preset`, `patch` with CSS `#RRGGBB` hex colors) to iterate live with the user, verify contrast with `vellum_audit`, then paste the returned `rust_snippet` into source.
6. **Lock fixes with regression tests:** Pair `vellum_diff` (`save` before -> `compare` after) with `vellum_record_test` (`start` -> reproduce flow -> `stop`) to emit a deterministic `vellum_test::HeadlessHarness` + `InputScript` Rust test.
7. **Always validate custom WGSL shaders:** Run `vellum_shader_check` on any new or edited `.wgsl` file to enforce Vellum's `<= 30` inter-stage scalar component budget (WebGL2/GLES3 hard limit 31) and zero ARM Mali `S0032` GLSL ES 3.00 array expressions.

## App instrumentation tips

Any `VellumApp` works out of the box (rendered text spans, draw ops, GPU X-ray, and offscreen screenshots require zero app edits). To make an app even better for AI collaboration:

- Push interactive controls into `ctx.a11y` (`A11yNode::new(FocusId::from_str("..."), A11yRole::Button, "Save", rect)`).
- Implement `VellumApp::devtools_state(&self)` to expose current route, selection, or domain counters as JSON.
- Implement `VellumApp::on_devtools_command(&mut self, cmd, args)` to expose deterministic state jumps (e.g. `"navigate"`, `"load_fixture"`).
- Call `ctx.devtools_log("info", "...")` to stream structured diagnostics into `vellum_inbox`.

For full tool names, parameter schemas, and CLI equivalents, read [reference/mcp-tools.md](reference/mcp-tools.md).
