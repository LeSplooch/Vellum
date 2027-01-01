# Vellum

**Vellum** is a 100% pure-Rust, GPU-accelerated, multi-platform application and UI framework built on `wgpu`, `winit`, `taffy`, and `cosmic-text`, with native OS integration across **Linux, Windows, macOS, Android, iOS/iPadOS, and WebAssembly**.

Designed for tactile, spatial-depth interfaces that stay crisp from 60 Hz laptops to 480 Hz displays and idle at **0 FPS** when nothing is animating.

---

## Highlights

- **Analytical GPU Rendering**: Single-pass per-corner rounded-rect SDFs (5 modes including soft Gaussian shadows, recessed inset wells, ambient glow pools, candle embers, and silk cloud bubbles, plus zero-switch batched micro-FX and early transparent/empty CPU draw culling), optical-gamma textured quads, and a 16-mode procedural GPU FX shader (including 360° progress rings, analytical vector line segments, sloped area trapezoids, 45° chamfered HUD panels, single-quad tactical HUD grids, segmented partial arcs, and live rotating radar sweeps)—packed within the strict `30 <= 31` GLES3/WebGL2 inter-stage register budget.
- **Dense SoA Display List & Spatial Batcher**: 16-byte `DrawOp` painter-order stream backed by contiguous Structure-of-Arrays instance buffers and a flat-scratch `SpatialBatcher` (zero nested heap allocations) that merges non-overlapping draws while preserving exact translucent Z-order.
- **Z-Ordered Custom WGSL Passes**: Register arbitrary `wgpu::RenderPipeline` passes via `CustomDrawPass` / `CustomPipelineRegistry` and interleave them at any Z layer inside a UI layout with automatic hardware scissor clipping and state restoration.
- **High-Throughput Text & Sprites**: `TextEngine` (`cosmic-text` + `swash`) with a reusable scratch `Buffer`, zero-clone `shaped_cache` hits even with color emojis and inline sprites, pre-raster clip-rect culling, and pluggable `FontConfig` (zero hardcoded app fonts).
- **100% Theme-Driven Widget Library**: JSON-serializable, `Theme::lerp`-interpolatable design tokens shipping 4 curated presets (`Velvet Dark`, `Daylight Paper`, `Obsidian Studio`, `High Contrast`), `MotionIntensity` scaling, tactile spring choreography (`ParticlePool`, `SquashSpring`, `StaggerConfig`, `AnimatedPresence`), and widgets spanning playful buttons, spring toggles, tri-state checkboxes, radios, sliders, liquid segmented controls, 270° FX radial gauges, 360° FX progress rings, tabs, dropdowns, grapheme-safe text inputs, `SplitPane`, spring enter/exit overlays, and an **O(visible) 100,000+ row `VirtualList`**.
- **Platform-Hardened Runtime**: Isolated GPU backend probing (strict Windows GL `SetPixelFormat` isolation + DX12 FXC fallback), `SurfaceErrorTracker` escalation with a 5s / 3-per-60s reinit circuit breaker, warm mobile suspend/resume atlas recovery, `StartupFocusGuard`, dynamic refresh-rate pacing, and reusable Kotlin (`VellumBridge.kt`) and Objective-C (`VellumIosBridge.m`) native mobile bridges.

---

## Workspace Architecture (11 Crates)

