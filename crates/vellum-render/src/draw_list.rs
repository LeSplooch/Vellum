//! Dense Structure-of-Arrays (SoA) per-frame [`DrawList`] preserving exact painter's Z-order
//! across SDF boxes, textured quads, external images, 18-mode procedural FX, and custom WGSL passes.

use bytemuck::{Pod, Zeroable};
use vellum_core::{Color, CornerRadii, Point, Rect};

use crate::atlas::{AtlasEntry, TextureAtlas};
use crate::custom_pass::CustomPipelineId;
use crate::icons::{CoreIcon, IconId, IconRegistry};

/// Per-frame GPU uniform block shared at `@group(0) @binding(0)` across all built-in pipelines.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct Uniforms {
    pub viewport: [f32; 2],
    pub time: f32,
    pub scale: f32,
}

/// GPU vertex-instance payload for `sdf.wgsl` (9×`vec4<f32>` = 144 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct SdfInstance {
    pub rect: [f32; 4],
    /// `[tl, tr, br, bl]` physical-pixel corner radii, or cloud parameters `[scale, seed, motion, show_dots]`.
    pub radii: [f32; 4],
    pub color_top: [f32; 4],
    pub color_bot: [f32; 4],
    pub shadow_color: [f32; 4],
    pub shadow_params: [f32; 4],
    /// `[sheen_alpha, tail_dir (-1/0/+1), border_w, mode (0/1/2/3/4)]`.
    pub sheen_params: [f32; 4],
    pub border_color: [f32; 4],
    pub clip_rect: [f32; 4],
}

/// GPU vertex-instance payload for `tex.wgsl` (5×`vec4<f32>` = 80 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct TexInstance {
    pub rect: [f32; 4],
    pub uv: [f32; 4],
    pub tint: [f32; 4],
    /// `[corner_radius_px, mode (0=rgba, 1=alpha_mask), opacity, edge_feather_px]`.
    pub params: [f32; 4],
    pub clip_rect: [f32; 4],
}

/// GPU vertex-instance payload for `fx.wgsl` (5×`vec4<f32>` = 80 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct FxInstance {
    pub rect: [f32; 4],
    pub color_a: [f32; 4],
    pub color_b: [f32; 4],
    /// `[mode (0..=9), p1, p2, p3]`.
    pub params: [f32; 4],
    pub clip_rect: [f32; 4],
}

/// Metadata for a custom WGSL pass invocation stored in [`DrawList::custom_cmds`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CustomDrawCmd {
    pub pipeline: CustomPipelineId,
    pub rect: [f32; 4],
    pub clip_rect: [f32; 4],
    pub payload_offset: u32,
    pub payload_len: u32,
}

/// Discriminant identifying which dense SoA array a [`DrawOp`] indexes into.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DrawOpKind {
    Sdf = 0,
    AtlasTex = 1,
    ExternalTex = 2,
    Fx = 3,
    Custom = 4,
}

/// Compact 16-byte painter-order operation referencing an entry in one of [`DrawList`]'s dense SoA arrays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrawOp {
    /// External texture ID (for [`DrawOpKind::ExternalTex`]) or `CustomPipelineId.0 as u64`
    /// (for [`DrawOpKind::Custom`]); `0` for `Sdf`, `AtlasTex`, and `Fx`.
    pub aux: u64,
    /// Index into `sdf_cmds`, `tex_cmds`, `fx_cmds`, or `custom_cmds`.
    pub index: u32,
    /// Target SoA stream.
    pub kind: DrawOpKind,
}

impl DrawOp {
    #[inline]
    pub const fn sdf(index: u32) -> Self {
        Self {
            aux: 0,
            index,
            kind: DrawOpKind::Sdf,
        }
    }

    #[inline]
    pub const fn atlas_tex(index: u32) -> Self {
        Self {
            aux: 0,
            index,
            kind: DrawOpKind::AtlasTex,
        }
    }

    #[inline]
    pub const fn external_tex(tex_id: u64, index: u32) -> Self {
        Self {
            aux: tex_id,
            index,
            kind: DrawOpKind::ExternalTex,
        }
    }

    #[inline]
    pub const fn fx(index: u32) -> Self {
        Self {
            aux: 0,
            index,
            kind: DrawOpKind::Fx,
        }
    }

    #[inline]
    pub const fn custom(pipeline: CustomPipelineId, index: u32) -> Self {
        Self {
            aux: pipeline.0 as u64,
            index,
            kind: DrawOpKind::Custom,
        }
    }

    #[inline]
    pub const fn external_tex_id(self) -> Option<u64> {
        match self.kind {
            DrawOpKind::ExternalTex => Some(self.aux),
            _ => None,
        }
    }

    #[inline]
    pub const fn custom_pipeline_id(self) -> Option<CustomPipelineId> {
        match self.kind {
            DrawOpKind::Custom => Some(CustomPipelineId(self.aux as u32)),
            _ => None,
        }
    }
}

/// Ordered per-frame display list backed by dense SoA primitive buffers for high cache locality
/// and minimal memory overhead compared to a padded command enum.
pub struct DrawList {
    pub ops: Vec<DrawOp>,
    pub sdf_cmds: Vec<SdfInstance>,
    pub tex_cmds: Vec<TexInstance>,
    pub fx_cmds: Vec<FxInstance>,
    pub custom_cmds: Vec<CustomDrawCmd>,
    custom_payload_bytes: Vec<u8>,
    clip_stack: Vec<Rect>,
    pub scale_factor: f32,
    pub viewport_w: f32,
    pub viewport_h: f32,
    pub time: f32,
}

impl DrawList {
    /// Creates a new display list for a logical viewport `(logical_w, logical_h)` at `scale_factor`.
    pub fn new(logical_w: f32, logical_h: f32, scale_factor: f32) -> Self {
        let s = scale_factor.max(0.1);
        let vw = logical_w * s;
        let vh = logical_h * s;
        Self {
            ops: Vec::with_capacity(1024),
            sdf_cmds: Vec::with_capacity(256),
            tex_cmds: Vec::with_capacity(512),
            fx_cmds: Vec::with_capacity(64),
            custom_cmds: Vec::new(),
            custom_payload_bytes: Vec::new(),
            clip_stack: vec![Rect::new(0.0, 0.0, vw, vh)],
            scale_factor: s,
            viewport_w: vw,
            viewport_h: vh,
            time: 0.0,
        }
    }

    #[inline]
    pub fn set_time(&mut self, time: f32) {
        self.time = time;
    }

    /// Clears all emitted primitives and resets the clip stack while retaining heap capacities.
    pub fn clear(&mut self) {
        self.ops.clear();
        self.sdf_cmds.clear();
        self.tex_cmds.clear();
        self.fx_cmds.clear();
        self.custom_cmds.clear();
        self.custom_payload_bytes.clear();
        self.clip_stack.clear();
        self.clip_stack
            .push(Rect::new(0.0, 0.0, self.viewport_w, self.viewport_h));
    }

    /// Reuses all allocated command & clip buffers across frames with zero heap allocations.
    pub fn reset(&mut self, logical_w: f32, logical_h: f32, scale_factor: f32) {
        let s = scale_factor.max(0.1);
        self.scale_factor = s;
        self.viewport_w = logical_w * s;
        self.viewport_h = logical_h * s;
        self.clear();
    }

    /// Total number of recorded painter-order operations.
    #[inline]
    pub fn len(&self) -> usize {
        self.ops.len()
    }

    /// Returns `true` when no operations have been recorded.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

    /// Live byte footprint of all recorded operations and primitive payloads.
    pub fn memory_bytes(&self) -> usize {
        self.ops.len() * std::mem::size_of::<DrawOp>()
            + self.sdf_cmds.len() * std::mem::size_of::<SdfInstance>()
            + self.tex_cmds.len() * std::mem::size_of::<TexInstance>()
            + self.fx_cmds.len() * std::mem::size_of::<FxInstance>()
            + self.custom_cmds.len() * std::mem::size_of::<CustomDrawCmd>()
            + self.custom_payload_bytes.len()
    }

    /// Total heap capacity currently reserved by the display list buffers.
    pub fn allocated_bytes(&self) -> usize {
        self.ops.capacity() * std::mem::size_of::<DrawOp>()
            + self.sdf_cmds.capacity() * std::mem::size_of::<SdfInstance>()
            + self.tex_cmds.capacity() * std::mem::size_of::<TexInstance>()
            + self.fx_cmds.capacity() * std::mem::size_of::<FxInstance>()
            + self.custom_cmds.capacity() * std::mem::size_of::<CustomDrawCmd>()
            + self.custom_payload_bytes.capacity()
            + self.clip_stack.capacity() * std::mem::size_of::<Rect>()
    }

    /// Returns the opaque payload byte slice associated with a [`CustomDrawCmd`].
    #[inline]
    pub fn custom_payload(&self, cmd: &CustomDrawCmd) -> &[u8] {
        let start = cmd.payload_offset as usize;
        let end = start.saturating_add(cmd.payload_len as usize);
        self.custom_payload_bytes.get(start..end).unwrap_or(&[])
    }

    #[inline]
    pub fn logical_width(&self) -> f32 {
        self.viewport_w / self.scale_factor.max(0.5)
    }

