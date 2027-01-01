//! Flat-scratch spatial painter-order batcher that collapses non-overlapping primitives
//! of the same pipeline into instanced runs while strictly preserving Z-order for all
//! overlapping translucent geometry, clip regions, and custom WGSL render passes.

use crate::custom_pass::CustomPipelineId;
use crate::draw_list::{DrawList, DrawOp, DrawOpKind, FxInstance, SdfInstance, TexInstance};

const NONE_U32: u32 = u32::MAX;
const MAX_BATCH_LOOKBACK: usize = 64;
const MAX_SUBBOXES_PER_BATCH: u16 = 64;

/// Pipeline/binding category of a packed GPU draw run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RunKind {
    Sdf,
    AtlasTex,
    ExternalTex(u64),
    Fx,
    Custom(CustomPipelineId),
}

/// Contiguous slice into the corresponding scratch buffer to draw in one GPU call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DrawRun {
    pub kind: RunKind,
    pub start: u32,
    pub count: u32,
}

/// Per-frame batching telemetry for `PerfRing` and benchmarks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BatchStats {
    pub total_ops: usize,
    pub draw_runs: usize,
    pub sdf_instances: usize,
    pub tex_instances: usize,
    pub fx_instances: usize,
    pub custom_draws: usize,
}

#[derive(Clone, Copy)]
struct BatchMeta {
    kind: RunKind,
    bbox: [f32; 4],
    item_head: u32,
    item_tail: u32,
    item_count: u32,
    subbox_head: u32,
    subbox_tail: u32,
    subbox_count: u16,
    overflowed: bool,
}

#[derive(Clone, Copy)]
struct ItemNode {
    op_index: u32,
    next: u32,
}

#[derive(Clone, Copy)]
struct SubboxNode {
    bbox: [f32; 4],
    next: u32,
}

/// Flat-memory spatial batcher with zero nested `Vec<Vec<...>>` allocations across frames.
pub struct SpatialBatcher {
    pub(crate) sdf_scratch: Vec<SdfInstance>,
    pub(crate) tex_scratch: Vec<TexInstance>,
    pub(crate) fx_scratch: Vec<FxInstance>,
    pub(crate) custom_scratch: Vec<u32>,
    pub(crate) runs: Vec<DrawRun>,
    batches: Vec<BatchMeta>,
    item_nodes: Vec<ItemNode>,
    subbox_nodes: Vec<SubboxNode>,
    last_stats: BatchStats,
}

impl Default for SpatialBatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl SpatialBatcher {
    pub fn new() -> Self {
        Self {
            sdf_scratch: Vec::with_capacity(256),
            tex_scratch: Vec::with_capacity(1024),
            fx_scratch: Vec::with_capacity(128),
            custom_scratch: Vec::with_capacity(16),
            runs: Vec::with_capacity(64),
            batches: Vec::with_capacity(64),
            item_nodes: Vec::with_capacity(1024),
            subbox_nodes: Vec::with_capacity(512),
            last_stats: BatchStats::default(),
        }
    }

    #[inline]
    pub fn last_stats(&self) -> BatchStats {
        self.last_stats
    }

    #[inline]
    pub fn run_count(&self) -> usize {
        self.runs.len()
    }

