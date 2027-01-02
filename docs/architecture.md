# Vellum Technical Architecture

This document is the engineering reference for Vellum's crate boundaries, GPU memory layouts, shader register budgets, painter-order batching, text hot-path optimizations, design tokens, virtualized list indexing, runtime recovery invariants, and cross-platform native mobile bridges.

---

## 1. Crate Dependency DAG

Vellum enforces a strict acyclic layered architecture with zero circular dependencies and zero application-specific branding in framework crates:

```text
                           ┌──────────────┐
                           │    vellum    │  (umbrella + prelude + showcase)
                           └──────┬───────┘
         ┌────────────────────────┼────────────────────────┐
         ▼                        ▼                        ▼
 ┌──────────────┐         ┌──────────────┐         ┌──────────────┐
 │  vellum-app  │         │vellum-widgets│         │ vellum-test  │
 └──────┬───────┘         └──────┬───────┘         └──────┬───────┘
        │  ┌─────────────────────┼───────┬─────────┐      │
        ▼  ▼                     ▼       ▼         ▼      │
 ┌──────────────┐  ┌──────────┐  ┌───────────┐ ┌────────┐ │
 │vellum-platform│  │vellum-text│ │vellum-layout││vellum-anim││
 └──────┬───────┘  └────┬─────┘  └─────┬─────┘ └───┬────┘ │
        │               ▼              │           │      │
        │        ┌─────────────┐       │           │      │
        │        │vellum-render│◄──────┴───────────┴──────┘
        │        └──────┬──────┘       ▲
        │               │        ┌─────┴──────┐
        │               │        │vellum-theme│
        │               │        └─────┬──────┘
        ▼               ▼              ▼
      ┌──────────────────────────────────┐
      │           vellum-core            │
      └──────────────────────────────────┘
```

- **WASM-clean core stack**: `vellum-core`, `vellum-theme`, `vellum-anim`, `vellum-layout`, `vellum-render`, `vellum-text`, and `vellum-widgets` compile cleanly for `wasm32-unknown-unknown` without OS windowing or native thread dependencies.
- **OS & runtime layer**: `vellum-platform` isolates feature-gated desktop/mobile OS APIs behind `PlatformError`, and `vellum-app` owns the `winit` event loop, swapchain recovery, and `HeadlessRunner`.

---

## 2. Dense SoA `DrawList` & 16-Byte `DrawOp` Memory Layout

Traditional UI display lists store a tagged Rust `enum` whose size equals the largest variant plus padding, wasting cache lines on every textured glyph or simple rect. `vellum-render` separates painter-order sequencing from primitive payloads using a dense Structure-of-Arrays (SoA) layout in [`crates/vellum-render/src/draw_list.rs`](../crates/vellum-render/src/draw_list.rs):

| Buffer / Struct | Size | Contents |
| --- | :---: | --- |
| `DrawOp` | **16 B** | `aux: u64` (external texture ID or `CustomPipelineId`), `index: u32`, `kind: DrawOpKind` (`u8`) |
| `SdfInstance` | **144 B** | `9 × vec4<f32>`: `rect`, `radii`, `color_top`, `color_bot`, `shadow_color`, `shadow_params`, `sheen_params`, `border_color`, `clip_rect` |
| `TexInstance` | **80 B** | `5 × vec4<f32>`: `rect`, `uv`, `tint`, `params`, `clip_rect` |
| `FxInstance` | **80 B** | `5 × vec4<f32>`: `rect`, `color_a`, `color_b`, `params`, `clip_rect` |
| `CustomDrawCmd` | **44 B** | `pipeline: CustomPipelineId`, `rect: [f32; 4]`, `clip_rect: [f32; 4]`, `payload_offset: u32`, `payload_len: u32` |

### Key Invariants

