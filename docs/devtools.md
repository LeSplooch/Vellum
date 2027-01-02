# Vellum AI-Native DevTools, MCP Server & Bidirectional Live Loop

Vellum ships a **100% safe-Rust (`#![forbid(unsafe_code)]`), cross-platform** DevTools stack (`vellum-devtools` + `vellum-mcp` + embedded `vellum-app` live bridge + bundled Agent Skills) designed specifically for real-time back-and-forth collaboration between AI coding agents, harnesses, and human developers on **Linux, macOS, and Windows**.

---

## 1. Quick Install (AI Agents & Humans)

```bash
# From inside the Vellum repository:
cargo install --path crates/vellum-mcp

# Or from any downstream repository depending on Vellum:
cargo install --git https://github.com/LeSplooch/Vellum vellum-mcp

# Verify headless GPU, built-in WGSL shaders, and active sessions:
vellum-mcp doctor

# Print MCP config for your harness and install bundled Agent Skills:
vellum-mcp setup --client generic --install-skills ~/.claude/skills
```

Supported `--client` templates: `claude`, `codex`, `antigravity`, `cursor`, `t3`, `generic`.
The repository root also includes [`.mcp.json`](../.mcp.json) so MCP-aware harnesses detect `vellum-mcp serve` automatically once installed.

---

## 2. Architecture & Security Model

```text
  AI Harness / CLI                   Live Vellum App (VELLUM_DEVTOOLS=1)
  ┌───────────────────┐              ┌─────────────────────────────────────────┐
  │    vellum-mcp     │   NDJSON     │   vellum-app Runner / HeadlessRunner    │
  │  (MCP stdio +     │◄──127.0.0.1──►  DevtoolsBridge (ephemeral port :0)     │
  │   CLI + offline   │   256-bit    │   • Opt-in TextEngine span capture      │
  │   GPU sandboxes)  │   bearer tok │   • Offscreen GPU RGBA8 readback        │
  └───────────────────┘              │   • A11yTree + DrawList X-ray           │
                                     │   • F12 HUD overlay, AI highlights,     │
                                     │     human pins & repro test recorder    │
                                     └─────────────────────────────────────────┘
```

### Hardened Local Runtime Invariants
- **Zero cost when disabled:** When `VELLUM_DEVTOOLS` is unset and `AppConfig.devtools.enabled == false`, no thread starts, no socket binds, and `TextEngine` span capture stays off.
- **Authenticated loopback only:** `DevtoolsBridge` binds strictly to `127.0.0.1:0`, generates a 256-bit OS-random bearer token (`getrandom`), and validates every request in constant time.
- **Anti-CSRF / anti-DNS-rebinding:** Any connection starting with an HTTP verb (`GET `, `POST `, `OPTIONS `, etc.) is dropped immediately.
- **Private session manifests:** Discovery files are written atomically to a user-private runtime directory (`$XDG_RUNTIME_DIR/vellum/devtools/` on Linux with `0o700`/`0o600` permissions; OS runtime/cache dir on macOS/Windows), stale sessions are auto-pruned, and bearer tokens are never exposed in MCP responses (`SessionSummary`).
- **Stripped launcher environment:** `vellum_sessions(action="launch")` clears inherited environment variables and forwards only a curated cross-platform allowlist so unrelated cloud keys/tokens never leak into spawned apps.

---

## 3. Bidirectional Human <-> AI Collaboration

