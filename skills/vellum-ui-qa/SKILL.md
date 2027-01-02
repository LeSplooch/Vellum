---
name: vellum-ui-qa
description: Use before calling a Vellum UI feature, layout fix, theme change, or custom widget done — when verifying responsive breakpoints (360px mobile to 1280px+ desktop), WCAG 2.1 text contrast, missing glyph tofu, overlapping/clipped text, dead interactive controls, or pixel regression stability using Vellum DevTools & MCP.
---

# Vellum UI Visual & Interactive QA Pass

Run this deterministic pass before claiming any Vellum UI change works. Do not rely on `cargo check` or eyeballing a single desktop screenshot.

## 1. Responsive matrix & automated audit

Run `vellum_viewport_matrix` across Mobile (`360×800`), Tablet (`768×1024`), and Desktop (`1280×800`) with `audit: true`:

- **Zero `Error` findings** required for:
  - `layout_overflow` (controls or text escaping viewport / `safe_rect`)
  - `overlap` (colliding text spans or sibling interactive controls)
  - `tofu_glyph` (any `.notdef` missing glyph)
  - Severe `contrast` failures (`< 2.5:1`)
- Review every `Warning` (`contrast` `< 4.5:1` AA normal / `< 3.0:1` large, horizontal `text_clipping`, undersized mobile `touch_target` `< 40dp`, high `atlas` usage `>= 85%`, poor GPU batching ratio, `jank_33ms > 0`).
- When a `contrast` finding triggers, use its `suggested_fg_hex` (computed via `Color::ensure_contrast` in perceptual OKLCH) or `Theme::readable_muted` / `Theme::readable_accent`.

## 2. Visual + Set-of-Marks inspection

Capture `vellum_screenshot(annotate=true)` on the primary view and any secondary modal/drawer/tab states:

- Confirm visual hierarchy, spacing, alignment, chamfer/radius coherence, and no accidental blank panels or clipped badges.
- If anything looks suspicious at a pixel, call `vellum_pick(x, y)` to inspect the exact stacked SDF/Tex/FX/Custom `DrawOp`s and exact sRGB hex pixel under that coordinate.

## 3. Real interaction verification (catch dead controls)

Drive every changed control with `vellum_act`:

- Target controls semantically (`click_target` with `#N`, A11y label, or text) plus keyboard traversal (`press_key: "Tab"`, `"Enter"`, `"Escape"`).
- Inspect the returned `ActionDiff`: verify `pixel_changed_ratio > 0.0` OR expected `added_text`/`removed_text`/`focus_after`/`changed_a11y_labels`.
- Check `vellum_inbox` afterwards for any unexpected `gpu_error`, `telemetry_alert`, or human pins.

## 4. Pixel regression & permanent Rust test

- Before refactoring a visual component, save a baseline via `vellum_diff(action="save", name="before")`.
- After editing, run `vellum_diff(action="compare", name="before")` and inspect the inline diff heatmap PNG to confirm only intended regions moved.
- For complex repro flows, use `vellum_record_test` (`start` -> flow -> `stop`) and commit the generated `vellum_test::HeadlessHarness` + `InputScript` test.

## 5. Shader & workspace invariants

- If any `.wgsl` file changed, run `vellum_shader_check` (confirm `valid_wgsl`, `valid_webgl2_glsl`, `mali_s0032_safe`, `within_component_budget <= 30`).
- Finish with the workspace suite:
  `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo check -p vellum --no-default-features --target wasm32-unknown-unknown`