- **Zero per-frame heap churn**: `DrawList::reset(logical_w, logical_h, scale_factor)` clears `ops`, `sdf_cmds`, `tex_cmds`, `fx_cmds`, `custom_cmds`, `custom_payload_bytes`, and `clip_stack` while preserving heap capacities across frames.
- **Clip-stack intersection & early CPU culling**: `push_clip(logical_rect)` intersects against the active physical clip rect; high-level emitters check `intersects_clip(px, pad_x, pad_y)` (accounting for outer shadow blur, bubble tail, and cloud lobes) before pushing any GPU instance.
- **Post-hoc overlay choreography**: `DrawList::animate_range(start_idx, opacity, dx, dy, scale, origin)` transforms already-recorded ranges across all 5 primitive types in place for spring enter/exit transitions on modals, menus, and popovers.

---

## 3. Shaders & Per-Corner SDF Packing (`30 <= 31` Inter-Stage Budget)

All three built-in WGSL shaders share `@group(0) @binding(0) var<uniform> u: Uniforms` (`viewport: vec2<f32>`, `time: f32`, `scale: f32`) and output **premultiplied linear RGBA** (`BlendState::PREMULTIPLIED_ALPHA_BLENDING`), allowing the renderer to bind uniforms once per pass across built-in pipeline switches.

### `sdf.wgsl` — 5 Modes + Per-Corner `f16x4` Radii Packing

Mobile GLES3 and WebGL2 downlevel adapters enforce a strict `max_inter_stage_shader_components = 31` limit between vertex and fragment stages. Passing 4 independent corner radii (`[tl, tr, br, bl]`) as an extra `vec4<f32>` would overflow that limit to 32 components.

`sdf.wgsl` packs the 4 radii into two `u32` lanes using WGSL `pack2x16float` in `vs_main` and unpacks them via `unpack2x16float` in `fs_main`:

| `VertexOut` Location | Type | Components | Purpose |
| --- | --- | :---: | --- |
| `@location(0)` | `vec4<f32>` | 4 | `local_pos.xy` + `half_size.zw` |
| `@location(1)` | `vec4<f32>` | 4 | `color_top` (linear RGBA) |
| `@location(2)` | `vec4<f32>` | 4 | `color_bot` (linear RGBA) |
| `@location(3)` | `vec4<f32>` | 4 | `shadow_color` (linear RGBA) |
| `@location(4)` | `vec4<f32>` | 4 | `shadow_params` (`ox, oy, blur, spread`) |
| `@location(5)` | `vec4<f32>` | 4 | `sheen_params` (`sheen_alpha, tail_dir, border_w, packed_mode`) |
| `@location(6)` | `vec4<f32>` | 4 | `border_color` (linear RGBA) |
| `@location(7) @interpolate(flat)` | `vec2<u32>` | **2** | `pack2x16float(radii.xy)`, `pack2x16float(radii.zw)` |
| **Total** | | **30** | **Strictly `30 <= 31`** (GLES3 / WebGL2 safe) |

Supported SDF modes (`sheen_params.w`):
- `0.0`: Rounded box with per-corner radii, vertical gradient, soft Gaussian outer shadow, optional seamless curved bubble tail (`-1 / 0 / +1`), top-edge sheen, and hairline border.
- `1.0`: Recessed inset well with soft inner shadow.
- `2.0`: Radial ambient light bleed pool with vertex-side pulse.
- `3.0`: Candlelit dust-mote ember sprite.
- `4.0+`: Starlit Silk Wave cloud bubble with harmonic lobes and optional trailing pearl orbs.

Vertex expansion computes tight asymmetric shadow padding (`blur * 2.15 + max(spread, 0.0)` only along directions with an active outer shadow) and clips quad vertices directly against `clip_rect` before NDC conversion.

### `tex.wgsl` — Glyphs, Icons & External Images