    #[inline]
    pub fn logical_height(&self) -> f32 {
        self.viewport_h / self.scale_factor.max(0.5)
    }

    #[inline]
    pub fn full_logical_rect(&self) -> Rect {
        Rect::new(0.0, 0.0, self.logical_width(), self.logical_height())
    }

    /// Active clip rectangle in physical pixels `[x, y, w, h]`.
    #[inline]
    pub fn current_clip(&self) -> [f32; 4] {
        self.clip_stack
            .last()
            .copied()
            .unwrap_or(Rect::new(0.0, 0.0, self.viewport_w, self.viewport_h))
            .to_array()
    }

    /// Active clip rectangle in logical pixels.
    #[inline]
    pub fn current_clip_rect(&self) -> Rect {
        let c = self.current_clip();
        let inv = 1.0 / self.scale_factor.max(0.1);
        Rect::new(c[0] * inv, c[1] * inv, c[2] * inv, c[3] * inv)
    }

    /// Intersects `logical_rect` with the current clip rectangle and pushes it onto the clip stack.
    pub fn push_clip(&mut self, logical_rect: Rect) {
        let s = self.scale_factor;
        let phys = Rect::new(
            logical_rect.x * s,
            logical_rect.y * s,
            logical_rect.w * s,
            logical_rect.h * s,
        );
        let parent = self
            .clip_stack
            .last()
            .copied()
            .unwrap_or(Rect::new(0.0, 0.0, self.viewport_w, self.viewport_h));
        self.clip_stack.push(parent.intersect(phys));
    }

    /// Pops the top clip rectangle (never popping the root viewport clip).
    pub fn pop_clip(&mut self) {
        if self.clip_stack.len() > 1 {
            self.clip_stack.pop();
        }
    }

    #[inline]
    fn intersects_clip(&self, px: [f32; 4], pad_x: f32, pad_y: f32) -> bool {
        let c = self.current_clip();
        if c[2] <= 0.0 || c[3] <= 0.0 {
            return false;
        }
        let min_x = px[0] - pad_x;
        let min_y = px[1] - pad_y;
        let max_x = px[0] + px[2] + pad_x;
        let max_y = px[1] + px[3] + pad_y;
        max_x > c[0] && max_y > c[1] && min_x < c[0] + c[2] && min_y < c[1] + c[3]
    }

    #[inline]
    fn px_rect(&self, r: Rect) -> [f32; 4] {
        let s = self.scale_factor;
        [r.x * s, r.y * s, r.w * s, r.h * s]
    }