| Crate | Layer | Responsibility |
| --- | --- | --- |
| [`vellum-core`](crates/vellum-core) | Foundation | `Rect`, `Point`, `Size`, `Edges`, `CornerRadii`, sRGB/linear `Color` + WCAG contrast, `ColorScheme`, `ViewportClass`, `UiEvent`, `InputState`, `FocusManager`, `A11yTree` |
| [`vellum-theme`](crates/vellum-theme) | Design System | `Theme`, `Elevation`, `SurfaceStyle`, `SemanticPalette`, `RadiiTokens`, `SpacingTokens`, `TypographyTokens`, `MotionTokens`, `MotionIntensity`, `Density`, `Theme::lerp`, 4 built-in presets |
| [`vellum-anim`](crates/vellum-anim) | Motion | `Ease`, `SpringF32`, `SpringVec2`, `SpringColor`, `SquashSpring`, `ImpulseSpring`, `StaggerConfig`, `ScrollLean`, `ParticlePool`, `AnimatedPresence`, `MotionPreset`, `AnimTelemetry`, bounded keyed `AnimBank`, `MomentumScroll`, `GestureTracker`, `FloatingBurst`, `FrameScheduler` |
| [`vellum-layout`](crates/vellum-layout) | Layout | Zero-realloc `FlexTree` (`taffy` flexbox + CSS grid wrapper) and adaptive 3-pane desktop / 2-pane tablet / 1-pane mobile shell (`compute_shell_rects`) |
| [`vellum-render`](crates/vellum-render) | GPU Engine | Dense SoA `DrawList` (with transparent/empty culling, analytical lines/polylines/area trapezoids, chamfered HUD rects, tactical grids, partial arcs, radar sweeps & micro-FX), `sdf.wgsl` / `tex.wgsl` / `fx.wgsl` (16 modes), `CustomDrawPass`, flat-scratch `SpatialBatcher`, shelf-packed `TextureAtlas` + LRU external textures, 61 vector `CoreIcon`s, live & headless `Renderer` |
| [`vellum-text`](crates/vellum-text) | Typography | Pluggable `FontConfig`/`FontRegistry`, zero-clone `TextEngine`, inline sprite/emoji hooks, clip culling, `SingleLineHitMap` / `MultilineHitMap` |
| [`vellum-widgets`](crates/vellum-widgets) | UI Controls | Theme-driven surfaces, playful buttons, toggles, checkboxes, radios, sliders, liquid segmented pills, `HoverPillTracker`, progress bars, 270° FX radial gauges, 360° FX progress rings, GPU `charts`, `data_table`, tactical `hud` primitives (`draw_hud_panel`, `draw_hud_badge`, `draw_hud_meter`, `draw_hud_brackets`, `draw_hud_reactor`, `draw_hud_top_rail`), `draw_particles`, tabs, dropdowns, grapheme-safe text inputs, `ScrollArea`, `SplitPane`, `VirtualList`, spring enter/exit overlays |
| [`vellum-platform`](crates/vellum-platform) | OS Bridges | Feature-gated clipboard, native file dialogs, notifications, system tray, shell/app dirs, OS prefs, optional webview, mobile haptics/IME/insets, dynamic JNI Android & UIKit iOS bridges |
| [`vellum-app`](crates/vellum-app) | Runtime | Hardened `winit` + `wgpu` `Runner`, `VellumApp`, `AppConfig`, `WakeProxy`, multi-window `WindowActionQueue` (spawn/close/title/fullscreen/always-on-top/focus), GPU backend isolation, `SurfaceErrorTracker`, `StartupFocusGuard`, `PerfRing`, `HeadlessRunner` |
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
vellum = { version = "0.1", default-features = false }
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

## Theme Customization & Live Interpolation

Every token in `Theme` is plain data, JSON-serializable (`serde`), and smoothly interpolatable via `Theme::lerp`:

```rust
use vellum::prelude::*;

// Pick one of 4 curated presets or mutate tokens directly:
let mut custom = Theme::obsidian_studio();
custom.palette.primary = Color::from_hex(0xFF8C42);
custom.palette.custom_colors.insert("meter_peak".into(), Color::from_hex(0xFF4D6D));
custom.radii.card = 12.0;
custom.density = Density::Compact;

// Smoothly cross-fade any two themes frame-by-frame:
let blended = Theme::velvet_dark().lerp(&Theme::daylight_paper(), Ease::CubicOut.eval(0.5));
```

---

## Interleaving a Custom WGSL Render Pass

Register any `wgpu::RenderPipeline` inside `VellumApp::init` and schedule it at the exact painter Z layer via `ctx.draw.push_custom`:

```rust
use vellum::prelude::*;

struct MyShaderPass { /* pipeline, bind group, uniform buffer */ }

impl CustomDrawPass for MyShaderPass {
    fn prepare(&mut self, ctx: &CustomPrepareContext<'_>) {
        // Lazily build pipeline for `ctx.format` and upload per-frame uniforms from `ctx.items`.
        let _ = ctx;
    }

    fn draw(&mut self, ctx: &mut CustomDrawContext<'_, '_>) {
        // Hardware scissor is pre-clamped to `ctx.clip_rect`; Vellum restores state on return.
        let _ = ctx;
    }
}

// Inside VellumApp::init:
//   let pass_id = ctx.renderer.custom_pipelines_mut().register(MyShaderPass::new());
// Inside VellumApp::render:
//   draw_well(ctx.draw, theme, well_rect, theme.radii.well);
//   ctx.draw.push_clip(well_inner);
//   ctx.draw.push_custom(pass_id, well_inner, payload_bytes);
//   ctx.draw.pop_clip();
//   draw_badge(ctx.draw, ctx.text, ctx.atlas, theme, overlay_pos, "HUD ON TOP", None);
```