    /// Packs `list` using exact painter-order spatial batching.
    pub fn pack_batched(&mut self, list: &DrawList) -> BatchStats {
        self.sdf_scratch.clear();
        self.tex_scratch.clear();
        self.fx_scratch.clear();
        self.custom_scratch.clear();
        self.runs.clear();
        self.batches.clear();
        self.item_nodes.clear();
        self.subbox_nodes.clear();

        for (op_i, &op) in list.ops.iter().enumerate() {
            let (kind, opt_bbox) = op_clipped_bbox(list, op);
            let Some(aabb) = opt_bbox else {
                continue;
            };

            // Custom WGSL passes never merge into an earlier batch, and their clipped scissor
            // bbox acts as a strict Z-order barrier for any subsequent overlapping primitives.
            let can_merge = !matches!(kind, RunKind::Custom(_));
            let mut target: Option<usize> = None;

            if can_merge {
                let start_b = self.batches.len().saturating_sub(MAX_BATCH_LOOKBACK);
                for b in (start_b..self.batches.len()).rev() {
                    let batch = &self.batches[b];
                    if batch.kind == kind {
                        target = Some(b);
                    }
                    if batch_overlaps(batch, &self.subbox_nodes, aabb) {
                        break;
                    }
                }
            }

            if let Some(b) = target {
                let item_idx = self.item_nodes.len() as u32;
                self.item_nodes.push(ItemNode {
                    op_index: op_i as u32,
                    next: NONE_U32,
                });
                let batch = &mut self.batches[b];
                self.item_nodes[batch.item_tail as usize].next = item_idx;
                batch.item_tail = item_idx;
                batch.item_count += 1;
                batch.bbox = bbox_union(batch.bbox, aabb);

                if !batch.overflowed {
                    let tail_sb = &mut self.subbox_nodes[batch.subbox_tail as usize];
                    if subboxes_close(tail_sb.bbox, aabb) {
                        tail_sb.bbox = bbox_union(tail_sb.bbox, aabb);
                    } else if batch.subbox_count < MAX_SUBBOXES_PER_BATCH {
                        let sb_idx = self.subbox_nodes.len() as u32;
                        self.subbox_nodes.push(SubboxNode {
                            bbox: aabb,
                            next: NONE_U32,
                        });
                        self.subbox_nodes[batch.subbox_tail as usize].next = sb_idx;
                        batch.subbox_tail = sb_idx;
                        batch.subbox_count += 1;
                    } else {
                        batch.overflowed = true;
                    }
                }
            } else {
                let item_idx = self.item_nodes.len() as u32;
                self.item_nodes.push(ItemNode {
                    op_index: op_i as u32,
                    next: NONE_U32,
                });
                let sb_idx = self.subbox_nodes.len() as u32;
                self.subbox_nodes.push(SubboxNode {
                    bbox: aabb,
                    next: NONE_U32,
                });
                self.batches.push(BatchMeta {
                    kind,
                    bbox: aabb,
                    item_head: item_idx,
                    item_tail: item_idx,
                    item_count: 1,
                    subbox_head: sb_idx,
                    subbox_tail: sb_idx,
                    subbox_count: 1,
                    overflowed: false,
                });
            }
        }

        for b in 0..self.batches.len() {
            let batch = self.batches[b];
            if batch.item_count == 0 {
                continue;
            }
            let start = match batch.kind {
                RunKind::Sdf => {
                    let s = self.sdf_scratch.len() as u32;
                    let mut cur = batch.item_head;
                    while cur != NONE_U32 {
                        let node = self.item_nodes[cur as usize];
                        let op = list.ops[node.op_index as usize];
                        self.sdf_scratch.push(list.sdf_cmds[op.index as usize]);
                        cur = node.next;
                    }
                    s
                }
                RunKind::AtlasTex | RunKind::ExternalTex(_) => {
                    let s = self.tex_scratch.len() as u32;
                    let mut cur = batch.item_head;
                    while cur != NONE_U32 {
                        let node = self.item_nodes[cur as usize];
                        let op = list.ops[node.op_index as usize];
                        self.tex_scratch.push(list.tex_cmds[op.index as usize]);
                        cur = node.next;
                    }
                    s
                }
                RunKind::Fx => {
                    let s = self.fx_scratch.len() as u32;
                    let mut cur = batch.item_head;
                    while cur != NONE_U32 {
                        let node = self.item_nodes[cur as usize];
                        let op = list.ops[node.op_index as usize];
                        self.fx_scratch.push(list.fx_cmds[op.index as usize]);
                        cur = node.next;
                    }
                    s
                }
                RunKind::Custom(_) => {
                    let s = self.custom_scratch.len() as u32;
                    let mut cur = batch.item_head;
                    while cur != NONE_U32 {
                        let node = self.item_nodes[cur as usize];
                        let op = list.ops[node.op_index as usize];
                        self.custom_scratch.push(op.index);
                        cur = node.next;
                    }
                    s
                }
            };
            self.runs.push(DrawRun {
                kind: batch.kind,
                start,
                count: batch.item_count,
            });
        }

        let stats = BatchStats {
            total_ops: list.ops.len(),
            draw_runs: self.runs.len(),
            sdf_instances: self.sdf_scratch.len(),
            tex_instances: self.tex_scratch.len(),
            fx_instances: self.fx_scratch.len(),
            custom_draws: self.custom_scratch.len(),
        };
        self.last_stats = stats;
        stats
    }