    /// Applies an opacity fade, translation, and scale around `origin_logical` to all commands
    /// emitted since `start_idx`, enabling smooth enter/exit transitions on overlays and menus.
    pub fn animate_range(
        &mut self,
        start_idx: usize,
        opacity: f32,
        dx_logical: f32,
        dy_logical: f32,
        scale: f32,
        origin_logical: (f32, f32),
    ) {
        if start_idx >= self.ops.len() {
            return;
        }
        let op = opacity.clamp(0.0, 1.0);
        if (op - 1.0).abs() < 0.002
            && dx_logical.abs() < 0.05
            && dy_logical.abs() < 0.05
            && (scale - 1.0).abs() < 0.001
        {
            return;
        }
        let s = self.scale_factor;
        let ox = origin_logical.0 * s;
        let oy = origin_logical.1 * s;
        let dx = dx_logical * s;
        let dy = dy_logical * s;
        let vw = self.viewport_w;
        let vh = self.viewport_h;
        let xform_rect = |r: &mut [f32; 4]| {
            r[0] = ox + (r[0] - ox) * scale + dx;
            r[1] = oy + (r[1] - oy) * scale + dy;
            r[2] *= scale;
            r[3] *= scale;
        };
        let xform_clip = |c: &mut [f32; 4]| {
            if !(c[0] <= 0.5 && c[1] <= 0.5 && c[2] >= vw - 0.5 && c[3] >= vh - 0.5) {
                xform_rect(c);
            }
        };
        for op_entry in &self.ops[start_idx..] {
            let idx = op_entry.index as usize;
            match op_entry.kind {
                DrawOpKind::Sdf => {
                    let inst = &mut self.sdf_cmds[idx];
                    xform_rect(&mut inst.rect);
                    xform_clip(&mut inst.clip_rect);
                    if inst.sheen_params[3] > 3.5 {
                        inst.radii[0] *= scale;
                    } else {
                        for rad in &mut inst.radii {
                            *rad *= scale;
                        }
                    }
                    for sp in &mut inst.shadow_params {
                        *sp *= scale;
                    }
                    inst.color_top[3] *= op;
                    inst.color_bot[3] *= op;
                    inst.shadow_color[3] *= op;
                    inst.border_color[3] *= op;
                    if inst.sheen_params[3] < 1.5 || inst.sheen_params[3] > 3.5 {
                        inst.sheen_params[0] *= op;
                    }
                }
                DrawOpKind::AtlasTex | DrawOpKind::ExternalTex => {
                    let inst = &mut self.tex_cmds[idx];
                    xform_rect(&mut inst.rect);
                    xform_clip(&mut inst.clip_rect);
                    inst.params[0] *= scale;
                    inst.params[2] *= op;
                }
                DrawOpKind::Fx => {
                    let inst = &mut self.fx_cmds[idx];
                    xform_rect(&mut inst.rect);
                    xform_clip(&mut inst.clip_rect);
                    inst.color_a[3] *= op;
                    inst.color_b[3] *= op;
                }
                DrawOpKind::Custom => {
                    let cmd = &mut self.custom_cmds[idx];
                    xform_rect(&mut cmd.rect);
                    xform_clip(&mut cmd.clip_rect);
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Low-level dense SoA emitters (physical pixels)
    // -----------------------------------------------------------------------

    /// Appends a raw physical-pixel [`SdfInstance`] in painter's order.
    #[inline]
    pub fn push_sdf(&mut self, inst: SdfInstance) {
        let idx = self.sdf_cmds.len() as u32;
        self.sdf_cmds.push(inst);
        self.ops.push(DrawOp::sdf(idx));
    }

    /// Appends a raw physical-pixel atlas [`TexInstance`] in painter's order.
    #[inline]
    pub fn push_tex(&mut self, inst: TexInstance) {
        let idx = self.tex_cmds.len() as u32;
        self.tex_cmds.push(inst);
        self.ops.push(DrawOp::atlas_tex(idx));
    }

    /// Appends a raw physical-pixel external-texture [`TexInstance`] in painter's order.
    #[inline]
    pub fn push_external_tex(&mut self, tex_id: u64, inst: TexInstance) {
        let idx = self.tex_cmds.len() as u32;
        self.tex_cmds.push(inst);
        self.ops.push(DrawOp::external_tex(tex_id, idx));
    }

    /// Appends a raw physical-pixel [`FxInstance`] in painter's order.
    #[inline]
    pub fn push_fx(&mut self, inst: FxInstance) {
        let idx = self.fx_cmds.len() as u32;
        self.fx_cmds.push(inst);
        self.ops.push(DrawOp::fx(idx));
    }

    /// Schedules a custom WGSL render pass invocation interleaved at the exact current Z position.
    pub fn push_custom(&mut self, pipeline: CustomPipelineId, r: Rect, payload: &[u8]) {
        let px = self.px_rect(r);
        let clip = self.current_clip();
        if clip[2] <= 0.0 || clip[3] <= 0.0 {
            return;
        }
        let payload_offset = self.custom_payload_bytes.len() as u32;
        self.custom_payload_bytes.extend_from_slice(payload);
        let idx = self.custom_cmds.len() as u32;
        self.custom_cmds.push(CustomDrawCmd {
            pipeline,
            rect: px,
            clip_rect: clip,
            payload_offset,
            payload_len: payload.len() as u32,
        });
        self.ops.push(DrawOp::custom(pipeline, idx));
    }

    // -----------------------------------------------------------------------
    // High-level SDF primitives (logical pixels)
    // -----------------------------------------------------------------------

    /// Draws an opaque or translucent solid rectangle with sharp corners.
    pub fn rect(&mut self, r: Rect, fill: Color) {
        self.rect_rounded(r, CornerRadii::ZERO, fill);
    }

    /// Draws a solid rectangle with uniform or independent per-corner radii `[tl, tr, br, bl]`.
    pub fn rect_rounded(&mut self, r: Rect, radii: impl Into<CornerRadii>, fill: Color) {
        self.rect_shadow(
            r,
            radii,
            fill,
            fill,
            Color::TRANSPARENT,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            Color::TRANSPARENT,
            false,
        );
    }

    /// Uniform-radius alias for [`Self::rect_rounded`].
    pub fn round_rect(&mut self, r: Rect, radius: f32, fill: Color) {
        self.rect_rounded(r, CornerRadii::all(radius), fill);
    }

    /// Draws a vertical linear gradient rectangle with uniform or per-corner radii.
    pub fn rect_gradient(
        &mut self,
        r: Rect,
        radii: impl Into<CornerRadii>,
        top: Color,
        bot: Color,
    ) {
        self.rect_shadow(
            r,
            radii,
            top,
            bot,
            Color::TRANSPARENT,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            Color::TRANSPARENT,
            false,
        );
    }

    /// Draws a rounded rectangle with a fill color and hairline border.
    pub fn rect_bordered(
        &mut self,
        r: Rect,
        radii: impl Into<CornerRadii>,
        fill: Color,
        border_w: f32,
        border_color: Color,
    ) {
        self.rect_shadow(
            r,
            radii,
            fill,
            fill,
            Color::TRANSPARENT,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            border_w,
            border_color,
            false,
        );
    }

    /// Draws a full analytical SDF box with vertical gradient, soft Gaussian outer shadow or
    /// inset well shadow, top-edge sheen, optional bubble tail (`-1.0 / 0.0 / +1.0`), and border.
    #[allow(clippy::too_many_arguments)]
    pub fn rect_shadow(
        &mut self,
        r: Rect,
        radii: impl Into<CornerRadii>,
        top: Color,
        bot: Color,
        shadow_color: Color,
        shadow_ox: f32,
        shadow_oy: f32,
        shadow_blur: f32,
        shadow_spread: f32,
        sheen_alpha: f32,
        tail_dir: f32,
        border_w: f32,
        border_color: Color,
        inset_well: bool,
    ) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        if top.a <= 0.001
            && bot.a <= 0.001
            && shadow_color.a <= 0.001
            && (border_w <= 0.01 || border_color.a <= 0.001)
            && sheen_alpha <= 0.001
        {
            return;
        }
        let s = self.scale_factor;
        let px = self.px_rect(r);
        let blur_px = shadow_blur * s;
        let has_outer_shadow = shadow_color.a > 0.001 && !inset_well && blur_px > 0.5;
        let sh_pad = if has_outer_shadow {
            blur_px * 2.2 + (shadow_spread * s).max(0.0)
        } else {
            0.0
        };
        let tail_pad = if tail_dir.abs() > 0.5 { 16.0 } else { 0.0 };
        let pad_x = sh_pad + (shadow_ox * s).abs() + tail_pad + 3.0;
        let pad_y = sh_pad + (shadow_oy * s).abs() + 3.0;
        if !self.intersects_clip(px, pad_x, pad_y) {
            return;
        }
        let cr: CornerRadii = radii.into();
        let rad = [
            cr.top_left.max(0.0) * s,
            cr.top_right.max(0.0) * s,
            cr.bottom_right.max(0.0) * s,
            cr.bottom_left.max(0.0) * s,
        ];
        self.push_sdf(SdfInstance {
            rect: px,
            radii: rad,
            color_top: top.to_linear(),
            color_bot: bot.to_linear(),
            shadow_color: shadow_color.to_linear(),
            shadow_params: [shadow_ox * s, shadow_oy * s, blur_px, shadow_spread * s],
            sheen_params: [
                sheen_alpha,
                tail_dir,
                border_w * s,
                if inset_well { 1.0 } else { 0.0 },
            ],
            border_color: border_color.to_linear(),
            clip_rect: self.current_clip(),
        });
    }

    /// Draws a recessed sunken well (SDF mode `1.0`) with soft inner edge shadow.
    pub fn rect_well(
        &mut self,
        r: Rect,
        radii: impl Into<CornerRadii>,
        fill: Color,
        shadow_color: Color,
        shadow_oy: f32,
        shadow_blur: f32,
    ) {
        self.rect_shadow(
            r,
            radii,
            fill,
            fill,
            shadow_color,
            0.0,
            shadow_oy,
            shadow_blur,
            0.0,
            0.0,
            0.0,
            0.0,
            Color::TRANSPARENT,
            true,
        );
    }

    /// Draws an elevated Velvet-style card with soft drop shadow and top-edge sheen.
    pub fn velvet_card(
        &mut self,
        r: Rect,
        radii: impl Into<CornerRadii>,
        fill: Color,
        shadow_blur: f32,
        sheen: f32,
    ) {
        self.rect_shadow(
            r,
            radii,
            fill,
            fill,
            Color::from_hex_a(0x000000, 0.44),
            0.0,
            shadow_blur * 0.35,
            shadow_blur,
            0.0,
            sheen,
            0.0,
            0.0,
            Color::TRANSPARENT,
            false,
        );
    }

    /// Draws a radial ambient light bleed pool (SDF mode `2.0`).
    pub fn ambient_pool(&mut self, r: Rect, color: Color, phase: f32) {
        if color.a <= 0.001 || r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let px = self.px_rect(r);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return;
        }
        let pulse = 0.92 + 0.08 * (self.time * 0.9 + phase * std::f32::consts::TAU).sin();
        self.push_sdf(SdfInstance {
            rect: px,
            radii: [0.0; 4],
            color_top: color.to_linear(),
            color_bot: [0.0; 4],
            shadow_color: [0.0; 4],
            shadow_params: [0.0; 4],
            sheen_params: [pulse, 0.0, 0.0, 2.0],
            border_color: [0.0; 4],
            clip_rect: self.current_clip(),
        });
    }

    /// Draws a single glowing candlelit dust-mote ember sprite (SDF mode `3.0`).
    pub fn candle_ember(&mut self, r: Rect, color: Color, twinkle: f32) {
        if color.a <= 0.001 || twinkle <= 0.001 || r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let px = self.px_rect(r);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return;
        }
        self.push_sdf(SdfInstance {
            rect: px,
            radii: [0.0; 4],
            color_top: color.to_linear(),
            color_bot: [0.0; 4],
            shadow_color: [0.0; 4],
            shadow_params: [0.0; 4],
            sheen_params: [twinkle.clamp(0.0, 1.0), 0.0, 0.0, 3.0],
            border_color: [0.0; 4],
            clip_rect: self.current_clip(),
        });
    }

    /// Draws an ultra-cheap batched sparkle glint (SDF mode `3.0` — stays in the SDF pipeline
    /// with zero pipeline switch) centered at `(cx, cy)`.
    pub fn sparkle_diamond(&mut self, cx: f32, cy: f32, radius: f32, color: Color, twinkle: f32) {
        if radius <= 0.25 || color.a <= 0.001 || twinkle <= 0.001 {
            return;
        }
        let d = radius * 2.0;
        self.candle_ember(Rect::new(cx - radius, cy - radius, d, d), color, twinkle);
    }

    /// Draws a tightly clipped warm glint shimmer sweeping across pill/button bounds `r`
    /// using a single batched SDF quad (zero new GPU pass, zero allocations).
    pub fn pill_shimmer(&mut self, r: Rect, radius: f32, progress_01: f32, color: Color) {
        if r.w <= 2.0 || r.h <= 2.0 || color.a <= 0.001 {
            return;
        }
        let p = progress_01;
        if p <= 0.005 || p >= 0.995 {
            return;
        }
        let band_w = (r.w * 0.34).clamp(18.0, 72.0);
        let travel = r.w + band_w;
        let bx = r.x - band_w + travel * p;
        let env = (p * std::f32::consts::PI).sin().max(0.0);
        let shimmer_col = color.mul_alpha(env);
        if shimmer_col.a <= 0.002 {
            return;
        }
        self.push_clip(r);
        self.rect_rounded(
            Rect::new(bx, r.y, band_w, r.h),
            CornerRadii::all(radius.min(r.h * 0.5)),
            shimmer_col,
        );
        self.pop_clip();
    }

    /// Draws a tightly bounded subtle radial press glow behind an interactive surface (SDF mode `2.0`).
    pub fn press_glow(&mut self, r: Rect, color: Color, intensity: f32) {
        let k = intensity.clamp(0.0, 1.0);
        if k <= 0.01 || color.a <= 0.001 || r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        self.ambient_pool(r.inset(-4.0 - 2.0 * k), color.mul_alpha(k), 0.0);
    }

    /// Emits 18 hashed upward-drifting candlelit dust-mote embers inside `r` (SDF mode `3.0`).
    pub fn candle_embers(&mut self, r: Rect, color_a: Color, color_b: Color) {
        let t = self.time;
        let clip = self.current_clip();
        let count = 18u32;
        for i in 0..count {
            let fi = i as f32;
            let h1 = ((fi * 127.1 + 311.7).sin() * 43_758.547).fract().abs();
            let h2 = ((fi * 269.5 + 183.3).sin() * 43_758.547).fract().abs();
            let h3 = ((fi * 419.2 + 371.9).sin() * 43_758.547).fract().abs();
            let drift_y = (h2 - t * (0.012 + h3 * 0.014)).rem_euclid(1.0);
            let sway_x = (t * 0.45 + h2 * std::f32::consts::TAU).sin() * 10.0;
            let ex = r.x + h1 * r.w + sway_x;
            let ey = r.y + drift_y * r.h;
            let sz = 8.0 + h3 * 4.5;
            let er = Rect::new(ex - sz * 0.5, ey - sz * 0.5, sz, sz);
            let px = self.px_rect(er);
            if !self.intersects_clip(px, 0.0, 0.0) {
                continue;
            }
            let wave = 0.5 + 0.5 * (t * (1.2 + h1 * 1.5) + h2 * std::f32::consts::TAU).sin();
            let twinkle = 0.25 + 0.75 * wave * wave;
            let e_col = color_a.lerp(color_b, h2);
            self.push_sdf(SdfInstance {
                rect: px,
                radii: [0.0; 4],
                color_top: e_col.to_linear(),
                color_bot: [0.0; 4],
                shadow_color: [0.0; 4],
                shadow_params: [0.0; 4],
                sheen_params: [twinkle, 0.0, 0.0, 3.0],
                border_color: [0.0; 4],
                clip_rect: clip,
            });
        }
    }

    /// Draws a Starlit Silk Wave cloud bubble (SDF mode `4.0`) with 3-harmonic wave silk body,
    /// chiffon veil, outer sparkles, and optional 3 volumetric pearl trailing orbs.
    #[allow(clippy::too_many_arguments)]
    pub fn cloud_bubble(
        &mut self,
        r: Rect,
        top: Color,
        bot: Color,
        shadow_color: Color,
        shadow_ox: f32,
        shadow_oy: f32,
        shadow_blur: f32,
        shadow_spread: f32,
        sheen_alpha: f32,
        tail_dir: f32,
        border_w: f32,
        border_color: Color,
        phase_seed: f32,
        show_dots: bool,
        reduced_motion: bool,
    ) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        if top.a <= 0.001
            && bot.a <= 0.001
            && shadow_color.a <= 0.001
            && (border_w <= 0.01 || border_color.a <= 0.001)
            && sheen_alpha <= 0.001
        {
            return;
        }
        let s = self.scale_factor;
        let px = self.px_rect(r);
        let blur_px = shadow_blur * s;
        let has_outer_shadow = shadow_color.a > 0.001 && blur_px > 0.5;
        let sh_pad = if has_outer_shadow {
            blur_px * 2.15 + (shadow_spread * s).max(0.0)
        } else {
            0.0
        };
        let cloud_s = s.max(0.5);
        let cloud_lobe_pad = 20.0 * cloud_s;
        let cloud_dot_x = if show_dots { 28.0 * cloud_s } else { 0.0 };
        let cloud_dot_b = if show_dots { 26.0 * cloud_s } else { 0.0 };
        let cloud_l = cloud_lobe_pad.max(if tail_dir < -0.5 { cloud_dot_x } else { 0.0 });
        let cloud_r = cloud_lobe_pad.max(if tail_dir > 0.5 { cloud_dot_x } else { 0.0 });
        let cloud_t = cloud_lobe_pad;
        let cloud_b = cloud_lobe_pad.max(cloud_dot_b);
        let pad_x = sh_pad + (shadow_ox * s).abs() + cloud_l.max(cloud_r) + 2.0;
        let pad_y = sh_pad + (shadow_oy * s).abs() + cloud_t.max(cloud_b) + 2.0;
        if !self.intersects_clip(px, pad_x, pad_y) {
            return;
        }
        self.push_sdf(SdfInstance {
            rect: px,
            radii: [
                s,
                phase_seed,
                if reduced_motion { 0.0 } else { 1.0 },
                if show_dots { 1.0 } else { 0.0 },
            ],
            color_top: top.to_linear(),
            color_bot: bot.to_linear(),
            shadow_color: shadow_color.to_linear(),
            shadow_params: [shadow_ox * s, shadow_oy * s, blur_px, shadow_spread * s],
            sheen_params: [sheen_alpha, tail_dir, border_w * s, 4.0],
            border_color: border_color.to_linear(),
            clip_rect: self.current_clip(),
        });
    }

