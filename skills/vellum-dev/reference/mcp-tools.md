# Vellum MCP Tool & CLI Reference

All tools work identically against live native Vellum apps (`VELLUM_DEVTOOLS=1`) and built-in headless GPU sandboxes (`start_sandbox`).

## MCP Tools

| Tool | Purpose | Key parameters |
| --- | --- | --- |
| `vellum_sessions` | Discover live apps, start/stop headless sandboxes, or launch/stop `cargo run` apps | `action`: `list` \| `start_sandbox` \| `stop_sandbox` \| `launch` \| `stop_launch`; `showcase`: `gallery` \| `dashboard` \| `studio_mixer`; `target`: `example:<name>` \| `bin:<name>` |
| `vellum_inspect` | Read semantic `A11yTree`, captured text spans (bounds/font/color/clipped/tofu), focus, viewport, batch/atlas stats, app `devtools_state` | `session_id`, `include_draw_ops`, `include_text`, `include_a11y`, `include_app_state`, `max_draw_ops` |
| `vellum_screenshot` | Capture PNG screenshot (returned as inline image + optional saved path) with optional Set-of-Marks (`#1`, `#2`, …) overlays | `session_id`, `annotate`, `region` (`{x,y,w,h}`), `max_dim`, `save_path` |
| `vellum_act` | Execute clicks, semantic `click_target` (`#N` / A11y label / text), drags, scrolls, typing, keys, resizes, or `app_command` and return state + pixel diff | `session_id`, `steps[]`, `settle_frames`, `capture_diff` |
| `vellum_audit` | Run deterministic layout overflow, overlap, clipping, missing-glyph tofu, pixel-sampled WCAG 2.1 contrast, touch target, A11y, and GPU perf audit | `session_id`, `check_contrast`, `check_layout`, `check_tofu`, `check_touch_targets`, `check_a11y`, `check_perf` |
| `vellum_pick` | GPU X-Ray at logical `(x, y)`: rendered pixel RGBA/hex, `A11yNode` hits, text hits, and Z-ordered `DrawOp` stack | `session_id`, `x`, `y` |
| `vellum_diff` | Save named baseline (`save`) or compare current frame (`compare`) with PSNR/MAE/mismatch% + inline magenta/crimson heatmap PNG | `session_id`, `action`: `save` \| `compare` \| `list`, `name`, `channel_tolerance`, `max_mismatched_ratio` |
| `vellum_theme` | Inspect active `Theme`, hot-swap any of 8 presets, or live-patch palette/spacing/radii tokens (accepts `#RRGGBB` hex) and emit Rust snippet | `session_id`, `action`: `get` \| `preset` \| `patch`, `preset`, `patch` |
| `vellum_highlight` | Paint labeled tactical HUD callouts onto the live app window, clear them, or toggle the `F12` human element picker | `session_id`, `action`: `set` \| `clear` \| `toggle_overlay`, `highlights[]`, `ttl_secs`, `visible`, `inspect_mode` |
| `vellum_inbox` | Drain bidirectional events pushed from the app: human `F12` pins/notes, `devtools_log` messages, GPU errors, jank alerts | `session_id`, `since_seq`, `limit` |
| `vellum_viewport_matrix` | Sweep responsive viewports (default: 360×800, 768×1024, 1280×800), run audits + optional screenshots at each size, restore original viewport | `session_id`, `viewports[]`, `audit`, `capture_screenshots`, `annotate` |
| `vellum_record_test` | Start/stop recording live interactions and generate a compilable `vellum_test::HeadlessHarness` + `InputScript` Rust test | `session_id`, `action`: `start` \| `stop` \| `status` \| `clear`, `test_name` |
| `vellum_shader_check` | Validate inline WGSL, a `.wgsl` file, or all built-in Vellum shaders (`sdf`, `tex`, `fx`) for WGSL validity, `<= 30` inter-stage budget, WebGL2 GLSL ES 3.00, and Mali `S0032` safety | `source`, `path`, `builtins` |
| `vellum_telemetry` | Deep GPU/CPU `PerfRing` percentiles, `BatchStats` merge ratio, `DrawList` bytes, `TextureAtlas` fill %, `TextCacheStats`, GPU adapter info | `session_id` |
| `vellum_catalog` | Query live built-in catalog of themes (with measured contrast), 18 FX modes, 5 SDF modes, 61 `CoreIcon`s, widgets, and framework invariants | `section`: `all` \| `themes` \| `fx_modes` \| `sdf_modes` \| `icons` \| `widgets` \| `invariants` |

## MCP Resources & Prompts

- **Resources:** `vellum://sessions`, `vellum://catalog/themes`, `vellum://catalog/fx`, `vellum://catalog/icons`, `vellum://catalog/widgets`, `vellum://invariants`
- **Prompts:** `audit-live-ui`, `tune-theme-live`, `record-repro-test`, `verify-shader-budget`

## CLI Equivalents

```bash
vellum-mcp serve                                           # Start MCP JSON-RPC 2.0 stdio server
vellum-mcp doctor [--json]                                 # Check GPU, built-in shaders, sessions
vellum-mcp setup [--client claude|codex|antigravity|cursor|t3|generic] [--install-skills <dir>]
vellum-mcp sessions                                        # List live authenticated Vellum apps
vellum-mcp inspect [--session <id>] [--draw-ops]           # JSON frame inspection
vellum-mcp screenshot [--session <id>] --out shot.png [--annotate]
vellum-mcp audit [--session <id>]                          # Exits non-zero if errors > 0
vellum-mcp pick <x> <y> [--session <id>]                   # GPU X-Ray at logical (x, y)
vellum-mcp inbox [--session <id>]                          # Human pins, console logs, GPU alerts
vellum-mcp shader-check [--builtins | <path.wgsl>]         # WGSL + WebGL2 + Mali + 30-comp check
vellum-mcp sandbox <gallery|dashboard|studio_mixer> [--audit] [--screenshot out.png] [--annotate]
vellum-mcp catalog [all|themes|fx_modes|icons|widgets|invariants]
```