### AI -> Live Vellum App
1. **Semantic + Visual Sight:** `vellum_inspect` captures `A11yTree`, every rendered text span (even in apps that haven't populated `A11yTree`!), focus order, batching/atlas stats, and custom `VellumApp::devtools_state()`. `vellum_screenshot(annotate=true)` renders an exact offscreen GPU PNG (no OS screen-recording permissions required!) with numbered Set-of-Marks (`#1`, `#2`, …) overlays.
2. **Action + State/Pixel Diff:** `vellum_act` clicks coordinates or semantic targets (`click_target: "#3"` or `"Save"`), drags, scrolls, types, presses keys, resizes, or invokes `app_command` — immediately returning added/removed text, focus transitions, A11y changes, and pixel change ratio to catch dead buttons immediately.
3. **Automated UX & WCAG Audit:** `vellum_audit` checks viewport/safe-rect overflows, overlapping text and controls, horizontal clipping, truncation, `.notdef` tofu glyphs, **real pixel-sampled WCAG 2.1 contrast ratios** (with perceptual OKLCH `ensure_contrast` color suggestions), mobile touch-target minimums, A11y hygiene, and GPU batch/atlas/jank health.
4. **GPU X-Ray Pick:** `vellum_pick(x, y)` returns the exact rendered RGBA8/hex pixel, matching `A11yNode`s, text spans, and every stacked `DrawOp` (SDF/Tex/FX/Custom) at `(x, y)`.
5. **Live Theme Hot-Tuning:** `vellum_theme` swaps presets or live-patches any `Theme` token (accepting `#RRGGBB` / `#RRGGBBAA` hex colors) without recompiling, returning a pasteable Rust snippet.
6. **Live Visual Callouts:** `vellum_highlight` paints labeled Space-JARVIS holo-brackets directly onto the live app window so the human immediately sees what the AI is discussing.
7. **Responsive Sweeps & Pixel Diffs:** `vellum_viewport_matrix` sweeps Mobile/Tablet/Desktop breakpoints with full audits and restores the original size; `vellum_diff` saves baselines and returns magenta/crimson diff heatmaps inline.
8. **WGSL/WebGL2/Mali Shader Budget Gate:** `vellum_shader_check` validates inline WGSL, `.wgsl` files, or built-in shaders via `naga` for WebGL2 GLSL ES 3.00 emission, `<= 30` inter-stage scalar components (hard max 31), and zero ARM Mali `S0032` inline arrays.

### Human in Live Vellum App -> AI Harness
1. Launch any Vellum app with `VELLUM_DEVTOOLS=1` (or `AppConfig::with_devtools(DevtoolsConfig::enabled())`).
2. Press **`F12`** (or **`Ctrl+Shift+I`**) to toggle the compact floating DevTools HUD pill in the bottom-right corner.
3. Click **`PICK`** (or have the AI call `vellum_highlight(action="toggle_overlay", inspect_mode=true)`):
   - Hover any control or text to see live X-ray bounds and metadata.
   - Click an element to open the inline note composer, type a quick note for the AI (e.g. `"tighten padding here"`), and press **`Enter`**.
   - The pinned widget, rect, `A11yNode`, text span, and note land immediately in `vellum_inbox`.
4. Click **`REC`** (or `vellum_record_test(action="start")`) to record real user interactions; stop recording to automatically generate a clean, deterministic `vellum_test::HeadlessHarness` + `InputScript` Rust regression test!

---

## 4. Instrumenting Your `VellumApp` (Optional, High Leverage)

Any `VellumApp` works out of the box with zero edits. Adding these three optional hooks unlocks full semantic power:

```rust
impl VellumApp for MyApp {
    fn render(&mut self, ctx: &mut FrameCtx<'_>) {
        // 1. Register interactive controls in the semantic A11yTree:
        ctx.a11y.push(A11yNode::new(
            FocusId::from_str("deploy_btn"),
            A11yRole::Button,
            "Deploy Release",
            deploy_rect,
        ));
        // 2. Optionally emit structured runtime logs into `vellum_inbox`:
        if self.sync_warning {
            ctx.devtools_log("warn", "WebSocket reconnect backoff active");
        }
    }

    // 3. Expose structured live state for `vellum_inspect`:
    fn devtools_state(&self) -> Option<serde_json::Value> {
        Some(serde_json::json!({
            "route": self.route,
            "selected_id": self.selected_id,
            "unread_count": self.unread_count,
        }))
    }

    // 4. Expose deterministic state-jump commands for `vellum_act(app_command)`:
    fn on_devtools_command(
        &mut self,
        command: &str,
        args: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        match command {
            "navigate" => {
                let route = args["route"].as_str().ok_or("missing route")?;
                self.route = route.to_string();
                Ok(serde_json::json!({ "route": self.route }))
            }
            _ => Err(format!("unknown command: {command}")),
        }
    }
}
```

---

## 5. Offline CLI & CI Usage (No MCP Required)

```bash
# Instant headless GPU showcase audit + Set-of-Marks screenshot:
vellum-mcp sandbox gallery --audit --annotate --screenshot /tmp/gallery.png

# CI shader gate (exits non-zero on WGSL, WebGL2, Mali S0032, or >30 component violations):
vellum-mcp shader-check --builtins
vellum-mcp shader-check path/to/custom_pass.wgsl

# Inspect or audit a live running Vellum app from any terminal:
vellum-mcp sessions
vellum-mcp inspect
vellum-mcp audit
vellum-mcp pick 240 120
vellum-mcp inbox
```