    // -----------------------------------------------------------------------
    // High-level Textured & Icon primitives (logical pixels)
    // -----------------------------------------------------------------------

    /// Draws an RGBA atlas quad with tint, optional rounded corners, and opacity.
    pub fn push_tex_tinted(
        &mut self,
        r: Rect,
        uv: [f32; 4],
        tint: Color,
        corner_radius: f32,
        opacity: f32,
    ) {
        let px = self.px_rect(r);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return;
        }
        self.push_tex(TexInstance {
            rect: px,
            uv,
            tint: tint.to_linear(),
            params: [corner_radius * self.scale_factor, 0.0, opacity, 0.0],
            clip_rect: self.current_clip(),
        });
    }

    /// Draws a shaped text glyph from the packed atlas (designed for `vellum-text`).
    ///
    /// When `is_color_glyph` is `false`, renders in optical-gamma alpha-mask mode tinted by `color`.
    /// When `is_color_glyph` is `true`, preserves the glyph's full RGBA colors scaled by `color.a`.
    pub fn push_tex_glyph(
        &mut self,
        r: Rect,
        uv: [f32; 4],
        color: Color,
        is_color_glyph: bool,
    ) {
        let px = self.px_rect(r);
        self.push_tex_glyph_px(px, uv, color, is_color_glyph);
    }

    /// Physical-pixel variant of [`Self::push_tex_glyph`] for pixel-snapped glyph positioning.
    pub fn push_tex_glyph_px(
        &mut self,
        px_rect: [f32; 4],
        uv: [f32; 4],
        color: Color,
        is_color_glyph: bool,
    ) {
        if !self.intersects_clip(px_rect, 0.0, 0.0) {
            return;
        }
        let tint = if is_color_glyph {
            Color::WHITE.with_alpha(color.a)
        } else {
            color
        };
        self.push_tex(TexInstance {
            rect: px_rect,
            uv,
            tint: tint.to_linear(),
            params: [0.0, if is_color_glyph { 0.0 } else { 1.0 }, 1.0, 0.0],
            clip_rect: self.current_clip(),
        });
    }

    /// Draws a packed [`AtlasEntry`] quad with full mode control.
    pub fn atlas_quad(
        &mut self,
        r: Rect,
        entry: AtlasEntry,
        tint: Color,
        corner_radius: f32,
        alpha_mask: bool,
        opacity: f32,
    ) {
        let px = self.px_rect(r);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return;
        }
        self.push_tex(TexInstance {
            rect: px,
            uv: entry.uv_array(),
            tint: tint.to_linear(),
            params: [
                corner_radius * self.scale_factor,
                if alpha_mask { 1.0 } else { 0.0 },
                opacity,
                0.0,
            ],
            clip_rect: self.current_clip(),
        });
    }

    /// Draws any built-in [`CoreIcon`] or app-registered custom [`IconId`] via `registry`.
    pub fn icon(
        &mut self,
        atlas: &mut TextureAtlas,
        registry: &IconRegistry,
        icon: impl Into<IconId>,
        r: Rect,
        color: Color,
    ) {
        let px = self.px_rect(r);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return;
        }
        let size_px = (r.w.max(r.h) * self.scale_factor)
            .round()
            .clamp(8.0, 128.0) as u32;
        let Some(entry) = registry.get_or_upload(atlas, icon, size_px) else {
            return;
        };
        self.atlas_quad(r, entry, color, 0.0, true, 1.0);
    }

    /// Convenience helper for drawing a built-in [`CoreIcon`] directly without an [`IconRegistry`].
    pub fn core_icon(&mut self, atlas: &mut TextureAtlas, icon: CoreIcon, r: Rect, color: Color) {
        let px = self.px_rect(r);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return;
        }
        let size_px = (r.w.max(r.h) * self.scale_factor)
            .round()
            .clamp(8.0, 128.0) as u32;
        let id = IconId::Core(icon);
        let entry = match atlas.get_icon(id, size_px) {
            Some(e) => e,
            None => {
                let mask = crate::icons::rasterize_core_icon(icon, size_px);
                match atlas.insert_icon_alpha(id, size_px, &mask) {
                    Some(e) => e,
                    None => return,
                }
            }
        };
        self.atlas_quad(r, entry, color, 0.0, true, 1.0);
    }

    /// Draws a named atlas image using aspect-cover cropping.
    pub fn image_cover(
        &mut self,
        atlas: &TextureAtlas,
        key: &str,
        r: Rect,
        corner_radius: f32,
        tint: Color,
        opacity: f32,
    ) {
        let px = self.px_rect(r);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return;
        }
        let Some(entry) = atlas.get_named(key) else {
            return;
        };
        let src_aspect = entry.width as f32 / entry.height.max(1) as f32;
        let dst_aspect = r.w / r.h.max(1.0);
        let du = entry.u1 - entry.u0;
        let dv = entry.v1 - entry.v0;
        let uv = if src_aspect > dst_aspect {
            let keep = dst_aspect / src_aspect;
            let pad = (1.0 - keep) * 0.5;
            [entry.u0 + du * pad, entry.v0, entry.u1 - du * pad, entry.v1]
        } else {
            let keep = src_aspect / dst_aspect;
            let pad = (1.0 - keep) * 0.5;
            [entry.u0, entry.v0 + dv * pad, entry.u1, entry.v1 - dv * pad]
        };
        self.push_tex(TexInstance {
            rect: px,
            uv,
            tint: tint.to_linear(),
            params: [corner_radius * self.scale_factor, 0.0, opacity, 0.0],
            clip_rect: self.current_clip(),
        });
    }

    /// Draws a named atlas image using full uncropped UVs with optional soft edge feathering.
    #[allow(clippy::too_many_arguments)]
    pub fn image_full_feathered(
        &mut self,
        atlas: &TextureAtlas,
        key: &str,
        r: Rect,
        corner_radius: f32,
        tint: Color,
        opacity: f32,
        edge_feather: f32,
    ) {
        let px = self.px_rect(r);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return;
        }
        let Some(entry) = atlas.get_named(key) else {
            return;
        };
        self.push_tex(TexInstance {
            rect: px,
            uv: entry.uv_array(),
            tint: tint.to_linear(),
            params: [
                corner_radius * self.scale_factor,
                0.0,
                opacity,
                edge_feather.max(0.0) * self.scale_factor,
            ],
            clip_rect: self.current_clip(),
        });
    }

    /// Draws a named atlas image using its full uncropped UVs.
    pub fn image_full(
        &mut self,
        atlas: &TextureAtlas,
        key: &str,
        r: Rect,
        corner_radius: f32,
        tint: Color,
        opacity: f32,
    ) {
        self.image_full_feathered(atlas, key, r, corner_radius, tint, opacity, 0.0);
    }

    /// Draws a standalone external GPU image by ID with logical rectangle and UVs.
    #[allow(clippy::too_many_arguments)]
    pub fn external_tex_quad(
        &mut self,
        tex_id: u64,
        r: Rect,
        uv: [f32; 4],
        tint: Color,
        corner_radius: f32,
        opacity: f32,
        edge_feather: f32,
    ) {
        let px = self.px_rect(r);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return;
        }
        self.push_external_tex(
            tex_id,
            TexInstance {
                rect: px,
                uv,
                tint: tint.to_linear(),
                params: [
                    corner_radius * self.scale_factor,
                    0.0,
                    opacity,
                    edge_feather.max(0.0) * self.scale_factor,
                ],
                clip_rect: self.current_clip(),
            },
        );
    }

    /// Draws a standalone high-res external image (falling back to named atlas entry) uncropped
    /// with optional soft edge feathering (`edge_feather` in logical px).
    #[allow(clippy::too_many_arguments)]
    pub fn external_image_full_feathered(
        &mut self,
        atlas: &mut TextureAtlas,
        key: &str,
        r: Rect,
        corner_radius: f32,
        tint: Color,
        opacity: f32,
        edge_feather: f32,
    ) -> bool {
        let px = self.px_rect(r);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return false;
        }
        if let Some((id, _, _)) = atlas.touch_external(key) {
            self.push_external_tex(
                id,
                TexInstance {
                    rect: px,
                    uv: [0.0, 0.0, 1.0, 1.0],
                    tint: tint.to_linear(),
                    params: [
                        corner_radius * self.scale_factor,
                        0.0,
                        opacity,
                        edge_feather.max(0.0) * self.scale_factor,
                    ],
                    clip_rect: self.current_clip(),
                },
            );
            true
        } else if atlas.get_named(key).is_some() {
            self.image_full_feathered(atlas, key, r, corner_radius, tint, opacity, edge_feather);
            true
        } else {
            false
        }
    }

    /// Draws a standalone high-res external image (falling back to named atlas entry) uncropped.
    pub fn external_image_full(
        &mut self,
        atlas: &mut TextureAtlas,
        key: &str,
        r: Rect,
        corner_radius: f32,
        tint: Color,
        opacity: f32,
    ) -> bool {
        self.external_image_full_feathered(atlas, key, r, corner_radius, tint, opacity, 0.0)
    }

    /// Draws an external image using aspect-cover cropping.
    pub fn external_image_cover(
        &mut self,
        atlas: &mut TextureAtlas,
        key: &str,
        r: Rect,
        corner_radius: f32,
        tint: Color,
        opacity: f32,
    ) -> bool {
        let px = self.px_rect(r);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return false;
        }
        if let Some((id, sw, sh)) = atlas.touch_external(key) {
            let src_aspect = sw as f32 / sh.max(1) as f32;
            let dst_aspect = r.w / r.h.max(1.0);
            let uv = if src_aspect > dst_aspect {
                let keep = dst_aspect / src_aspect;
                let pad = (1.0 - keep) * 0.5;
                [pad, 0.0, 1.0 - pad, 1.0]
            } else {
                let keep = src_aspect / dst_aspect;
                let pad = (1.0 - keep) * 0.5;
                [0.0, pad, 1.0, 1.0 - pad]
            };
            self.push_external_tex(
                id,
                TexInstance {
                    rect: px,
                    uv,
                    tint: tint.to_linear(),
                    params: [corner_radius * self.scale_factor, 0.0, opacity, 0.0],
                    clip_rect: self.current_clip(),
                },
            );
            true
        } else {
            false
        }
    }

    // -----------------------------------------------------------------------
    // High-level 18-Mode Procedural FX primitives (logical pixels)
    // -----------------------------------------------------------------------

    /// FX mode 0: Ambient light bleed pool.
    pub fn fx_ambient_pool(&mut self, r: Rect, color: Color, phase: f32) {
        let px = self.px_rect(r);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return;
        }
        self.push_fx(FxInstance {
            rect: px,
            color_a: color.to_linear(),
            color_b: [0.0; 4],
            params: [0.0, phase, 0.0, 0.0],
            clip_rect: self.current_clip(),
        });
    }

    /// FX mode 1: 2-layer jitter particle spoiler veil (`reveal` in `0.0..=1.0`).
    pub fn spoiler_veil(&mut self, r: Rect, reveal: f32, sparkle_color: Color, bg_color: Color) {
        let px = self.px_rect(r);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return;
        }
        self.push_fx(FxInstance {
            rect: px,
            color_a: sparkle_color.to_linear(),
            color_b: bg_color.to_linear(),
            params: [1.0, reveal, 0.0, 0.0],
            clip_rect: self.current_clip(),
        });
    }

    /// FX mode 2: 270-degree radial arc gauge (`pct` in `0.0..=1.0`, `thickness` in logical px).
    pub fn radial_gauge(
        &mut self,
        r: Rect,
        pct: f32,
        thickness: f32,
        color_end: Color,
        color_start: Color,
    ) {
        self.radial_gauge_with_polarity(r, pct, thickness, color_end, color_start, false);
    }

    /// FX mode 2: 270-degree radial arc gauge with explicit light/dark track polarity so
    /// unfilled arcs stay crisp on both parchment light themes and deep dark canvases.
    pub fn radial_gauge_with_polarity(
        &mut self,
        r: Rect,
        pct: f32,
        thickness: f32,
        color_end: Color,
        color_start: Color,
        is_light: bool,
    ) {
        let px = self.px_rect(r);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return;
        }
        self.push_fx(FxInstance {
            rect: px,
            color_a: color_end.to_linear(),
            color_b: color_start.to_linear(),
            params: [
                2.0,
                pct,
                thickness * self.scale_factor,
                if is_light { 1.0 } else { 0.0 },
            ],
            clip_rect: self.current_clip(),
        });
    }

    /// FX mode 3: Expanding ripple ring (`progress` in `0.0..=1.0`).
    pub fn ripple_ring(&mut self, r: Rect, progress: f32, color: Color) {
        if color.a <= 0.001 || progress >= 0.999 || r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let px = self.px_rect(r);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return;
        }
        self.push_fx(FxInstance {
            rect: px,
            color_a: color.to_linear(),
            color_b: [0.0; 4],
            params: [3.0, progress, 0.0, 0.0],
            clip_rect: self.current_clip(),
        });
    }

    /// FX mode 4: Discrete candlelit dust-mote ember sprite (`twinkle` in `0.0..=1.0`).
    pub fn fx_ember(&mut self, r: Rect, twinkle: f32, color: Color) {
        if color.a <= 0.001 || twinkle <= 0.001 || r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let px = self.px_rect(r);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return;
        }
        self.push_fx(FxInstance {
            rect: px,
            color_a: color.to_linear(),
            color_b: [0.0; 4],
            params: [4.0, twinkle, 0.0, 0.0],
            clip_rect: self.current_clip(),
        });
    }

    /// FX mode 5: Rotating dual-ring luminous orb.
    pub fn magic_orb(&mut self, r: Rect, color_a: Color, color_b: Color) {
        let px = self.px_rect(r);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return;
        }
        self.push_fx(FxInstance {
            rect: px,
            color_a: color_a.to_linear(),
            color_b: color_b.to_linear(),
            params: [5.0, 0.0, 0.0, 0.0],
            clip_rect: self.current_clip(),
        });
    }

    /// FX mode 6: Raytraced 3D metallic embossed coin.
    pub fn coin_3d(
        &mut self,
        r: Rect,
        flip_angle: f32,
        tilt_roll: f32,
        glint: f32,
        heads_col: Color,
        tails_col: Color,
    ) {
        let px = self.px_rect(r);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return;
        }
        self.push_fx(FxInstance {
            rect: px,
            color_a: heads_col.to_linear(),
            color_b: tails_col.to_linear(),
            params: [6.0, flip_angle, tilt_roll, glint],
            clip_rect: self.current_clip(),
        });
    }

    /// FX mode 7: Raymarched 3D sculpted luxury die (d6 or faceted crystal polyhedron).
    pub fn die_3d(
        &mut self,
        r: Rect,
        rot_x: f32,
        rot_y: f32,
        style_roll: f32,
        body_col: Color,
        accent_col: Color,
    ) {
        let px = self.px_rect(r);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return;
        }
        self.push_fx(FxInstance {
            rect: px,
            color_a: body_col.to_linear(),
            color_b: accent_col.to_linear(),
            params: [7.0, rot_x, rot_y, style_roll],
            clip_rect: self.current_clip(),
        });
    }

    /// FX mode 8: Theatrical spotlight & impact starburst flare.
    pub fn starburst_flare(
        &mut self,
        r: Rect,
        burst_progress: f32,
        intensity: f32,
        seed: f32,
        color_a: Color,
        color_b: Color,
    ) {
        let px = self.px_rect(r);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return;
        }
        self.push_fx(FxInstance {
            rect: px,
            color_a: color_a.to_linear(),
            color_b: color_b.to_linear(),
            params: [8.0, burst_progress, intensity, seed],
            clip_rect: self.current_clip(),
        });
    }

    /// FX mode 9: 360-degree circular progress ring starting at 12 o'clock clockwise
    /// (`pct` in `0.0..=1.0`, `thickness` in logical px).
    pub fn progress_ring(
        &mut self,
        r: Rect,
        pct: f32,
        thickness: f32,
        color_end: Color,
        color_start: Color,
    ) {
        self.progress_ring_with_handle(r, pct, thickness, 0.0, color_end, color_start);
    }

    /// FX mode 9: 360-degree circular progress ring starting at 12 o'clock clockwise with an
    /// optional thumb/handle dot (`handle_radius` in logical px; `0.0` hides the handle).
    pub fn progress_ring_with_handle(
        &mut self,
        r: Rect,
        pct: f32,
        thickness: f32,
        handle_radius: f32,
        color_end: Color,
        color_start: Color,
    ) {
        self.progress_ring_with_polarity(
            r,
            pct,
            thickness,
            handle_radius,
            color_end,
            color_start,
            false,
        );
    }

    /// FX mode 9: 360-degree circular progress ring with explicit light/dark track polarity.
    #[allow(clippy::too_many_arguments)]
    pub fn progress_ring_with_polarity(
        &mut self,
        r: Rect,
        pct: f32,
        thickness: f32,
        handle_radius: f32,
        color_end: Color,
        color_start: Color,
        is_light: bool,
    ) {
        let px = self.px_rect(r);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return;
        }
        let clamped_pct = if pct.is_finite() {
            pct.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let clamped_handle = if handle_radius.is_finite() {
            handle_radius.max(0.0)
        } else {
            0.0
        };
        let handle_px = clamped_handle * self.scale_factor;
        let encoded_handle = if is_light { -(handle_px + 1.0) } else { handle_px };
        self.push_fx(FxInstance {
            rect: px,
            color_a: color_end.to_linear(),
            color_b: color_start.to_linear(),
            params: [
                9.0,
                clamped_pct,
                thickness.max(1.0) * self.scale_factor,
                encoded_handle,
            ],
            clip_rect: self.current_clip(),
        });
    }

    /// FX mode 10: Sub-pixel anti-aliased analytical vector line segment between
    /// logical points `(x0, y0)` and `(x1, y1)` with stroke width `width` in logical px.
    pub fn line_segment(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: Color) {
        self.line_segment_gradient(x0, y0, x1, y1, width, color, color);
    }

    /// FX mode 10: Gradient-capable anti-aliased analytical vector line segment between
    /// `(x0, y0)` (`color_start`) and `(x1, y1)` (`color_end`).
    #[allow(clippy::too_many_arguments)]
    pub fn line_segment_gradient(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        width: f32,
        color_start: Color,
        color_end: Color,
    ) {
        if color_start.a <= 0.001 && color_end.a <= 0.001 {
            return;
        }
        if !x0.is_finite() || !y0.is_finite() || !x1.is_finite() || !y1.is_finite() {
            return;
        }
        let w = if width.is_finite() { width.max(0.5) } else { 1.0 };
        let half_w = w * 0.5;
        let pad = half_w + 1.5;

        // Normalize orientation so `a` is always on the left edge (min_x) and `b` on the right edge (max_x),
        // swapping colors whenever x0 > x1 so color_start stays anchored to (x0, y0).
        let (lx0, ly0, lx1, ly1, ca, cb) = if x0 <= x1 {
            (x0, y0, x1, y1, color_start, color_end)
        } else {
            (x1, y1, x0, y0, color_end, color_start)
        };
        let min_x = lx0;
        let max_x = lx1;
        let min_y = ly0.min(ly1);
        let max_y = ly0.max(ly1);
        let flip_y = if ly0 > ly1 { 1.0 } else { 0.0 };

        let bounds = Rect::new(
            min_x - pad,
            min_y - pad,
            (max_x - min_x) + pad * 2.0,
            (max_y - min_y) + pad * 2.0,
        );
        let px = self.px_rect(bounds);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return;
        }
        self.push_fx(FxInstance {
            rect: px,
            color_a: ca.to_linear(),
            color_b: cb.to_linear(),
            params: [10.0, half_w * self.scale_factor, pad * self.scale_factor, flip_y],
            clip_rect: self.current_clip(),
        });
    }

    /// Draws a connected sequence of analytical anti-aliased vector segments via FX mode 10.
    pub fn polyline(&mut self, points: &[(f32, f32)], width: f32, color: Color) {
        if points.len() < 2 || color.a <= 0.001 {
            return;
        }
        for pair in points.windows(2) {
            let (x0, y0) = pair[0];
            let (x1, y1) = pair[1];
            self.line_segment(x0, y0, x1, y1, width, color);
        }
    }

    /// Draws an analytical dashed vector line from `(x0, y0)` to `(x1, y1)` using FX mode 10
    /// capsule segments. Caps segment count to stay bounded on huge coordinates.
    #[allow(clippy::too_many_arguments)]
    pub fn dashed_line(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        width: f32,
        dash_len: f32,
        gap_len: f32,
        color: Color,
    ) {
        if color.a <= 0.001
            || width <= 0.0
            || !x0.is_finite()
            || !y0.is_finite()
            || !x1.is_finite()
            || !y1.is_finite()
        {
            return;
        }
        let dx = x1 - x0;
        let dy = y1 - y0;
        let dist = dx.hypot(dy);
        if dist < 0.5 {
            return;
        }
        let dash = dash_len.max(1.5);
        let gap = gap_len.max(1.0);
        let step = dash + gap;
        // Bound segment emission to at most 180 dashes per call to keep display list fast.
        let eff_step = if dist / step > 180.0 {
            dist / 180.0
        } else {
            step
        };
        let eff_dash = dash.min(eff_step * 0.75);
        let ux = dx / dist;
        let uy = dy / dist;
        let mut cursor = 0.0f32;
        while cursor < dist {
            let seg_end = (cursor + eff_dash).min(dist);
            self.line_segment(
                x0 + ux * cursor,
                y0 + uy * cursor,
                x0 + ux * seg_end,
                y0 + uy * seg_end,
                width,
                color,
            );
            cursor += eff_step;
        }
    }

    /// Draws a crisp 4-edge axis-aligned rectangle outline of thickness `width`.
    pub fn stroke_rect(&mut self, r: Rect, width: f32, color: Color) {
        if r.w <= 0.0 || r.h <= 0.0 || width <= 0.0 || color.a <= 0.001 {
            return;
        }
        let w = width.min(r.w * 0.5).min(r.h * 0.5);
        self.rect(Rect::new(r.x, r.y, r.w, w), color);
        self.rect(Rect::new(r.x, r.bottom() - w, r.w, w), color);
        let side_h = (r.h - w * 2.0).max(0.0);
        if side_h > 0.0 {
            self.rect(Rect::new(r.x, r.y + w, w, side_h), color);
            self.rect(Rect::new(r.right() - w, r.y + w, w, side_h), color);
        }
    }

    /// Draws a clipped alternating checkerboard pattern inside `rect` (ideal for alpha /
    /// transparency previews in color pickers and image editors).
    pub fn checkerboard(&mut self, rect: Rect, cell_size: f32, color_a: Color, color_b: Color) {
        if rect.w <= 0.5 || rect.h <= 0.5 {
            return;
        }
        let cell = cell_size.clamp(4.0, 64.0);
        let cols = ((rect.w / cell).ceil() as usize).min(48);
        let rows = ((rect.h / cell).ceil() as usize).min(48);
        let cw = rect.w / cols as f32;
        let ch = rect.h / rows as f32;

        self.push_clip(rect);
        self.rect(rect, color_a);
        for row in 0..rows {
            for col in 0..cols {
                if (row + col) % 2 == 1 {
                    self.rect(
                        Rect::new(
                            rect.x + col as f32 * cw,
                            rect.y + row as f32 * ch,
                            cw + 0.25,
                            ch + 0.25,
                        ),
                        color_b,
                    );
                }
            }
        }
        self.pop_clip();
    }

    /// FX mode 11: Anti-aliased sloped area trapezoid from `(x0, y0) -> (x1, y1)` down to `base_y`
    /// with vertical top-to-bottom gradient `color_top -> color_bottom`.
    #[allow(clippy::too_many_arguments)]
    pub fn area_trapezoid(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        base_y: f32,
        color_top: Color,
        color_bottom: Color,
    ) {
        if color_top.a <= 0.001 && color_bottom.a <= 0.001 {
            return;
        }
        if !x0.is_finite()
            || !y0.is_finite()
            || !x1.is_finite()
            || !y1.is_finite()
            || !base_y.is_finite()
        {
            return;
        }
        let (lx0, ly0, lx1, ly1) = if x0 <= x1 {
            (x0, y0, x1, y1)
        } else {
            (x1, y1, x0, y0)
        };
        let dx = lx1 - lx0;
        if dx <= 0.05 {
            return;
        }
        let top_y = ly0.min(ly1).min(base_y) - 1.0;
        let h = base_y - top_y;
        if h <= 0.5 {
            return;
        }
        let y_left_norm = ((ly0 - top_y) / h).clamp(0.0, 1.0);
        let y_right_norm = ((ly1 - top_y) / h).clamp(0.0, 1.0);

        let bounds = Rect::new(lx0, top_y, dx, h);
        let px = self.px_rect(bounds);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return;
        }
        self.push_fx(FxInstance {
            rect: px,
            color_a: color_top.to_linear(),
            color_b: color_bottom.to_linear(),
            params: [11.0, y_left_norm, y_right_norm, 0.0],
            clip_rect: self.current_clip(),
        });
    }

    /// FX mode 12: Analytical 45-degree chamfered / beveled HUD rectangle SDF.
    ///
    /// `corner_mask` bitmask selects which corners are chamfered:
    /// `1` = top-left, `2` = top-right, `4` = bottom-right, `8` = bottom-left
    /// (e.g., `5` = TL+BR diagonal HUD cut, `15` = all 4 corners octagonal).
    #[allow(clippy::too_many_arguments)]
    pub fn chamfer_rect(
        &mut self,
        rect: Rect,
        chamfer: f32,
        fill: Color,
        border_width: f32,
        border_color: Color,
        corner_mask: u8,
    ) {
        if rect.is_empty() || (fill.a <= 0.001 && (border_width <= 0.0 || border_color.a <= 0.001)) {
            return;
        }
        let px = self.px_rect(rect);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return;
        }
        let ch = if chamfer.is_finite() { chamfer.max(0.0) } else { 0.0 };
        let bw = if border_width.is_finite() { border_width.max(0.0) } else { 0.0 };
        self.push_fx(FxInstance {
            rect: px,
            color_a: fill.to_linear(),
            color_b: border_color.to_linear(),
            params: [
                12.0,
                ch * self.scale_factor,
                bw * self.scale_factor,
                f32::from(corner_mask & 0x0F),
            ],
            clip_rect: self.current_clip(),
        });
    }

    /// FX mode 13: Single-quad procedural tactical HUD grid with radial atmospheric core glow
    /// and optional animated holographic scanline sweep (`scan_speed = 0.0` for static).
    #[allow(clippy::too_many_arguments)]
    pub fn hud_grid(
        &mut self,
        rect: Rect,
        spacing: f32,
        scan_speed: f32,
        glow_intensity: f32,
        accent: Color,
        bright: Color,
    ) {
        if rect.is_empty() || (accent.a <= 0.001 && bright.a <= 0.001) {
            return;
        }
        let px = self.px_rect(rect);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return;
        }
        let sp = if spacing.is_finite() { spacing.max(12.0) } else { 48.0 };
        let spd = if scan_speed.is_finite() { scan_speed.max(0.0) } else { 0.0 };
        let glow = if glow_intensity.is_finite() { glow_intensity.clamp(0.0, 1.0) } else { 0.0 };
        self.push_fx(FxInstance {
            rect: px,
            color_a: accent.to_linear(),
            color_b: bright.to_linear(),
            params: [13.0, sp * self.scale_factor, spd, glow],
            clip_rect: self.current_clip(),
        });
    }

    /// FX mode 14: Analytical partial circular arc ring with crisp radial endcaps and optional glow.
    #[allow(clippy::too_many_arguments)]
    pub fn arc_ring(
        &mut self,
        rect: Rect,
        start_angle_rad: f32,
        sweep_angle_rad: f32,
        thickness: f32,
        color_start: Color,
        color_end: Color,
    ) {
        if rect.is_empty() || (color_start.a <= 0.001 && color_end.a <= 0.001) {
            return;
        }
        if !start_angle_rad.is_finite() || !sweep_angle_rad.is_finite() || sweep_angle_rad <= 0.001 {
            return;
        }
        let px = self.px_rect(rect);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return;
        }
        let th = if thickness.is_finite() { thickness.max(1.0) } else { 2.0 };
        self.push_fx(FxInstance {
            rect: px,
            color_a: color_end.to_linear(),
            color_b: color_start.to_linear(),
            params: [
                14.0,
                start_angle_rad,
                sweep_angle_rad.clamp(0.0, std::f32::consts::TAU),
                th * self.scale_factor,
            ],
            clip_rect: self.current_clip(),
        });
    }

    /// FX mode 15: Live rotating radar sweep cone with concentric range rings and crosshairs.
    #[allow(clippy::too_many_arguments)]
    pub fn radar_sweep(
        &mut self,
        rect: Rect,
        sweep_angle_rad: f32,
        trail_width_rad: f32,
        ring_count: u8,
        ring_color: Color,
        beam_color: Color,
    ) {
        if rect.is_empty() || (ring_color.a <= 0.001 && beam_color.a <= 0.001) {
            return;
        }
        if !sweep_angle_rad.is_finite() {
            return;
        }
        let px = self.px_rect(rect);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return;
        }
        let trail = if trail_width_rad.is_finite() {
            trail_width_rad.clamp(0.15, std::f32::consts::PI)
        } else {
            1.15
        };
        self.push_fx(FxInstance {
            rect: px,
            color_a: ring_color.to_linear(),
            color_b: beam_color.to_linear(),
            params: [15.0, sweep_angle_rad, trail, f32::from(ring_count.clamp(1, 8))],
            clip_rect: self.current_clip(),
        });
    }

    /// FX mode 16: Single-quad volumetric atmospheric depth backdrop with dual drifting light
    /// lobes, optical edge vignette, and IGN anti-banding dithering (`drift_speed = 0.0` for
    /// static 0-FPS idle / reduced motion).
    #[allow(clippy::too_many_arguments)]
    pub fn volumetric_backdrop(
        &mut self,
        rect: Rect,
        primary_glow: Color,
        secondary_glow: Color,
        drift_speed: f32,
        intensity: f32,
        vignette: f32,
    ) {
        if rect.is_empty()
            || (primary_glow.a <= 0.001 && secondary_glow.a <= 0.001 && vignette <= 0.001)
        {
            return;
        }
        let px = self.px_rect(rect);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return;
        }
        let spd = if drift_speed.is_finite() {
            drift_speed.max(0.0)
        } else {
            0.0
        };
        let int = if intensity.is_finite() {
            intensity.clamp(0.0, 1.5)
        } else {
            1.0
        };
        let vig = if vignette.is_finite() {
            vignette.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.push_fx(FxInstance {
            rect: px,
            color_a: primary_glow.to_linear(),
            color_b: secondary_glow.to_linear(),
            params: [16.0, spd, int, vig],
            clip_rect: self.current_clip(),
        });
    }

    /// FX mode 17: Interactive pointer-reactive specular spotlight & edge illumination clipped
    /// to a rounded rectangle (`radius_or_neg_chamfer >= 0.0`) or diagonal chamfered HUD panel
    /// (`radius_or_neg_chamfer < 0.0`). Emits zero ops when the pointer is far from `rect`.
    pub fn surface_spotlight(
        &mut self,
        rect: Rect,
        pointer: Point,
        radius_or_neg_chamfer: f32,
        sheen_color: Color,
        border_color: Color,
    ) {
        if rect.is_empty()
            || !pointer.x.is_finite()
            || !pointer.y.is_finite()
            || (sheen_color.a <= 0.001 && border_color.a <= 0.001)
        {
            return;
        }
        // Proximity cull on CPU so distant cards emit zero FX instances.
        let reach = rect.w.min(rect.h).mul_add(0.85, 0.0).clamp(110.0, 280.0) * 1.15;
        let dx = if pointer.x < rect.x {
            rect.x - pointer.x
        } else if pointer.x > rect.right() {
            pointer.x - rect.right()
        } else {
            0.0
        };
        let dy = if pointer.y < rect.y {
            rect.y - pointer.y
        } else if pointer.y > rect.bottom() {
            pointer.y - rect.bottom()
        } else {
            0.0
        };
        if dx * dx + dy * dy > reach * reach {
            return;
        }
        let px = self.px_rect(rect);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return;
        }
        let pu = (pointer.x - rect.x) / rect.w.max(1.0);
        let pv = (pointer.y - rect.y) / rect.h.max(1.0);
        let corner_px = if radius_or_neg_chamfer.is_finite() {
            radius_or_neg_chamfer * self.scale_factor
        } else {
            0.0
        };
        self.push_fx(FxInstance {
            rect: px,
            color_a: sheen_color.to_linear(),
            color_b: border_color.to_linear(),
            params: [17.0, pu, pv, corner_px],
            clip_rect: self.current_clip(),
        });
    }

    /// FX mode 17: Interactive pointer-reactive specular spotlight & edge illumination clipped
    /// to an arbitrary 45-degree chamfer mask (`1=TL, 2=TR, 4=BR, 8=BL`).
    #[allow(clippy::too_many_arguments)]
    pub fn surface_spotlight_chamfered(
        &mut self,
        rect: Rect,
        pointer: Point,
        chamfer: f32,
        corner_mask: u8,
        sheen_color: Color,
        border_color: Color,
    ) {
        if rect.is_empty()
            || !pointer.x.is_finite()
            || !pointer.y.is_finite()
            || (sheen_color.a <= 0.001 && border_color.a <= 0.001)
        {
            return;
        }
        // Keep the exact same CPU proximity cull and clip test as `surface_spotlight`.
        let reach = rect.w.min(rect.h).mul_add(0.85, 0.0).clamp(110.0, 280.0) * 1.15;
        let dx = if pointer.x < rect.x {
            rect.x - pointer.x
        } else if pointer.x > rect.right() {
            pointer.x - rect.right()
        } else {
            0.0
        };
        let dy = if pointer.y < rect.y {
            rect.y - pointer.y
        } else if pointer.y > rect.bottom() {
            pointer.y - rect.bottom()
        } else {
            0.0
        };
        if dx * dx + dy * dy > reach * reach {
            return;
        }
        let px = self.px_rect(rect);
        if !self.intersects_clip(px, 0.0, 0.0) {
            return;
        }
        let pu = (pointer.x - rect.x) / rect.w.max(1.0);
        let pv = (pointer.y - rect.y) / rect.h.max(1.0);
        let chamfer_px = if chamfer.is_finite() {
            (chamfer.max(0.0) * self.scale_factor).min(1023.0)
        } else {
            0.0
        };
        let packed = -((f32::from(corner_mask & 0x0F) + 1.0) * 1024.0 + chamfer_px);
        self.push_fx(FxInstance {
            rect: px,
            color_a: sheen_color.to_linear(),
            color_b: border_color.to_linear(),
            params: [17.0, pu, pv, packed],
            clip_rect: self.current_clip(),
        });
    }

    /// Draws an analytical anti-aliased solid circle centered at `(cx, cy)` with logical `radius`.
    pub fn circle(&mut self, cx: f32, cy: f32, radius: f32, fill: Color) {
        if !cx.is_finite() || !cy.is_finite() || !radius.is_finite() || radius <= 0.05 {
            return;
        }
        let d = radius * 2.0;
        self.rect_rounded(
            Rect::new(cx - radius, cy - radius, d, d),
            CornerRadii::all(radius),
            fill,
        );
    }

    /// Draws an analytical anti-aliased circle centered at `(cx, cy)` with optional fill and stroke.
    pub fn circle_outlined(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        fill: Color,
        border_w: f32,
        border_color: Color,
    ) {
        if !cx.is_finite() || !cy.is_finite() || !radius.is_finite() || radius <= 0.05 {
            return;
        }
        let d = radius * 2.0;
        self.rect_bordered(
            Rect::new(cx - radius, cy - radius, d, d),
            CornerRadii::all(radius),
            fill,
            border_w.max(0.0),
            border_color,
        );
    }

    /// Draws a smooth anti-aliased circular arc centered at `(cx, cy)` from `start_angle`
    /// sweeping by signed `sweep_angle` radians using zero-allocation FX mode 10 line segments.
    ///
    /// Useful for curved graph connectors, node-tree arcs, and custom vector overlays without
    /// consuming additional GPU shader registers.
    #[allow(clippy::too_many_arguments)]
    pub fn arc_polyline(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        start_angle: f32,
        sweep_angle: f32,
        width: f32,
        color: Color,
    ) {
        if color.a <= 0.001
            || !cx.is_finite()
            || !cy.is_finite()
            || !radius.is_finite()
            || !start_angle.is_finite()
            || !sweep_angle.is_finite()
            || radius <= 0.25
            || sweep_angle.abs() <= 1e-4
        {
            return;
        }
        let arc_len = radius * sweep_angle.abs();
        let segments = ((arc_len / 5.5).ceil() as usize).clamp(4, 48);
        let step = sweep_angle / segments as f32;
        let mut prev_x = cx + radius * start_angle.cos();
        let mut prev_y = cy + radius * start_angle.sin();
        for i in 1..=segments {
            let ang = start_angle + step * i as f32;
            let nx = cx + radius * ang.cos();
            let ny = cy + radius * ang.sin();
            self.line_segment(prev_x, prev_y, nx, ny, width, color);
            prev_x = nx;
            prev_y = ny;
        }
    }
}