See [`SpectrumAnalyzerPass`](crates/vellum/src/showcase.rs) in `StudioMixerApp` for a complete working 32-band spectrum analyzer + dual-trace oscilloscope WGSL pass.

---

## Platform Support Matrix

| Platform | GPU Backends | Windowing / Native Integration | Status |
| --- | --- | --- | --- |
| **Linux** (X11 / Wayland) | Vulkan, GLES/OpenGL (+ software fallback) | `winit`, `arboard` (wayland-data-control), `rfd` (xdg-portal), `notify-rust`, `ksni` | Supported |
| **Windows** | DX12 (FXC), Vulkan, DX12 WARP, isolated GL | `winit`, `arboard`, `rfd`, `notify-rust`, `tray-icon`, Win32 dark/high-contrast | Supported |
| **macOS** | Metal | `winit`, `arboard`, `rfd`, `notify-rust`, `tray-icon` | Supported |
| **Android** | Vulkan, GLES3 | `winit` (`android-game-activity`) + reusable [`platform/android/VellumBridge.kt`](platform/android/VellumBridge.kt) via dynamic JNI `RegisterNatives` | Supported |
| **iOS / iPadOS** | Metal | `winit` + reusable [`platform/ios/VellumIosBridge.m`](platform/ios/VellumIosBridge.m) (`UIKit` / `UserNotifications`) | Supported |
| **Web / WASM** | WebGPU, WebGL2 (`30 <= 31` inter-stage budget) | Core + Theme + Anim + Layout + Render + Text + Widgets (`--no-default-features`) | Core Checked |

---

## Running Examples, Tests & Benchmarks

### Showcase Examples

```bash
# Interactive widget gallery + live 4-theme switcher + 10,000-row VirtualList
cargo run -p vellum --example gallery

# Compact DAW mixer (Obsidian Studio) + live custom WGSL stereo spectrum & oscilloscope
cargo run -p vellum --example studio_mixer

# Light-mode analytics dashboard (Daylight Paper) + FX gauges + SplitPane + 10,000-row table
cargo run -p vellum --example dashboard
```

### Tests, Lints & WASM Verification

```bash
# Run full workspace unit & headless GPU test suite
cargo test --workspace

# Zero-warning Clippy verification across lib, tests, and examples
cargo clippy --workspace --all-targets -- -D warnings

# Verify WebAssembly core/render/text/widgets build
cargo check -p vellum --no-default-features --target wasm32-unknown-unknown
```

---

## Contributing & Upstreaming (Humans & AI Agents)

Contributions are welcome at <https://github.com/LeSplooch/Vellum>. Vellum is meant to evolve through shared upstream fixes and reusable primitives rather than private downstream workarounds.

- **Working in Vellum directly:** Read [`CONTRIBUTING.md`](CONTRIBUTING.md) (and [`AGENTS.md`](AGENTS.md) / `CLAUDE.md` / `GEMINI.md` for AI coding agents). Keep framework crates 100% app-agnostic and run the workspace, Clippy, and WASM checks before opening a PR.
- **Using Vellum from a downstream app with AI agents:** Drop this snippet into your application's `AGENTS.md`, `CLAUDE.md`, or `GEMINI.md` so agents know to upstream reusable Vellum fixes and widgets rather than burying local workarounds:

```markdown
## Vellum dependency — upstream framework fixes
When fixing a bug or adding a reusable widget, shader/FX mode, theme token, or
platform capability in Vellum (`https://github.com/LeSplooch/Vellum`), implement
it cleanly in Vellum (free of app-specific names, domain logic, or secrets),
verify with `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings`,
and ask for confirmation to open an upstream pull request rather than leaving
local workarounds in downstream code.
```

---

## License

Vellum is free software under the **[GNU General Public License, version 2](LICENSE)**, or (at your option) any later version (`GPL-2.0-or-later`). Copyright © 2026–2027 LeSplooch.

- **Why GPLv2+ (`GPL-2.0-or-later`):** Improvements to Vellum stay free and shared under copyleft when distributed, while the "or any later version" clause preserves full license compatibility with Apache-2.0-licensed Rust ecosystem crates (such as `winit`, `wgpu`/`naga`, and `cosmic-text`) via GPLv3.
- **Third-party assets:** Bundled fonts in `web/assets/fonts/` (`JetBrains Mono`, `Oxanium`) remain under the **SIL Open Font License 1.1** (`OFL-1.1`). See [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) and [`web/assets/fonts/OFL.txt`](web/assets/fonts/OFL.txt).

This program is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the [GNU General Public License](LICENSE) for more details.