- **Alpha-mask mode (`params.y > 0.5`)**: Applies polarity-aware optical gamma (`mix(0.68, 1.04, smoothstep(0.04, 0.45, fg_luma))`) so dark-on-light stems gain crisp optical weight while light-on-dark glyphs avoid halo bloom under linear-to-sRGB blending.
- **Full RGBA mode (`params.y <= 0.5`)**: Samples avatars, photos, color emojis, and sprites with analytical SDF rounded-corner clipping and optional soft edge feathering (`params.w`).

### `fx.wgsl` — 18-Mode Procedural GPU Effects

| Mode | Effect | Primary Usage |
| :---: | --- | --- |
| `0` | Ambient light bleed pool | Atmospheric accent spill |
| `1` | 2-layer jitter particle spoiler veil | Animated reveal masks |
| `2` | 270° radial arc gauge with rounded caps | Dashboard & DAW telemetry gauges |
| `3` | Expanding ripple ring | Touch / click ripples |
| `4` | Discrete dust-mote ember sprite | Ambient particle accents |
| `5` | Rotating dual-ring luminous orb | Activity / loading beacons |
| `6` | Raytraced 3D metallic embossed coin | Interactive 3D accents |
| `7` | Raymarched 3D sculpted die | Interactive 3D accents |
| `8` | Theatrical spotlight & impact starburst flare | Celebratory transitions |
| `9` | 360° circular progress ring (12 o'clock clockwise) + optional handle dot | Progress rings, timers, and circular dials |
| `10` | Sub-pixel anti-aliased analytical vector line segment (gradient-capable) | Live charts, sparklines, waveforms, and HUD hatches |
| `11` | Anti-aliased sloped area trapezoid with vertical gradient | Analytical GPU area charts & sparkline fills |
| `12` | Analytical 45° chamfered HUD rectangle SDF with per-corner bitmask | Beveled cockpit frames, meters, badges, and HUD scrollbars |
| `13` | Single-quad procedural tactical HUD grid + radial core glow + scanline | Full-screen HUD backdrops in one GPU draw |
| `14` | Analytical partial circular arc ring with wrap-free radial endcaps | Counter-rotating orbital reactor rings & radial scales |
| `15` | Live rotating radar sweep cone with concentric rings and leading beam | Orbital radar widgets & spatial scanners |
| `16` | Volumetric atmospheric depth backdrop (dual drifting lobes + optical vignette + IGN dither) | Single-quad ambient depth canvases (`draw_atmospheric_backdrop`) |
| `17` | Interactive pointer-reactive specular spotlight & edge glow (rounded/chamfered SDF) | Tactile card & HUD panel hover lighting (`draw_interactive_surface`, `draw_hud_spotlight`) |

---

## 4. Flat-Scratch Spatial Painter-Order Batcher

[`SpatialBatcher`](../crates/vellum-render/src/batcher.rs) minimizes GPU draw calls and pipeline switches without breaking alpha blending or Z-order:

- **Flat-memory pool**: Stores batches in `Vec<BatchMeta>` with intrusive singly-linked lists into flat `Vec<ItemNode>` and `Vec<SubboxNode>` arenas—zero nested `Vec<Vec<...>>` heap allocations across frames.
- **Bounded spatial lookback**: For each clipped primitive AABB, the batcher scans backward up to `MAX_BATCH_LOOKBACK = 64` batches. It records the earliest compatible batch of the same `RunKind` it can reach without crossing any overlapping batch.
- **Multi-subbox overlap precision**: Each batch tracks up to `MAX_SUBBOXES_PER_BATCH = 64` tight spatial subboxes (merging nearby items via `subboxes_close`, falling back to the union `bbox` on overflow). This lets interleaved non-overlapping columns (e.g., left sidebar + center cards + right list) collapse into shared instanced draws while any overlapping translucent stack preserves exact sequential order.
- **Equivalence invariant**: `SpatialBatcher::pack_batched` is verified pixel-for-pixel (`max_diff == 0`) against `pack_sequential` in headless GPU tests.

---

## 5. `CustomDrawPass` Z-Order Interleaving

Applications register custom `wgpu::RenderPipeline` passes on `Renderer::custom_pipelines_mut()` (typically in `VellumApp::init`) and schedule them with `DrawList::push_custom(pipeline_id, logical_rect, payload_bytes)`:

1. **Strict Z-barrier in `SpatialBatcher`**: `RunKind::Custom(id)` never merges into an earlier batch, and its clipped bounding box blocks any subsequent overlapping SDF/Tex/FX primitive from hoisting behind it.
2. **Pre-pass preparation**: Before opening the `wgpu::RenderPass`, `Renderer` invokes `CustomDrawPass::prepare(&CustomPrepareContext)` once per active `CustomPipelineId`, supplying all queued `CustomDrawItem`s (`rect` and `clip_rect` already scaled to physical pixels) so custom passes can lazily build/rebuild pipelines for `ctx.format` and upload uniform/vertex buffers once per frame.
3. **Hardware scissor & state restoration**: During pass replay, `Renderer` clamps `cmd.clip_rect` to viewport bounds, calls `rp.set_scissor_rect(sx, sy, sw, sh)`, executes `pass.draw(&mut CustomDrawContext)`, restores the scissor rect to `(0, 0, width, height)`, and invalidates cached `uniform_bound` / `last_kind` flags so the next built-in run cleanly re-binds its own pipeline and `@group(0)` uniforms.

---

## 6. `TextureAtlas` & External Texture Management

[`TextureAtlas`](../crates/vellum-render/src/atlas.rs) pairs a CPU-backed shelf-packed RGBA8 atlas with an LRU external texture store:

- **Shelf packing & partial uploads**: Default `2048 × 2048` (clamped to `1024..=4096` and device `max_texture_dimension_2d`). Tracks `[dirty_min_y, dirty_max_y)` so `Renderer::upload_atlas` uploads only mutated horizontal row bands. Automatically compacts when `overflowed` or `usage_pct() >= 94.0%`, notifying `VellumApp::on_atlas_reset`.
- **O(1) external dirty generation tracking**: Every external insert, update, or eviction increments `external_generation: u64`. `Renderer::sync_external_textures` checks `synced_external_generation == ext_gen && gpu_externals.len() == atlas.external_count()` to skip all external texture work in **O(1)** on steady frames.
- **LRU memory budget**: Caps standalone external images at **96 MiB** on desktop and **48 MiB** on Android (`set_max_external_bytes` configurable).
- **Alpha-weighted mipmaps & pixel-art mode**: External textures with `generate_mipmaps = true` build up to 5 mip levels using premultiplied alpha-weighted box filtering (preventing dark fringes around transparent edges); textures with `nearest = true` bind a dedicated nearest-neighbor sampler.
- **Zero-copy animated frames**: `ExternalPixels::Shared(Arc<[u8]>)` allows background decoders to swap frame buffers without cloning megabytes of RGBA bytes.

---

## 7. `TextEngine` Hot Path & Pluggable Typography

[`TextEngine`](../crates/vellum-text/src/engine.rs) wraps `cosmic-text` + `swash` with three critical hot-path optimizations:

1. **Reusable scratch `cosmic_text::Buffer`**: A single `Buffer` is reused across all cache misses and layout queries (clearing lines before updating metrics/wrap), retaining internal `Buffer::lines` heap capacity.
2. **Zero-clone `shaped_cache` hits**: Split internal ownership (`caches`, `rasterizer`, `sprites`) allows `draw()` to borrow `&CachedShapedRun` immutably while mutating `sprites`, `rasterizer`, `atlas`, and `draw_list`—eliminating per-frame `Vec` and `String` clones even when runs contain color emojis or inline custom sprites.
3. **Fast clip-rect early culling**: Both pre-shape geometric checks and exact cached bounding-box checks test against `draw_list.current_clip_rect()` before rasterizing or emitting glyphs, tracking skipped draws in `TextCacheStats::culled_draws`.
4. **Bounded O(N) cache eviction**: Both `measure_cache` and `shaped_cache` cap at `CACHE_CAP = 4096` entries and evict the older half via `select_nth_unstable` in O(N) average time.
5. **Pluggable fonts & capabilities**: `FontConfig` / `FontRegistry` load caller-bundled `FontFaceBytes` and optional targeted mobile system font paths (`ANDROID_TARGETED_FONT_PATHS`, `IOS_TARGETED_FONT_PATHS`), resolving weight/italic snapping and `FAKE_ITALIC` synthesis through `FamilyCapabilities`.
6. **Zero-allocation sprite segmentation**: `InlineSpriteState` + `segment_text` scan custom sprite tokens and Unicode emoji spans into Private-Use-Area sentinels with deduplicated async asset requests.

---

## 8. `Theme` Design Tokens & Velvet Dark Parity

[`vellum-theme`](../crates/vellum-theme/src/tokens.rs) eliminates hardcoded colors from widgets by driving every surface, border, sheen, shadow, radius, spacing step, type size, and spring curve from `&Theme`:

- **5-tier spatial elevation (`Elevation`)**: `Z0Canvas` → `Z0Well` (inset sunken well) → `Z1Pane` (side/navigation panes) → `Z2Card` (content cards/tiles) → `Z3Elevated` (modals/menus/popovers).
- **Default theme (when no artistic direction is specified)**: `Theme::default()` and `Theme::for_scheme(ColorScheme::Dark)` return `Theme::jarvis_overdrive()` (Space-JARVIS MK-IV / Tiberius HUD). Apps with their own visual direction or existing brand override `ctx.theme` in `VellumApp::init`.
- **Velvet Dark 1:1 token parity**: Preserves exact matte dark-violet surfaces (`#0C0A14` canvas, `#120E1F` well, `#171326` pane, `#221C38` card, `#292140` elevated), warm candlelight gold (`#FFD07D` / `#E89F45`), soft lavender (`#D9B6FF`), sage mint (`#9FF0D1`), blush rose (`#FFA7BD`), and velvety top-edge sheen alphas.
- **Eight curated built-in presets**:
  - `Theme::jarvis_overdrive()` *(default)*, `Theme::jarvis_calm()`, `Theme::jarvis_ai_active()`, `Theme::jarvis_elevated()` — Four adaptive Space-JARVIS MK-IV / Tiberius HUD moods accented with signature `#FFB22E` gold.
  - `Theme::velvet_dark()` — Dark spatial depth with warm ambient glow pools.
  - `Theme::daylight_paper()` — Crisp warm parchment light mode (WCAG AA+) with crisp 1px hairlines.
  - `Theme::obsidian_studio()` — Neutral pro-tool/DAW dark charcoal (`Density::Compact`, tight radii).
  - `Theme::high_contrast()` — Pure-black WCAG AAA (`>= 7.0:1`) accessible theme with high-visibility borders.
- **Live interpolation & JSON serde**: `Theme::lerp(&other, t)` smoothly interpolates all colors, shadows, borders, radii, spacing, typography, spring parameters, and `custom_colors` map entries for animated theme switching. `Theme::lerp_oklch(&other, t)` performs perceptually uniform shortest-arc OKLCH transitions, backed by zero-dependency `Color::to_oklch`/`from_oklch`/`ensure_contrast` and `Theme::readable_muted`/`readable_accent`.
- **Formidable widget primitives (`vellum-widgets`)**: `typography` (semantic text helpers + `PROSE_MAX_MEASURE_DP` `draw_prose`), `states` (`draw_empty_state`, `draw_error_state`, `draw_skeleton_rect`/`draw_skeleton_lines`, cadence-aware `FreshnessState` + `draw_freshness_badge`), and `command_palette` (keyboard-first `Ctrl+K`/`⌘K` `CommandPaletteState`/`draw_command_palette`/`handle_command_palette_event` with opaque Z3 shell and `HoverPillTracker`).

---

## 9. `VirtualList` O(visible) Indexing

[`VirtualListState`](../crates/vellum-widgets/src/virtual_list.rs) decouples widget emission cost from dataset size so 10,000–100,000+ row lists emit only ~12–20 visible rows per frame:

- **Uniform fixed-height mode (`VirtualListState::uniform`)**: Computes `visible_index_range` in **O(1)** arithmetic with zero per-row storage allocation.
- **Variable-height mode (`VirtualListState::variable`)**: Maintains a contiguous `prefix_sums: Vec<f32>` table and locates `[first_vis, end_vis)` in **O(log N)** via allocation-free binary partition search (`collect_binary_partition`), with O(1) amortized `push_row_height`.
- **Overscan & physics**: Pads visible bounds by `overscan` rows (`DEFAULT_OVERSCAN = 2`), integrates `MomentumScroll` (desktop wheel impulse, touch fling decay, configurable `sticky_to_bottom` pinning, ±56dp damped `rubber_band` overscroll, and cubic-out `scroll_to_index_smooth`), clips strictly to `viewport`, and overlays a draggable themed scrollbar.

---

## 10. `vellum-app` Runtime, Recovery & Platform Invariants

[`crates/vellum-app`](../crates/vellum-app/src/lib.rs) hardens the `winit` + `wgpu` lifecycle across desktop and mobile quirks:

### Windows GL `SetPixelFormat` Isolation & Backend Ordering

On Windows, `wgpu_hal::gles::create_surface` invokes Win32 `SetPixelFormat` on the `HWND`, which permanently corrupts subsequent DX12 or Vulkan swapchains on that window. [`backend_candidates`](../crates/vellum-app/src/backend.rs) enforces a strict invariant: **`wgpu::Backends::GL` is NEVER combined with `DX12` or `VULKAN` in a single `wgpu::Instance`** (verified via `GpuBackendAttempt::violates_gl_isolation()`). Each attempt builds an isolated `InstanceDescriptor`:

- **Windows**: `DX12-hp (FXC)` → `DX12-lp (FXC)` → `Vulkan-hp` → `Vulkan-lp` → `DX12-WARP (FXC)` → `GL-lp` (DX12 explicitly sets `Dx12Compiler::Fxc` so stock Windows hosts lacking `dxcompiler.dll` initialize cleanly).
- **Linux**: `Vulkan-hp` → `Vulkan-lp` → `GL-lp` → `Vulkan-sw` → `GL-sw`.
- **macOS / iOS**: `Metal-hp` → `Metal-lp`.
- **Android**: `Vulkan-hp` → `GL-lp`.
- **WASM**: `WebGpu-hp` → `GL-lp`.

`WGPU_BACKEND` (`dx12`, `vulkan`, `metal`, `gl`, `warp`) overrides probing deterministically. Presentation selects `(Fifo, latency=2)` on Windows/Android/iOS/WASM for compositor stability and `Mailbox > FifoRelaxed > Fifo` (`latency=1`) on Linux/macOS.

### `SurfaceErrorTracker` Escalation & Circuit Breaker

[`SurfaceErrorTracker`](../crates/vellum-app/src/surface_recovery.rs) prevents transient driver hiccups from crashing while blocking infinite GPU reinit storms:

| `SurfaceErrorKind` | Retry Next Frame | Reconfigure Surface | Full GPU Reinit |
| --- | :---: | :---: | :---: |
| `Timeout` | `< 4` consecutive | `4..7` | `>= 8` |
| `Lost` / `Outdated` | — | `< 3` | `>= 3` |
| `OutOfMemory` / `Other` | — | `1` | `>= 2` |

- **Circuit breaker**: Enforces a minimum **5-second cooldown** between full GPU reinits and at most **3 reinits per rolling 60-second window**, returning `RecoveryAction::CircuitOpenWait` once exhausted.
- **Warm suspend/resume recovery**: On mobile/desktop resume, `decide_reused_surface` validates surface re-attachment and calls `atlas.mark_all_used_dirty()` (plus `mark_external_dirty()` on GPU reinit) so textures never appear blank after OS context suspension.

### Focus Guard, Zero-Idle Pacing, Input & Telemetry

- **`StartupFocusGuard`**: Supports unfocused/minimized background relaunches without stealing OS focus, promoting only on deliberate pointer motion (`>= 24px`) or explicit user interaction.
- **Zero-idle `RedrawSchedule`**: Sleeps in `ControlFlow::Wait` (**0 FPS idle**) when clean, wakes instantly via thread-safe `WakeProxy`, paces animations at the monitor's live refresh rate (`24..=480 Hz`), and caps ambient continuous FX at `AppConfig::continuous_fx_hz` (default `30 Hz`).
- **`keymap`**: Translates `winit` events into `UiEvent` while preserving dead-key + Space composition, AZERTY AltGr characters, native file drag-and-drop (`FileHovered`/`FileDropped`/`FileHoverCancelled`), and OS `ThemeChanged`.
- **`PerfRing`**: Lock-free 256-frame ring buffer tracking CPU/GPU/acquire latencies, op counts, draw runs, surface errors, atlas usage, and `TextCacheStats`, flushed every 15 seconds (and on suspend) via `VellumApp::on_telemetry_flush`.
- **Multi-window**: `WindowActionQueue` pre-allocates monotonic non-primary `WindowId` handles from `EventCtx` / `FrameCtx` for deterministic auxiliary window spawning, title updates, fullscreen/always-on-top toggles, focus/raise, and closing.

---

## 11. Reusable Android & iOS Native Bridges

Both mobile bridges are completely generic and free of hardcoded application IDs:

### Android (`platform/android/VellumBridge.kt` + `crates/vellum-platform/src/android.rs`)

- Drop `VellumBridge.kt` into your Android project, adjust its `package` line, instantiate `VellumBridge(this)` in `Activity.onCreate` (prior to `STARTED` so `ActivityResultContracts` register), and expose a getter on your `GameActivity`.
- Call `vellum_platform::android::init(&android_app, AndroidBridgeConfig::new("com.example.app.VellumBridge", "myapp"))` in Rust; `vellum-platform` binds every `external fun` callback dynamically via JNI **`RegisterNatives`** so zero package names are hardcoded in Rust.
- Bridges clipboard (text/images/file URIs), Storage Access Framework open/folder/save pickers, haptics, hidden-`EditText` soft keyboard + UTF-16 cursor sync, `WindowInsetsAnimationCompat` safe-area & IME bottom insets, notification channels, OS dark/high-contrast/reduced-motion queries, and `moveTaskToBack`.

### iOS / iPadOS (`platform/ios/VellumIosBridge.m` + `crates/vellum-platform/src/ios.rs`)

- Compile `VellumIosBridge.m` with ARC (`-fobjc-arc`) in your iOS app's `build.rs` and link `UIKit`, `Foundation`, `UniformTypeIdentifiers`, and `UserNotifications`.
- Communicates with `crates/vellum-platform/src/ios.rs` over a clean `extern "C"` ABI (`vellum_ios_on_insets_changed`, `vellum_ios_on_text_changed`, `vellum_ios_on_text_submitted`, `vellum_ios_on_files_picked`, `vellum_ios_on_folder_picked`, `vellum_ios_on_color_scheme_changed`).
- Bridges `UIPasteboard`, `UIDocumentPickerViewController`, `UIImpactFeedbackGenerator`/`UINotificationFeedbackGenerator`, hidden `UITextField` IME + UTF-16 cursor sync, `safeAreaInsets` + keyboard frame notifications, `UNUserNotificationCenter`, and `UITraitCollection` / `UIAccessibilityDarkerSystemColorsEnabled` theme detection.