    /// Packs `list` strictly in recorded sequential order (coalescing only directly adjacent
    /// identical built-in pipelines) for reference verification against [`Self::pack_batched`].
    pub fn pack_sequential(&mut self, list: &DrawList) -> BatchStats {
        self.sdf_scratch.clear();
        self.tex_scratch.clear();
        self.fx_scratch.clear();
        self.custom_scratch.clear();
        self.runs.clear();

        for &op in &list.ops {
            let (kind, opt_bbox) = op_clipped_bbox(list, op);
            if opt_bbox.is_none() {
                continue;
            }
            match op.kind {
                DrawOpKind::Sdf => {
                    let idx = self.sdf_scratch.len() as u32;
                    self.sdf_scratch.push(list.sdf_cmds[op.index as usize]);
                    if let Some(last) = self.runs.last_mut()
                        && last.kind == RunKind::Sdf
                    {
                        last.count += 1;
                    } else {
                        self.runs.push(DrawRun {
                            kind,
                            start: idx,
                            count: 1,
                        });
                    }
                }
                DrawOpKind::AtlasTex => {
                    let idx = self.tex_scratch.len() as u32;
                    self.tex_scratch.push(list.tex_cmds[op.index as usize]);
                    if let Some(last) = self.runs.last_mut()
                        && last.kind == RunKind::AtlasTex
                    {
                        last.count += 1;
                    } else {
                        self.runs.push(DrawRun {
                            kind,
                            start: idx,
                            count: 1,
                        });
                    }
                }
                DrawOpKind::ExternalTex => {
                    let idx = self.tex_scratch.len() as u32;
                    self.tex_scratch.push(list.tex_cmds[op.index as usize]);
                    if let Some(last) = self.runs.last_mut()
                        && last.kind == kind
                    {
                        last.count += 1;
                    } else {
                        self.runs.push(DrawRun {
                            kind,
                            start: idx,
                            count: 1,
                        });
                    }
                }
                DrawOpKind::Fx => {
                    let idx = self.fx_scratch.len() as u32;
                    self.fx_scratch.push(list.fx_cmds[op.index as usize]);
                    if let Some(last) = self.runs.last_mut()
                        && last.kind == RunKind::Fx
                    {
                        last.count += 1;
                    } else {
                        self.runs.push(DrawRun {
                            kind,
                            start: idx,
                            count: 1,
                        });
                    }
                }
                DrawOpKind::Custom => {
                    let idx = self.custom_scratch.len() as u32;
                    self.custom_scratch.push(op.index);
                    self.runs.push(DrawRun {
                        kind,
                        start: idx,
                        count: 1,
                    });
                }
            }
        }

        let stats = BatchStats {
            total_ops: list.ops.len(),
            draw_runs: self.runs.len(),
            sdf_instances: self.sdf_scratch.len(),
            tex_instances: self.tex_scratch.len(),
            fx_instances: self.fx_scratch.len(),
            custom_draws: self.custom_scratch.len(),
        };
        self.last_stats = stats;
        stats
    }
}

#[inline]
fn bboxes_overlap(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1]
}

#[inline]
fn subboxes_close(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] - 24.0 <= b[2] && a[2] + 24.0 >= b[0] && a[1] - 10.0 <= b[3] && a[3] + 10.0 >= b[1]
}

