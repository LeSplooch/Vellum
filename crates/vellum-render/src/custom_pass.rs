//! Extensible custom WGSL render pass registry allowing apps to interleave arbitrary
//! `wgpu::RenderPipeline` draws inside Vellum's painter-order display list with automatic
//! scissor-rect clipping and state restoration.

use std::collections::HashMap;

/// Handle identifying a registered [`CustomDrawPass`] in [`CustomPipelineRegistry`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CustomPipelineId(pub u32);

/// View of a queued custom draw invocation passed to [`CustomDrawPass::prepare`].
#[derive(Debug, Clone, Copy)]
pub struct CustomDrawItem<'a> {
    /// Physical-pixel target bounds `[x, y, w, h]` supplied to `DrawList::push_custom`.
    pub rect: [f32; 4],
    /// Physical-pixel clip bounds `[x, y, w, h]` enforced via hardware scissor rect.
    pub clip_rect: [f32; 4],
    /// Opaque caller-supplied payload bytes for this draw invocation.
    pub payload: &'a [u8],
    /// Stable index of this draw within `DrawList::custom_cmds` for the current frame.
    pub item_index: usize,
}

/// Frame-level context passed to [`CustomDrawPass::prepare`] before the render pass begins.
pub struct CustomPrepareContext<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub format: wgpu::TextureFormat,
    pub viewport: [f32; 2],
    pub scale: f32,
    pub time: f32,
    pub items: &'a [CustomDrawItem<'a>],
}

/// Per-draw context passed to [`CustomDrawPass::draw`] in exact painter's Z-order.
///
/// Before invoking `draw`, Vellum sets the render pass scissor rect to the clamped
/// `clip_rect`. After `draw` returns, Vellum restores the scissor rect to the full
/// viewport and re-binds its own pipeline and uniform bind group on the next built-in run.
pub struct CustomDrawContext<'a, 'rp> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub format: wgpu::TextureFormat,
    pub render_pass: &'a mut wgpu::RenderPass<'rp>,
    pub viewport: [f32; 2],
    pub scale: f32,
    pub time: f32,
    /// Physical-pixel target bounds `[x, y, w, h]`.
    pub rect: [f32; 4],
    /// Physical-pixel active clip bounds `[x, y, w, h]`.
    pub clip_rect: [f32; 4],
    /// Opaque payload bytes emitted by `DrawList::push_custom`.
    pub payload: &'a [u8],
    /// Stable index of this draw within `DrawList::custom_cmds` for the current frame.
    pub item_index: usize,
}

/// Platform-appropriate `Send` bound for [`CustomDrawPass`]: `Send` on native multi-threaded
/// targets, and unrestricted on single-threaded `wasm32` where `wgpu` WebGPU/WebGL handles wrap
/// non-`Send` JS objects.
#[cfg(not(target_arch = "wasm32"))]
pub trait CustomPassThreadBound: Send {}
#[cfg(not(target_arch = "wasm32"))]
impl<T: Send + ?Sized> CustomPassThreadBound for T {}

#[cfg(target_arch = "wasm32")]
pub trait CustomPassThreadBound {}
#[cfg(target_arch = "wasm32")]
impl<T: ?Sized> CustomPassThreadBound for T {}

/// Application-implemented custom WGSL rendering hook interleaved in exact Z-order.
pub trait CustomDrawPass: CustomPassThreadBound {
    /// Optional pre-pass hook invoked once per frame before the `wgpu::RenderPass` begins,
    /// receiving all queued items targeting this pipeline in painter's order.
    fn prepare(&mut self, _ctx: &CustomPrepareContext<'_>) {}

    /// Issues GPU draw commands into `ctx.render_pass` for a single queued custom command.
    fn draw(&mut self, ctx: &mut CustomDrawContext<'_, '_>);
}

/// Registry storing application-defined [`CustomDrawPass`] implementations owned by [`crate::Renderer`].
#[derive(Default)]
pub struct CustomPipelineRegistry {
    passes: HashMap<CustomPipelineId, Box<dyn CustomDrawPass>>,
    next_id: u32,
}

impl CustomPipelineRegistry {
    pub fn new() -> Self {
        Self {
            passes: HashMap::new(),
            next_id: 1,
        }
    }

    /// Registers a custom pass and returns its unique [`CustomPipelineId`].
    pub fn register<P: CustomDrawPass + 'static>(&mut self, pass: P) -> CustomPipelineId {
        let mut id = CustomPipelineId(self.next_id.max(1));
        while self.passes.contains_key(&id) {
            id.0 = id.0.wrapping_add(1).max(1);
        }
        self.next_id = id.0.wrapping_add(1).max(1);
        self.passes.insert(id, Box::new(pass));
        id
    }

    /// Registers or replaces a custom pass under an explicit [`CustomPipelineId`].
    pub fn register_with_id<P: CustomDrawPass + 'static>(
        &mut self,
        id: CustomPipelineId,
        pass: P,
    ) -> Option<Box<dyn CustomDrawPass>> {
        self.passes.insert(id, Box::new(pass))
    }

    /// Unregisters and returns the custom pass for `id`, if present.
    pub fn unregister(&mut self, id: CustomPipelineId) -> Option<Box<dyn CustomDrawPass>> {
        self.passes.remove(&id)
    }

    #[inline]
    pub fn contains(&self, id: CustomPipelineId) -> bool {
        self.passes.contains_key(&id)
    }

    #[inline]
    pub fn get(&self, id: CustomPipelineId) -> Option<&dyn CustomDrawPass> {
        self.passes.get(&id).map(Box::as_ref)
    }

    #[inline]
    pub fn get_mut(&mut self, id: CustomPipelineId) -> Option<&mut (dyn CustomDrawPass + 'static)> {
        self.passes.get_mut(&id).map(Box::as_mut)
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.passes.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.passes.is_empty()
    }
}
