<div align="center">

# VELLUM

**100% pure-Rust, GPU-accelerated, multi-platform application & UI framework**
Built on `wgpu`, `winit`, `taffy`, and `cosmic-text` — targeting **Linux, Windows, macOS, Android, iOS/iPadOS, and WebAssembly**.

*60 to 480 Hz tactile rendering · 0 FPS idle · 21 built-in GPU shader modes · Zero house look.*

[![CI](https://github.com/LeSplooch/Vellum/actions/workflows/ci.yml/badge.svg)](https://github.com/LeSplooch/Vellum/actions/workflows/ci.yml)
[![Deploy Web Showcase](https://github.com/LeSplooch/Vellum/actions/workflows/deploy-web.yml/badge.svg)](https://github.com/LeSplooch/Vellum/actions/workflows/deploy-web.yml)
[![Live WASM Showcase](https://img.shields.io/badge/Live%20Demo-WebGPU%20%2F%20WASM-E0303C?style=flat&logo=webassembly&logoColor=white)](https://lesplooch.github.io/Vellum/)
[![License: GPLv2+](https://img.shields.io/badge/License-GPL--2.0--or--later-FFB22E?style=flat)](LICENSE)
[![Rust 2024](https://img.shields.io/badge/Rust-2024%20Edition-14C8E0?style=flat&logo=rust&logoColor=white)](Cargo.toml)

[**Launch Live Browser Showcase**](https://lesplooch.github.io/Vellum/) · [**Runnable Demo Gallery**](#-runnable-demo-gallery) · [**AI DevTools & MCP**](docs/devtools.md) · [**Quickstart**](#-quickstart) · [**Architecture**](docs/architecture.md) · [**Contributing & AI Agents**](#-contributing--upstreaming-humans--ai-agents)

<br />

<img src="docs/media/hero-tactical-hud.gif" alt="Vellum MK-IV Tactical HUD — live orbital radar, 45° chamfered panels, analytical GPU charts, 100,000-row virtual list, and smooth Theme::lerp mood morphing" width="100%" />

<sub><i>Real GPU capture of <code>cargo run -p vellum --example tactical_hud</code> — live orbital radar (FX Modes 14–15), procedural tactical grid (FX Mode 13), analytical area charts (FX Modes 10–11), 100,000-row O(visible) HUD virtual list, particle bursts, and real-time <code>Theme::lerp</code> mood transitions.</i></sub>

</div>

---

## Live 100% Rust + WebAssembly Browser Showcase

Try Vellum live in your browser with zero installation — **no HTML UI, no CSS layout, no JS canvas shim**. Every panel, shader, glyph, 3D raymarcher, curl-fluid simulation, and 5-stem Web Audio synthesizer is compiled straight from Rust to WebAssembly and rendered on **WebGPU / WebGL2**:

<div align="center">
  <a href="https://lesplooch.github.io/Vellum/">
    <img src="docs/media/showcase-web-cockpit.png" alt="Vellum MK-IV Live WebAssembly & WebGPU Multi-App Showcase" width="100%" />
  </a>
  <br />
  <a href="https://lesplooch.github.io/Vellum/"><b>▶ Launch the Live Interactive WebGPU / WASM Showcase →</b></a>
</div>

---

## Runnable Demo Gallery

Every screenshot and animation below is a **real headless GPU render** captured directly from Vellum's own `examples/` targets. Clone the repo and run any of the **8 standalone native demos** in one command:

<table>
  <tr>
    <td width="50%" valign="top">
      <b>3D PBR Raymarched CAD Studio (<code>CustomDrawPass</code>)</b><br />
      <sub>48-step WGSL raymarcher interleaved in painter's Z-order with hardware scissor clipping, drag-to-orbit camera, 3 scenes, 4 PBR materials, and a Z-ordered 360° gloss ring on top.</sub><br /><br />
      <img src="docs/media/demo-raymarch-3d.gif" alt="Vellum 3D PBR Raymarcher CustomDrawPass demo" width="100%" /><br />
      <code>cargo run -p vellum --example raymarch_3d</code>
    </td>
    <td width="50%" valign="top">
      <b>Curl-Vortex Fluid &amp; Aurora Particle Lab</b><br />
      <sub>Multi-octave domain-warped curl-noise WGSL pass with 8 pointer-injected spin vortices, live turbulence/energy controls, and Z-ordered <code>ParticlePool</code> sparkle bursts.</sub><br /><br />
      <img src="docs/media/demo-fluid-aurora.gif" alt="Vellum Curl-Vortex Fluid & Aurora Particle Lab demo" width="100%" /><br />
      <code>cargo run -p vellum --example fluid_aurora</code>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <b>16-Mode GPU FX &amp; 5-Mode SDF Shader Lab</b><br />
      <sub>All 21 built-in shader modes live simultaneously — gauges, ripples, 3D coin, 3D die, starbursts, vector lines, area fills, 45° chamfers, radar sweep, silk cloud bubbles — all within the <code>30 &lt;= 31</code> GLES3/WebGL2 register budget.</sub><br /><br />
      <img src="docs/media/demo-shader-fx-lab.gif" alt="Vellum 16-mode GPU FX and 5-mode SDF Shader Lab demo" width="100%" /><br />
      <code>cargo run -p vellum --example shader_fx_lab</code>
    </td>
    <td width="50%" valign="top">
      <b>Obsidian Studio DAW Mixer + WGSL Spectrum</b><br />
      <sub>Compact pro-audio console featuring an interleaved custom WGSL 32-band stereo spectrum analyzer + dual-trace oscilloscope, FX radial headroom gauge, and 8 interactive fader channels.</sub><br /><br />
      <img src="docs/media/demo-studio-mixer.png" alt="Vellum Obsidian Studio DAW Mixer demo" width="100%" /><br />
      <code>cargo run -p vellum --example studio_mixer</code>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <b>Streaming Market &amp; Orderbook Terminal</b><br />
      <sub>Analytical GPU vector area &amp; EMA charts (FX Modes 10–11), Tufte KPI strip with inline sparklines, horizontal depth bars, playful spring order buttons, and a sortable 2,500-row virtual execution tape.</sub><br /><br />
      <img src="docs/media/demo-financial-terminal.png" alt="Vellum Streaming Market Terminal demo" width="100%" /><br />
      <code>cargo run -p vellum --example financial_terminal</code>
    </td>
    <td width="50%" valign="top">
      <b>Daylight Paper Light-Mode Analytics Dashboard</b><br />
      <sub>Crisp light-mode operational console with 270° FX radial gauges, draggable <code>SplitPane</code>, status filters, and an O(visible) 10,000-row telemetry table.</sub><br /><br />
      <img src="docs/media/demo-dashboard.png" alt="Vellum Daylight Paper Analytics Dashboard demo" width="100%" /><br />
      <code>cargo run -p vellum --example dashboard</code>
    </td>
  </tr>
</table>

### Zero House Look — 8 Built-In Theme Presets + Live `Theme::lerp`

Every single widget in `vellum-widgets` reads 100% from `&Theme` tokens (enforced by tests — zero hardcoded color literals). Switch seamlessly between crisp light productivity apps, compact dark audio tools, WCAG AAA high-contrast UIs, and 4 adaptive Space-JARVIS MK-IV tactical moods:

<div align="center">
  <img src="docs/media/demo-themes-matrix.png" alt="Vellum 2x2 real GPU theme matrix: Jarvis Overdrive, Jarvis Calm Ice, Daylight Paper, and Velvet Dark" width="100%" />
  <br />
  <code>cargo run -p vellum --example gallery</code> &nbsp;·&nbsp; <code>cargo run -p vellum --example tactical_hud</code>
</div>

<details>
<summary><b>All 8 runnable desktop examples (copy-paste commands)</b></summary>

```bash
# Space-JARVIS MK-IV Tactical HUD (4 adaptive moods, orbital radar, 100k HUD VirtualList)
cargo run -p vellum --example tactical_hud

# Real-Time 3D PBR Raymarched CAD & Sculpting Viewport (CustomDrawPass + orbit camera)
cargo run -p vellum --example raymarch_3d

# Interactive Curl-Vortex Fluid & Aurora Particle Lab (CustomDrawPass + ParticlePool)
cargo run -p vellum --example fluid_aurora

# Interactive 16-Mode Procedural GPU FX & 5-Mode SDF Museum (all 8 themes)
cargo run -p vellum --example shader_fx_lab

# Streaming Market & Orderbook Terminal (FX 10–11 GPU charts, KPI strip, sortable table)
cargo run -p vellum --example financial_terminal

# Compact DAW Mixer (Obsidian Studio) + live custom WGSL 32-band spectrum & oscilloscope
cargo run -p vellum --example studio_mixer

# Light-mode Analytics Dashboard (Daylight Paper) + 270° FX gauges + SplitPane + 10k table
cargo run -p vellum --example dashboard

# Interactive Widget Gallery + 4 classic themes + 10,000-row VirtualList
cargo run -p vellum --example gallery
```

</details>

---

## Why Vellum?

- **Analytical GPU Rendering (`30 <= 31` Register Budget):** Single-pass per-corner rounded-rect SDFs (5 modes packed via `f16x4` radii: soft Gaussian shadows, recessed inset wells, ambient glow pools, candle embers, and silk cloud bubbles), optical-gamma textured quads, and a **16-mode procedural GPU FX shader** (gauges, ripples, 3D metallic coin, 3D sculpted die, starbursts, 360° progress rings, analytical vector lines, sloped area trapezoids, 45° chamfered HUD panels, single-quad tactical grids, segmented partial arcs, and live rotating radar sweeps) — strictly within GLES3 / WebGL2 downlevel adapter limits.
- **Dense SoA Display List & Flat-Scratch `SpatialBatcher`:** 16-byte `DrawOp` painter-order stream backed by contiguous Structure-of-Arrays instance buffers and an allocation-free `SpatialBatcher` that merges non-overlapping draws across panels while preserving exact translucent Z-order (verified pixel-for-pixel identical to sequential rendering).
- **Z-Ordered Custom WGSL Passes:** Register any `wgpu::RenderPipeline` via `CustomDrawPass` / `CustomPipelineRegistry` and interleave 3D raymarchers, audio visualizers, maps, or simulations at any Z layer inside a UI layout with automatic hardware scissor clipping and render-pass state restoration.
- **High-Throughput Text & Sprites:** `TextEngine` (`cosmic-text` + `swash`) with a reusable scratch `Buffer`, zero-clone `shaped_cache` hits even with color emojis and inline sprites, pre-raster clip-rect culling, and pluggable `FontConfig`.
- **100% Theme-Driven Widget Library:** JSON-serializable, `Theme::lerp`-interpolatable tokens shipping **8 built-in presets** (`Velvet Dark`, `Daylight Paper`, `Obsidian Studio`, `High Contrast`, plus 4 adaptive `Space-JARVIS MK-IV` moods), `MotionIntensity` scaling, spring choreography (`ParticlePool`, `SquashSpring`, `StaggerConfig`, `AnimatedPresence`), GPU `charts` & `data_table`, tactical `hud` primitives, grapheme-safe text inputs, `SplitPane`, spring overlays, and an **O(visible) 100,000+ row `VirtualList`**.
- **Platform-Hardened Runtime & 0 FPS Idle:** Isolated GPU backend probing (strict Windows GL `SetPixelFormat` isolation + DX12 FXC fallback), `SurfaceErrorTracker` escalation with a 5s / 3-per-60s reinit circuit breaker, warm mobile suspend/resume atlas recovery, `StartupFocusGuard`, dynamic 24–480 Hz pacing (0 FPS when idle), and reusable Kotlin (`VellumBridge.kt`) and Objective-C (`VellumIosBridge.m`) native mobile bridges.

---

## Workspace Architecture (11 Crates)

| Crate | Layer | Responsibility |
| --- | --- | --- |
| [`vellum-core`](crates/vellum-core) | Foundation | `Rect`, `Point`, `Size`, `Edges`, `CornerRadii`, sRGB/linear `Color` + WCAG contrast, `ColorScheme`, `ViewportClass`, `UiEvent`, `InputState`, `FocusManager`, `A11yTree` |
| [`vellum-theme`](crates/vellum-theme) | Design System | `Theme` (`Theme::default()` = `jarvis_overdrive`), `Elevation`, `SurfaceStyle`, `SemanticPalette`, `RadiiTokens`, `SpacingTokens`, `TypographyTokens`, `MotionTokens`, `MotionIntensity`, `Density`, `Theme::lerp`, 8 built-in presets |
| [`vellum-anim`](crates/vellum-anim) | Motion | `Ease`, `SpringF32`, `SpringVec2`, `SpringColor`, `SquashSpring`, `ImpulseSpring`, `StaggerConfig`, `ScrollLean`, `ParticlePool`, `AnimatedPresence`, `MotionPreset`, `AnimTelemetry`, bounded keyed `AnimBank`, `MomentumScroll`, `GestureTracker`, `FloatingBurst`, `FrameScheduler` |
| [`vellum-layout`](crates/vellum-layout) | Layout | Zero-realloc `FlexTree` (`taffy` flexbox + CSS grid wrapper) and adaptive 3-pane desktop / 2-pane tablet / 1-pane mobile shell (`compute_shell_rects`) |
| [`vellum-render`](crates/vellum-render) | GPU Engine | Dense SoA `DrawList`, `sdf.wgsl` (5 modes) / `tex.wgsl` / `fx.wgsl` (16 modes), `CustomDrawPass`, flat-scratch `SpatialBatcher`, shelf-packed `TextureAtlas` + LRU external textures, 61 vector `CoreIcon`s, live & headless `Renderer` |
| [`vellum-text`](crates/vellum-text) | Typography | Pluggable `FontConfig`/`FontRegistry`, zero-clone `TextEngine`, inline sprite/emoji hooks, clip culling, `SingleLineHitMap` / `MultilineHitMap` |
| [`vellum-widgets`](crates/vellum-widgets) | UI Controls | Theme-driven surfaces, playful buttons, toggles, checkboxes, radios, sliders, liquid segmented pills, `HoverPillTracker`, progress bars, 270° FX radial gauges, 360° FX progress rings, GPU `charts`, `data_table`, tactical `hud` primitives, `draw_particles`, tabs, dropdowns, grapheme-safe text inputs, `ScrollArea`, `SplitPane`, `VirtualList`, spring enter/exit overlays |
| [`vellum-platform`](crates/vellum-platform) | OS Bridges | Feature-gated clipboard, native file dialogs, notifications, system tray, shell/app dirs, OS prefs, optional webview, mobile haptics/IME/insets, dynamic JNI Android & UIKit iOS bridges |
| [`vellum-app`](crates/vellum-app) | Runtime | Hardened `winit` + `wgpu` `Runner`, `VellumApp`, `AppConfig`, `WakeProxy`, multi-window `WindowActionQueue`, GPU backend isolation, `SurfaceErrorTracker`, `StartupFocusGuard`, `PerfRing`, `HeadlessRunner` |
| [`vellum-test`](crates/vellum-test) | Verification | Deterministic `HeadlessHarness`, `PixelDiffReport`, `assert_rgba_match` + visual diff PNG writer, synthetic input drivers, `BenchRunner` & release benchmarks |
| [`vellum`](crates/vellum) | Umbrella | Ergonomic crate re-exports, feature gates, `vellum::prelude::*`, and reusable showcase apps (`GalleryApp`, `StudioMixerApp`, `DashboardApp`) |

For an in-depth technical breakdown of shaders, memory layout, batching, recovery invariants, and mobile bridges, read [`docs/architecture.md`](docs/architecture.md).

---

## Feature Flags (`vellum`)

| Feature | Default | Description |
| --- | :---: | --- |
| `app` | yes | Enables `vellum::app` (`vellum-app`), `vellum::showcase`, and desktop/mobile runners |
| `platform` | yes | Enables `vellum::platform` (`vellum-platform`) OS integration bridges |
| `clipboard` | yes | System text, RGBA image, and file URI list clipboard support |
| `dialogs` | yes | Native open/save file and folder dialogs (`rfd`) |
| `notifications` | yes | Desktop & mobile OS notifications |
| `tray` | yes | System tray icon and menu (`ksni` on Linux, `tray-icon` on Windows/macOS) |
| `webview` | no | Isolated native WebView host (`tao` + `wry`) |
| `android` | no | Dynamic JNI bridge (`android-activity` + `jni`) paired with `platform/android/VellumBridge.kt` |
| `ios` | no | UIKit / UserNotifications bridge (`objc2`) paired with `platform/ios/VellumIosBridge.m` |
| `showcase` | no | Alias enabling `app` + reusable showcase apps |

To target **WebAssembly** (`wasm32-unknown-unknown`) with core, layout, rendering, text, and widgets only:

```toml
[dependencies]
vellum = { git = "https://github.com/LeSplooch/Vellum", default-features = false }
```

---

## Quickstart

Implement [`VellumApp`](crates/vellum-app/src/app_trait.rs) and pass it to `run_desktop`:

```rust
use vellum::prelude::*;

struct HelloApp {
    clicks: u32,
    button_rect: Rect,
    hovered: bool,
}

impl VellumApp for HelloApp {
    fn on_event(&mut self, event: UiEvent, _ctx: &mut EventCtx<'_>) -> bool {
        match event {
            UiEvent::PointerMove { x, y } => {
                self.hovered = self.button_rect.contains(x, y);
                true
            }
            UiEvent::PointerDown {
                x,
                y,
                button: MouseButton::Left,
            } if self.button_rect.contains(x, y) => {
                self.clicks += 1;
                true
            }
            _ => false,
        }
    }

    fn render(&mut self, ctx: &mut FrameCtx<'_>) {
        let theme = ctx.theme.clone();
        let safe = ctx.safe_rect();
        let card = Rect::new(safe.x + 48.0, safe.y + 48.0, 360.0, 170.0);
        draw_card(ctx.draw, &theme, card);

        let title = format!("Clicked {} times", self.clicks);
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            &title,
            card.x + 20.0,
            card.y + 24.0,
            None,
            TextStyle::sans_bold(theme.sp(theme.typography.h2), theme.palette.ink_strong),
        );

        self.button_rect = Rect::new(card.x + 20.0, card.y + 92.0, 160.0, 40.0);
        let state = ButtonState::new()
            .with_hovered(self.hovered)
            .with_icon_leading(CoreIcon::Sparkles);
        draw_button(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            ctx.icons,
            &theme,
            self.button_rect,
            "Increment",
            ButtonStyle::Primary,
            &state,
        );
    }
}

fn main() -> Result<(), AppError> {
    let config = AppConfig::new("Hello Vellum")
        .with_initial_size(Size::new(640.0, 400.0));
    run_desktop(
        config,
        HelloApp {
            clicks: 0,
            button_rect: Rect::ZERO,
            hovered: false,
        },
    )
}
```

---

## Theme Customization & Custom WGSL Interleaving

When no artistic direction is specified, `Theme::default()` (and `Theme::for_scheme(ColorScheme::Dark)`) returns **`Theme::jarvis_overdrive()`** (the Space-JARVIS MK-IV / Tiberius HUD theme; see [`AGENTS.md`](AGENTS.md) and [`examples/tactical_hud.rs`](examples/tactical_hud.rs)). If your app has its own aesthetic or brand palette, override `ctx.theme` in `VellumApp::init`. Every token in `Theme` is plain data, JSON-serializable (`serde`), and smoothly interpolatable via `Theme::lerp`:

```rust
use vellum::prelude::*;

let mut custom = Theme::jarvis_calm();
custom.palette.primary = Color::from_hex(0xFF8C42);
custom.palette.custom_colors.insert("meter_peak".into(), Color::from_hex(0xFF4D6D));
custom.density = Density::Compact;

// Smoothly cross-fade any two themes frame-by-frame:
let blended = Theme::jarvis_overdrive().lerp(&Theme::daylight_paper(), Ease::CubicOut.eval(0.5));
```

To interleave your own `wgpu::RenderPipeline` at an exact painter Z layer (behind HUD overlays, inside hardware scissor clips), implement [`CustomDrawPass`](crates/vellum-render/src/custom_pass.rs) and push it with `ctx.draw.push_custom(pass_id, rect, payload_bytes)`. See complete working implementations in [`examples/raymarch_3d.rs`](examples/raymarch_3d.rs), [`examples/fluid_aurora.rs`](examples/fluid_aurora.rs), and [`SpectrumAnalyzerPass`](crates/vellum/src/showcase.rs).

---

## Platform Support Matrix

| Platform | GPU Backends | Windowing / Native Integration | Status |
| --- | --- | --- | --- |
| **Linux** (X11 / Wayland) | Vulkan, GLES/OpenGL (+ Lavapipe software fallback) | `winit`, `arboard` (`wayland-data-control`), `rfd` (`xdg-portal`), `notify-rust`, `ksni` | CI Verified |
| **Windows** | DX12 (FXC), Vulkan, DX12 WARP, isolated GL | `winit`, `arboard`, `rfd`, `notify-rust`, `tray-icon`, Win32 dark/high-contrast | Supported |
| **macOS** | Metal | `winit`, `arboard`, `rfd`, `notify-rust`, `tray-icon` | Supported |
| **Android** | Vulkan, GLES3 | `winit` (`android-game-activity`) + reusable [`platform/android/VellumBridge.kt`](platform/android/VellumBridge.kt) via dynamic JNI `RegisterNatives` | Supported |
| **iOS / iPadOS** | Metal | `winit` + reusable [`platform/ios/VellumIosBridge.m`](platform/ios/VellumIosBridge.m) (`UIKit` / `UserNotifications`) | Supported |
| **Web / WASM** | WebGPU, WebGL2 (`30 <= 31` inter-stage budget) | Core + Theme + Anim + Layout + Render + Text + Widgets (`--no-default-features`) + live showcase (`web/`) | CI Verified & Live |

---

## Verification & Headless GPU Testing

```bash
# Run full workspace unit, example, and deterministic headless GPU test suites
cargo test --workspace
cargo test -p vellum --examples

# Zero-warning Clippy verification across lib, tests, and all 8 examples
cargo clippy --workspace --all-targets -- -D warnings

# Verify WebAssembly core/render/text/widgets build & full WASM showcase
cargo check -p vellum --no-default-features --target wasm32-unknown-unknown
cargo test --manifest-path web/Cargo.toml
cargo clippy --manifest-path web/Cargo.toml --target wasm32-unknown-unknown -- -D warnings
```

---

## AI-Native DevTools, MCP Server & Agent Skills (`vellum-mcp`)

> **Using an AI coding agent with Vellum?** Install Vellum's **100% safe-Rust (`#![forbid(unsafe_code)]`), cross-platform** MCP server, CLI, and bundled Agent Skills first — do not build or debug GPU UIs blind!

```bash
# Install from this repo (or `--git https://github.com/LeSplooch/Vellum vellum-mcp` from downstream apps):
cargo install --path crates/vellum-mcp

# Verify GPU adapter, built-in WebGL2/Mali shaders, and active sessions:
vellum-mcp doctor

# Print MCP config for Claude Code / Antigravity / Codex / Cursor / T3 Code & install skills:
vellum-mcp setup --client generic --install-skills <your-skills-dir>

# Launch any Vellum app with the authenticated live DevTools bridge + F12 HUD enabled:
VELLUM_DEVTOOLS=1 cargo run -p vellum --example tactical_hud
```

- **15 MCP Tools + CLI:** Live Set-of-Marks (`#1`, `#2`, …) GPU screenshots, semantic `A11yTree` + zero-instrumentation rendered text capture, GPU X-ray `vellum_pick`, action + state/pixel diffs, automated layout/overlap/tofu/pixel-sampled WCAG 2.1 contrast/perf audits, live theme hot-tuning, multi-viewport responsive sweeps, pixel-diff heatmaps, `F12` human-to-AI element pinning & live AI highlight callouts, human-repro-to-Rust `vellum-test` generation, and `naga` WGSL/WebGL2/Mali `S0032` shader budget checks.
- **Zero-config discovery:** [`.mcp.json`](.mcp.json) registers `vellum-mcp serve` at the repo root, and [`skills/vellum-dev/SKILL.md`](skills/vellum-dev/SKILL.md) + [`skills/vellum-ui-qa/SKILL.md`](skills/vellum-ui-qa/SKILL.md) ship both in-repo and embedded inside `vellum-mcp`. See [`docs/devtools.md`](docs/devtools.md).

---

## Contributing & Upstreaming (Humans & AI Agents)

Contributions are welcome at <https://github.com/LeSplooch/Vellum>. Vellum is built to evolve through shared upstream fixes and reusable primitives rather than scattered downstream workarounds.

- **Working in Vellum directly:** Read [`CONTRIBUTING.md`](CONTRIBUTING.md) (and [`AGENTS.md`](AGENTS.md) / `CLAUDE.md` / `GEMINI.md` for AI coding agents). Keep framework crates 100% app-agnostic and verify the workspace, Clippy, and WASM checks pass before opening a PR.
- **Using Vellum from a downstream app with AI agents:** Drop this snippet into your application's `AGENTS.md`, `CLAUDE.md`, or `GEMINI.md` so agents install Vellum's MCP/DevTools tooling first and upstream reusable framework fixes cleanly:

```markdown
## Vellum tooling & upstream framework fixes
- **Install Vellum DevTools & MCP first** (if `vellum-mcp` is missing):
  `cargo install --git https://github.com/LeSplooch/Vellum vellum-mcp && vellum-mcp doctor`
  Register `vellum-mcp serve` (`vellum-mcp setup --client generic --install-skills <skills-dir>`)
  and run live apps with `VELLUM_DEVTOOLS=1` for screenshots, WCAG/layout/tofu audits,
  GPU X-ray picking, `F12` human pins, and WGSL/WebGL2 shader budget checks.
- **Upstream framework improvements:** When fixing a bug or adding a reusable widget,
  shader/FX mode, theme token, or platform capability in Vellum
  (`https://github.com/LeSplooch/Vellum`), implement it cleanly in Vellum (free of
  app-specific names, domain logic, or secrets), verify with `cargo test --workspace`
  and `cargo clippy --workspace --all-targets -- -D warnings`, and ask for confirmation
  to open an upstream pull request rather than leaving local workarounds in downstream code.
```

---

## License

Vellum is free software under the **[GNU General Public License, version 2](LICENSE)**, or (at your option) any later version (`GPL-2.0-or-later`). Copyright © 2026–2027 LeSplooch.

- **Why GPLv2+ (`GPL-2.0-or-later`):** Improvements to Vellum stay free and shared under copyleft when distributed, while the "or any later version" clause preserves full license compatibility with Apache-2.0-licensed Rust ecosystem crates (such as `winit`, `wgpu`/`naga`, and `cosmic-text`) via GPLv3.
- **Third-party assets:** Bundled fonts in `web/assets/fonts/` (`JetBrains Mono`, `Oxanium`) remain under the **SIL Open Font License 1.1** (`OFL-1.1`). See [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) and [`web/assets/fonts/OFL.txt`](web/assets/fonts/OFL.txt).

This program is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the [GNU General Public License](LICENSE) for more details.