#[cfg(test)]
mod vector_primitive_tests {
    use super::*;

    #[test]
    fn circle_and_arc_polyline_emit_expected_ops_and_reject_degenerate_inputs() {
        let mut dl = DrawList::new(400.0, 300.0, 1.0);
        dl.circle(100.0, 100.0, 12.0, Color::WHITE);
        dl.circle_outlined(140.0, 100.0, 16.0, Color::TRANSPARENT, 2.0, Color::from_hex(0xFFD07D));
        assert_eq!(dl.sdf_cmds.len(), 2);

        dl.arc_polyline(
            200.0,
            150.0,
            60.0,
            0.0,
            std::f32::consts::FRAC_PI_2,
            2.0,
            Color::from_hex(0x9FF0D1),
        );
        assert!(dl.fx_cmds.len() >= 4 && dl.fx_cmds.len() <= 48);

        // Degenerate / NaN / transparent inputs are safely ignored
        let before = dl.len();
        dl.circle(f32::NAN, 10.0, 5.0, Color::WHITE);
        dl.circle(10.0, 10.0, 0.0, Color::WHITE);
        dl.arc_polyline(10.0, 10.0, -5.0, 0.0, 1.0, 2.0, Color::WHITE);
        dl.arc_polyline(10.0, 10.0, 40.0, 0.0, 0.0, 2.0, Color::WHITE);
        dl.arc_polyline(10.0, 10.0, 40.0, 0.0, 1.0, 2.0, Color::TRANSPARENT);
        assert_eq!(dl.len(), before);
    }