#[inline]
fn bbox_union(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

#[inline]
fn batch_overlaps(batch: &BatchMeta, subbox_nodes: &[SubboxNode], aabb: [f32; 4]) -> bool {
    if !bboxes_overlap(aabb, batch.bbox) {
        return false;
    }
    if batch.overflowed {
        return true;
    }
    let mut cur = batch.subbox_head;
    while cur != NONE_U32 {
        let node = subbox_nodes[cur as usize];
        if bboxes_overlap(aabb, node.bbox) {
            return true;
        }
        cur = node.next;
    }
    false
}

/// Computes the exact clipped screen-pixel bounding box `[min_x, min_y, max_x, max_y]`
/// (snapped outward to integer pixel boundaries so subpixel neighbors sharing a pixel
/// always register as overlapping while integer-adjacent neighbors stay disjoint).
#[inline]
fn op_clipped_bbox(list: &DrawList, op: DrawOp) -> (RunKind, Option<[f32; 4]>) {
    match op.kind {
        DrawOpKind::Sdf => {
            let inst = &list.sdf_cmds[op.index as usize];
            let mode = inst.sheen_params[3];
            let is_cloud = mode > 3.5;
            let (pad_l, pad_r, pad_t, pad_b) = if mode > 1.5 && !is_cloud {
                (0.0, 0.0, 0.0, 0.0)
            } else {
                let blur = inst.shadow_params[2];
                let spread = inst.shadow_params[3];
                let ox = inst.shadow_params[0];
                let oy = inst.shadow_params[1];
                let tail_dir = inst.sheen_params[1];
                let has_outer_shadow =
                    inst.shadow_color[3] > 0.001 && (mode < 0.5 || is_cloud) && blur > 0.5;
                let sh_pad = if has_outer_shadow {
                    blur * 2.15 + spread.max(0.0)
                } else {
                    0.0
                };
                let (tail_l, tail_r, cloud_l, cloud_r, cloud_t, cloud_b) = if is_cloud {
                    let cloud_s = inst.radii[0].max(0.5);
                    let lobe_pad = 20.0 * cloud_s;
                    let dot_x = if inst.radii[3] > 0.5 {
                        28.0 * cloud_s
                    } else {
                        0.0
                    };
                    let dot_b = if inst.radii[3] > 0.5 {
                        26.0 * cloud_s
                    } else {
                        0.0
                    };
                    (
                        0.0,
                        0.0,
                        lobe_pad.max(if tail_dir < -0.5 { dot_x } else { 0.0 }),
                        lobe_pad.max(if tail_dir > 0.5 { dot_x } else { 0.0 }),
                        lobe_pad,
                        lobe_pad.max(dot_b),
                    )
                } else {
                    (
                        if tail_dir < -0.5 { 14.0 } else { 0.0 },
                        if tail_dir > 0.5 { 14.0 } else { 0.0 },
                        0.0,
                        0.0,
                        0.0,
                        0.0,
                    )
                };
                (
                    if has_outer_shadow {
                        (sh_pad - ox).max(0.0)
                    } else {
                        0.0
                    } + tail_l
                        + cloud_l
                        + 2.0,
                    if has_outer_shadow {
                        (sh_pad + ox).max(0.0)
                    } else {
                        0.0
                    } + tail_r
                        + cloud_r
                        + 2.0,
                    if has_outer_shadow {
                        (sh_pad - oy).max(0.0)
                    } else {
                        0.0
                    } + cloud_t
                        + 2.0,
                    if has_outer_shadow {
                        (sh_pad + oy).max(0.0)
                    } else {
                        0.0
                    } + cloud_b
                        + 2.0,
                )
            };
            let min_x = (inst.rect[0] - pad_l).max(inst.clip_rect[0]);
            let min_y = (inst.rect[1] - pad_t).max(inst.clip_rect[1]);
            let max_x = (inst.rect[0] + inst.rect[2] + pad_r)
                .min(inst.clip_rect[0] + inst.clip_rect[2].max(0.0));
            let max_y = (inst.rect[1] + inst.rect[3] + pad_b)
                .min(inst.clip_rect[1] + inst.clip_rect[3].max(0.0));
            if max_x > min_x && max_y > min_y {
                (
                    RunKind::Sdf,
                    Some([min_x.floor(), min_y.floor(), max_x.ceil(), max_y.ceil()]),
                )
            } else {
                (RunKind::Sdf, None)
            }
        }
        DrawOpKind::AtlasTex => {
            let inst = &list.tex_cmds[op.index as usize];
            (RunKind::AtlasTex, clipped_rect_bbox(inst.rect, inst.clip_rect))
        }
        DrawOpKind::ExternalTex => {
            let inst = &list.tex_cmds[op.index as usize];
            (
                RunKind::ExternalTex(op.aux),
                clipped_rect_bbox(inst.rect, inst.clip_rect),
            )
        }
        DrawOpKind::Fx => {
            let inst = &list.fx_cmds[op.index as usize];
            (RunKind::Fx, clipped_rect_bbox(inst.rect, inst.clip_rect))
        }
        DrawOpKind::Custom => {
            let cmd = &list.custom_cmds[op.index as usize];
            // A custom WGSL pass may rasterize anywhere inside its hardware scissor (`clip_rect`).
            let min_x = cmd.clip_rect[0];
            let min_y = cmd.clip_rect[1];
            let max_x = cmd.clip_rect[0] + cmd.clip_rect[2].max(0.0);
            let max_y = cmd.clip_rect[1] + cmd.clip_rect[3].max(0.0);
            let bbox = if max_x > min_x && max_y > min_y {
                Some([min_x.floor(), min_y.floor(), max_x.ceil(), max_y.ceil()])
            } else {
                None
            };
            (RunKind::Custom(cmd.pipeline), bbox)
        }
    }
}

#[inline]
fn clipped_rect_bbox(rect: [f32; 4], clip_rect: [f32; 4]) -> Option<[f32; 4]> {
    let min_x = rect[0].max(clip_rect[0]);
    let min_y = rect[1].max(clip_rect[1]);
    let max_x = (rect[0] + rect[2]).min(clip_rect[0] + clip_rect[2].max(0.0));
    let max_y = (rect[1] + rect[3]).min(clip_rect[1] + clip_rect[3].max(0.0));
    if max_x > min_x && max_y > min_y {
        Some([min_x.floor(), min_y.floor(), max_x.ceil(), max_y.ceil()])
    } else {
        None
    }
}
