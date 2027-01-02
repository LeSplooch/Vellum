# Working with Vellum (Instructions for AI Agents)

## First step: install Vellum DevTools, MCP & Agent Skills

Do not build, style, or debug Vellum UIs blind. Vellum ships **100% safe-Rust, cross-platform AI DevTools** (`vellum-mcp` + embedded live bridge + bundled Agent Skills) giving you live GPU screenshots with Set-of-Marks overlays, semantic `A11yTree` + rendered text introspection, GPU X-ray picking, automated layout/WCAG/tofu/perf audits, live theme hot-tuning, bidirectional `F12` human-to-AI pinning, repro-to-Rust test generation, and WGSL/WebGL2/Mali shader validation.

Install and verify `vellum-mcp` before making UI or shader changes (if `vellum-mcp` is not already in `PATH` and connected to your harness):

```bash
cargo install --path crates/vellum-mcp
vellum-mcp doctor
vellum-mcp setup --client generic --install-skills <your-skills-dir>
```

- **MCP server:** `.mcp.json` at the repo root registers `vellum-mcp serve`. Run `vellum-mcp setup --client <claude|codex|antigravity|cursor|t3|generic>` for harness-specific registration commands.
- **Bundled Agent Skills:** Read [skills/vellum-dev/SKILL.md](skills/vellum-dev/SKILL.md) for the live DevTools workflow and [skills/vellum-ui-qa/SKILL.md](skills/vellum-ui-qa/SKILL.md) before calling UI work done.
- **Live app loop:** Launch any Vellum app or example with `VELLUM_DEVTOOLS=1` (e.g. `VELLUM_DEVTOOLS=1 cargo run -p vellum --example tactical_hud`) or use `vellum_sessions(action="start_sandbox")` for instant offscreen GPU sandboxes. No MCP in your harness? Run the same commands directly via CLI (`vellum-mcp audit`, `sandbox`, `screenshot`, `shader-check`). See [docs/devtools.md](docs/devtools.md).

## Upstream framework improvements and fixes

Vellum is free software under **GPLv2+ (`GPL-2.0-or-later`)** so framework improvements stay shared rather than fragmenting across private patches and downstream workarounds.

- **Upstream general improvements to `https://github.com/LeSplooch/Vellum`:** Whenever you fix a Vellum bug (rendering, batching, layout, text shaping, widgets, platform bridges, runtime recovery) or add a reusable capability (widget, GPU FX mode, theme token, platform hook, public API), implement it cleanly in Vellum and upstream it via a focused pull request instead of working around it in downstream app code or keeping silent local patches.
- **Keep app-specific code out of Vellum:** Domain logic, product branding, proprietary names, personal paths, credentials, and app-only layouts belong in the consuming application — never in Vellum crates.
- **Ask the human before publishing:** Before creating a public fork, pushing a branch, or opening a public PR or issue on `LeSplooch/Vellum`, scrub all downstream/proprietary details, verify the checks below pass, and get explicit confirmation from the user.
- **If you are working inside a downstream repo** (using Vellum as a Cargo/git/path dependency) and cannot open an upstream PR immediately, do not silently bury a workaround: explicitly report the Vellum bug or reusable enhancement to the user with the exact Vellum crate/symbol and offer to open an upstream PR or issue.

## Default UI theme (only when no artistic direction is specified)

`Theme::default()` (and `Theme::for_scheme(ColorScheme::Dark)`) returns **`Theme::jarvis_overdrive()`** — the Space-JARVIS MK-IV / Tiberius HUD theme. `Runner`, `HeadlessRunner`, `run_overlay`, and `HeadlessHarness::new` all start from it.

- **Only apply this default when no artistic direction, brand palette, or existing visual system is given.** Never override an existing product's theme or a user-specified aesthetic; instead, set `*ctx.theme` in `VellumApp::init` to `Theme::daylight_paper()`, `Theme::obsidian_studio()`, `Theme::velvet_dark()`, `Theme::high_contrast()`, or custom tokens.
- **Jarvis HUD toolkit:** Sibling moods `Theme::jarvis_calm()`, `Theme::jarvis_ai_active()`, and `Theme::jarvis_elevated()` live in [crates/vellum-theme/src/presets.rs](crates/vellum-theme/src/presets.rs) and morph smoothly via `Theme::lerp`. Pair them with `vellum::widgets::hud::*` (FX modes 12–15) and the bundled `Oxanium` + `JetBrains Mono` fonts in `web/assets/fonts/`; see [examples/tactical_hud.rs](examples/tactical_hud.rs) for the canonical reference.

## Verification commands

Run all applicable checks before committing or proposing a PR:

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo check -p vellum --no-default-features --target wasm32-unknown-unknown
```

`web/` is excluded from the root Cargo workspace. If you touch `web/` or shared crates used by the WASM showcase, also run:

```bash
cargo test --manifest-path web/Cargo.toml
cargo clippy --manifest-path web/Cargo.toml --target wasm32-unknown-unknown -- -D warnings
```

## Non-obvious invariants

- **Shader register budget (`<= 30`, max 31):** `sdf.wgsl`, `tex.wgsl`, and `fx.wgsl` must stay within the 31 inter-stage component limit for GLES3 / WebGL2 downlevel adapters.
- **Zero hardcoded colors in `vellum-widgets`:** Widgets must source colors from `&Theme` tokens (enforced by tests in `vellum-widgets`).
- **WASM-clean core stack:** `vellum-core`, `vellum-theme`, `vellum-anim`, `vellum-layout`, `vellum-render`, `vellum-text`, and `vellum-widgets` must compile for `wasm32-unknown-unknown` with `--no-default-features`.
- **Windows GL isolation:** In `vellum-app`, never combine `wgpu::Backends::GL` with `DX12` or `VULKAN` in a single `wgpu::Instance` (`SetPixelFormat` on Windows permanently corrupts DX12/Vulkan swapchains on the same `HWND`).

See [CONTRIBUTING.md](CONTRIBUTING.md) for the PR checklist and a ready-to-paste rule snippet for downstream apps, and [docs/architecture.md](docs/architecture.md) for crate and shader architecture.