    #[test]
    fn fx_modes_16_17_and_gauge_polarity_emit_expected_params() {
        let mut dl = DrawList::new(1280.0, 800.0, 2.0);
        let full = Rect::new(0.0, 0.0, 1280.0, 800.0);

        dl.volumetric_backdrop(
            full,
            Color::from_hex_a(0xE0303C, 0.14),
            Color::from_hex_a(0xFFB22E, 0.10),
            0.5,
            0.9,
            0.35,
        );
        assert_eq!(dl.fx_cmds.len(), 1);
        assert_eq!(dl.fx_cmds[0].params[0], 16.0);
        assert!((dl.fx_cmds[0].params[1] - 0.5).abs() < 1e-5);
        assert!((dl.fx_cmds[0].params[2] - 0.9).abs() < 1e-5);
        assert!((dl.fx_cmds[0].params[3] - 0.35).abs() < 1e-5);

        let card = Rect::new(100.0, 100.0, 240.0, 160.0);
        // Far pointer is culled with zero FX commands emitted.
        dl.surface_spotlight(
            card,
            Point::new(900.0, 700.0),
            -12.0,
            Color::from_hex_a(0xFFFFFF, 0.08),
            Color::from_hex_a(0xFFB22E, 0.50),
        );
        assert_eq!(dl.fx_cmds.len(), 1);

        // Near pointer emits FX mode 17 with scaled chamfer parameter.
        dl.surface_spotlight(
            card,
            Point::new(220.0, 180.0),
            -12.0,
            Color::from_hex_a(0xFFFFFF, 0.08),
            Color::from_hex_a(0xFFB22E, 0.50),
        );
        assert_eq!(dl.fx_cmds.len(), 2);
        assert_eq!(dl.fx_cmds[1].params[0], 17.0);
        assert!((dl.fx_cmds[1].params[1] - 0.5).abs() < 1e-4);
        assert!((dl.fx_cmds[1].params[2] - 0.5).abs() < 1e-4);
        assert!((dl.fx_cmds[1].params[3] + 24.0).abs() < 1e-4);

        dl.radial_gauge_with_polarity(
            Rect::new(40.0, 40.0, 100.0, 100.0),
            0.75,
            8.0,
            Color::from_hex(0x9E4B0C),
            Color::from_hex(0x6639B6),
            true,
        );
        assert_eq!(dl.fx_cmds[2].params[0], 2.0);
        assert_eq!(dl.fx_cmds[2].params[3], 1.0);

        dl.progress_ring_with_polarity(
            Rect::new(160.0, 40.0, 100.0, 100.0),
            0.60,
            6.0,
            4.0,
            Color::from_hex(0x9E4B0C),
            Color::from_hex(0x6639B6),
            true,
        );
        assert_eq!(dl.fx_cmds[3].params[0], 9.0);
        assert!((dl.fx_cmds[3].params[3] + 9.0).abs() < 1e-4);

        // Masked chamfered spotlight packs -((mask + 1) * 1024 + chamfer_px)
        dl.surface_spotlight_chamfered(
            card,
            Point::new(220.0, 180.0),
            14.0,
            9,
            Color::from_hex_a(0xFFFFFF, 0.08),
            Color::from_hex_a(0xFFB22E, 0.50),
        );
        assert_eq!(dl.fx_cmds[4].params[0], 17.0);
        assert!((dl.fx_cmds[4].params[3] + 10268.0).abs() < 1e-4);
    }
}
