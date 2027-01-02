//! Core `wgpu` GPU renderer for Vellum Spatial Depth:
//! - Instanced analytical SDF rects (true per-corner radii, Gaussian shadows, bubble tails, Starlit Silk Wave)
//! - Instanced textured quads (glyphs, vector SDF icons, rounded avatars, photos, nearest pixel art)
//! - Instanced 10-mode procedural GPU effects shader
//! - Extensible custom WGSL render passes interleaved in exact Z-order with scissor clipping
//! - Flat-scratch spatial batcher, deduplicated uniform bind group, O(1) external dirty sync,
//!   and cached reusable headless offscreen readback buffers.

use std::collections::HashMap;

use vellum_core::Color;
use wgpu::util::DeviceExt;

use crate::atlas::TextureAtlas;
use crate::batcher::{BatchStats, RunKind, SpatialBatcher};
use crate::custom_pass::{
    CustomDrawContext, CustomDrawItem, CustomDrawPass, CustomPipelineId, CustomPipelineRegistry,
    CustomPrepareContext,
};
use crate::draw_list::{DrawList, FxInstance, SdfInstance, TexInstance, Uniforms};

struct GpuExternalTex {
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    width: u32,
    height: u32,
    tex_width: u32,
    tex_height: u32,
    mip_count: u32,
    generate_mipmaps: bool,
    nearest: bool,
    generation: u64,
    alloc_count: u64,
}

struct HeadlessReadbackCache {
    width: u32,
    height: u32,
    padded_bytes_per_row: u32,
    target: wgpu::Texture,
    view: wgpu::TextureView,
    staging: wgpu::Buffer,
}

#[inline]
fn color_to_wgpu(c: Color) -> wgpu::Color {
    let l = c.to_linear();
    let a = l[3];
    wgpu::Color {
        r: (l[0] * a) as f64,
        g: (l[1] * a) as f64,
        b: (l[2] * a) as f64,
        a: a as f64,
    }
}

fn premultiplied_blend() -> Option<wgpu::BlendState> {
    Some(wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        },
    })
}

/// Pure-Rust `wgpu` UI renderer supporting both live swapchain views and cached headless readback.
pub struct Renderer {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub format: wgpu::TextureFormat,
    uniform_buf: wgpu::Buffer,
    uniform_bind: wgpu::BindGroup,
    atlas_tex: wgpu::Texture,
    atlas_bgl: wgpu::BindGroupLayout,
    atlas_bind: wgpu::BindGroup,
    photo_samp: wgpu::Sampler,
    pixel_samp: wgpu::Sampler,
    max_tex_dim: u32,
    gpu_externals: HashMap<u64, GpuExternalTex>,
    synced_external_generation: u64,
    external_sync_count: u64,
    sdf_pipeline: wgpu::RenderPipeline,
    tex_pipeline: wgpu::RenderPipeline,
    fx_pipeline: wgpu::RenderPipeline,
    sdf_vbuf: wgpu::Buffer,
    sdf_cap: usize,
    tex_vbuf: wgpu::Buffer,
    tex_cap: usize,
    fx_vbuf: wgpu::Buffer,
    fx_cap: usize,
    batcher: SpatialBatcher,
    batching_enabled: bool,
    custom_pipelines: CustomPipelineRegistry,
    last_uniform_bind_count: usize,
    headless_cache: Option<HeadlessReadbackCache>,
    headless_alloc_count: u64,
    headless_cache_hits: u64,
}

impl Renderer {
    /// Builds all GPU pipelines and persistent buffers inside an already-pushed error scope set.
    fn create_resources(
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
        atlas_w: u32,
        atlas_h: u32,
    ) -> Self {

        let uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("vellum_uniforms"),
            contents: bytemuck::bytes_of(&Uniforms {
                viewport: [1280.0, 720.0],
                time: 0.0,
                scale: 1.0,
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let uniform_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vellum_uniform_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let uniform_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vellum_uniform_bind"),
            layout: &uniform_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            }],
        });

        let atlas_w = atlas_w.max(16);
        let atlas_h = atlas_h.max(16);
        let atlas_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vellum_atlas"),
            size: wgpu::Extent3d {
                width: atlas_w,
                height: atlas_h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let atlas_view = atlas_tex.create_view(&Default::default());
        let atlas_samp = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("vellum_atlas_samp"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let photo_samp = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("vellum_photo_samp"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let pixel_samp = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("vellum_pixel_nearest_samp"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let max_tex_dim = device.limits().max_texture_dimension_2d;

        let atlas_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vellum_atlas_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let atlas_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vellum_atlas_bind"),
            layout: &atlas_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&atlas_samp),
                },
            ],
        });

        // Shared group(0) uniform layout across SDF, Tex, and FX so uniform bind group is bound
        // once per pass without rebinding across built-in pipeline switches.
        let sdf_fx_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vellum_sdf_fx_pl"),
            bind_group_layouts: &[&uniform_bgl],
            push_constant_ranges: &[],
        });

        // SDF pipeline
        let sdf_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vellum_sdf_wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("sdf.wgsl").into()),
        });
        let sdf_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vellum_sdf_pipeline"),
            layout: Some(&sdf_fx_layout),
            vertex: wgpu::VertexState {
                module: &sdf_shader,
                entry_point: Some("vs_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<SdfInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x4,
                        1 => Float32x4,
                        2 => Float32x4,
                        3 => Float32x4,
                        4 => Float32x4,
                        5 => Float32x4,
                        6 => Float32x4,
                        7 => Float32x4,
                        8 => Float32x4
                    ],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &sdf_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: premultiplied_blend(),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });

        // Textured pipeline
        let tex_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vellum_tex_wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("tex.wgsl").into()),
        });
        let tex_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vellum_tex_pl"),
            bind_group_layouts: &[&uniform_bgl, &atlas_bgl],
            push_constant_ranges: &[],
        });
        let tex_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vellum_tex_pipeline"),
            layout: Some(&tex_layout),
            vertex: wgpu::VertexState {
                module: &tex_shader,
                entry_point: Some("vs_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<TexInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x4,
                        1 => Float32x4,
                        2 => Float32x4,
                        3 => Float32x4,
                        4 => Float32x4
                    ],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &tex_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: premultiplied_blend(),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });

        // 10-mode procedural FX pipeline
        let fx_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vellum_fx_wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("fx.wgsl").into()),
        });
        let fx_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vellum_fx_pipeline"),
            layout: Some(&sdf_fx_layout),
            vertex: wgpu::VertexState {
                module: &fx_shader,
                entry_point: Some("vs_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<FxInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x4,
                        1 => Float32x4,
                        2 => Float32x4,
                        3 => Float32x4,
                        4 => Float32x4
                    ],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &fx_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: premultiplied_blend(),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });

        let sdf_cap = 256usize;
        let tex_cap = 1024usize;
        let fx_cap = 128usize;
        let sdf_vbuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vellum_sdf_vbuf"),
            size: (sdf_cap * std::mem::size_of::<SdfInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let tex_vbuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vellum_tex_vbuf"),
            size: (tex_cap * std::mem::size_of::<TexInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let fx_vbuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vellum_fx_vbuf"),
            size: (fx_cap * std::mem::size_of::<FxInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            device,
            queue,
            format,
            uniform_buf,
            uniform_bind,
            atlas_tex,
            atlas_bgl,
            atlas_bind,
            photo_samp,
            pixel_samp,
            max_tex_dim,
            gpu_externals: HashMap::new(),
            synced_external_generation: 0,
            external_sync_count: 0,
            sdf_pipeline,
            tex_pipeline,
            fx_pipeline,
            sdf_vbuf,
            sdf_cap,
            tex_vbuf,
            tex_cap,
            fx_vbuf,
            fx_cap,
            batcher: SpatialBatcher::new(),
            batching_enabled: true,
            custom_pipelines: CustomPipelineRegistry::new(),
            last_uniform_bind_count: 0,
            headless_cache: None,
            headless_alloc_count: 0,
            headless_cache_hits: 0,
        }
    }

    /// Creates a new renderer on an existing `wgpu::Device`/`wgpu::Queue`, checking all pipeline
    /// compilations via `wgpu::ErrorFilter` scopes so driver validation failures return `Err`.
    pub fn try_new(
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
        atlas_w: u32,
        atlas_h: u32,
    ) -> Result<Self, String> {
        device.push_error_scope(wgpu::ErrorFilter::Internal);
        device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        device.push_error_scope(wgpu::ErrorFilter::Validation);

        let renderer = Self::create_resources(device, queue, format, atlas_w, atlas_h);

        let val_err = pollster::block_on(renderer.device.pop_error_scope());
        let oom_err = pollster::block_on(renderer.device.pop_error_scope());
        let int_err = pollster::block_on(renderer.device.pop_error_scope());
        if let Some(err) = val_err.or(oom_err).or(int_err) {
            return Err(format!("wgpu renderer init error: {err}"));
        }

        Ok(renderer)
    }

    /// Async counterpart to [`Self::try_new`] that awaits `wgpu` error scopes without blocking
    /// the thread — required on WebAssembly (`wasm32-unknown-unknown`) where `block_on` cannot
    /// drive browser WebGPU/WebGL promises.
    pub async fn try_new_async(
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
        atlas_w: u32,
        atlas_h: u32,
    ) -> Result<Self, String> {
        device.push_error_scope(wgpu::ErrorFilter::Internal);
        device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        device.push_error_scope(wgpu::ErrorFilter::Validation);

        let renderer = Self::create_resources(device, queue, format, atlas_w, atlas_h);

        let val_err = renderer.device.pop_error_scope().await;
        let oom_err = renderer.device.pop_error_scope().await;
        let int_err = renderer.device.pop_error_scope().await;
        if let Some(err) = val_err.or(oom_err).or(int_err) {
            return Err(format!("wgpu renderer init error: {err}"));
        }

        Ok(renderer)
    }

    /// Panicking convenience wrapper around [`Self::try_new`] for surface mode.
    pub fn new(
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
        atlas_w: u32,
        atlas_h: u32,
    ) -> Self {
        Self::try_new(device, queue, format, atlas_w, atlas_h)
            .expect("Vellum Renderer initialization failed")
    }

    /// Creates an offscreen headless renderer with a square `atlas_size × atlas_size` texture atlas.
    pub fn new_headless(atlas_size: u32) -> Result<Self, String> {
        Self::new_headless_rect(atlas_size, atlas_size)
    }

    /// Creates an offscreen headless renderer with an `atlas_w × atlas_h` texture atlas.
    pub fn new_headless_rect(atlas_w: u32, atlas_h: u32) -> Result<Self, String> {
        let primary_backends = if cfg!(any(target_os = "macos", target_os = "ios")) {
            wgpu::Backends::METAL
        } else if cfg!(target_os = "windows") {
            // Never mix GL into the same Instance as DX12/Vulkan on Windows.
            wgpu::Backends::DX12 | wgpu::Backends::VULKAN
        } else {
            wgpu::Backends::VULKAN | wgpu::Backends::GL
        };

        let request = |backends: wgpu::Backends,
                       power: wgpu::PowerPreference,
                       fallback: bool|
         -> Option<wgpu::Adapter> {
            let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
                backends,
                ..Default::default()
            });
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: power,
                compatible_surface: None,
                force_fallback_adapter: fallback,
            }))
            .ok()
        };

        let adapter = request(primary_backends, wgpu::PowerPreference::HighPerformance, false)
            .or_else(|| request(primary_backends, wgpu::PowerPreference::LowPower, false))
            .or_else(|| request(primary_backends, wgpu::PowerPreference::LowPower, true))
            .or_else(|| {
                if cfg!(target_os = "windows") {
                    request(wgpu::Backends::GL, wgpu::PowerPreference::LowPower, false)
                } else {
                    None
                }
            })
            .ok_or_else(|| "No wgpu adapter available for headless rendering".to_string())?;

        let limits =
            wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits());
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("vellum_headless_device"),
            required_limits: limits,
            ..Default::default()
        }))
        .map_err(|e| format!("Failed creating wgpu device: {e}"))?;

        Self::try_new(
            device,
            queue,
            wgpu::TextureFormat::Rgba8UnormSrgb,
            atlas_w,
            atlas_h,
        )
    }

    // -----------------------------------------------------------------------
    // Accessors, telemetry, custom passes & mode controls
    // -----------------------------------------------------------------------

    #[inline]
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    #[inline]
    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    #[inline]
    pub fn format(&self) -> wgpu::TextureFormat {
        self.format
    }

    #[inline]
    pub fn batching_enabled(&self) -> bool {
        self.batching_enabled
    }

    #[inline]
    pub fn set_batching_enabled(&mut self, enabled: bool) {
        self.batching_enabled = enabled;
    }

    #[inline]
    pub fn last_batch_stats(&self) -> BatchStats {
        self.batcher.last_stats()
    }

    #[inline]
    pub fn last_run_count(&self) -> usize {
        self.batcher.run_count()
    }

    #[inline]
    pub fn last_uniform_bind_count(&self) -> usize {
        self.last_uniform_bind_count
    }

    #[inline]
    pub fn external_sync_count(&self) -> u64 {
        self.external_sync_count
    }

    #[inline]
    pub fn synced_external_generation(&self) -> u64 {
        self.synced_external_generation
    }

    #[inline]
    pub fn headless_readback_alloc_count(&self) -> u64 {
        self.headless_alloc_count
    }

    #[inline]
    pub fn headless_readback_cache_hits(&self) -> u64 {
        self.headless_cache_hits
    }

    /// Registers a custom WGSL [`CustomDrawPass`] on this renderer and returns its [`CustomPipelineId`].
    pub fn register_custom_pass<P: CustomDrawPass + 'static>(
        &mut self,
        pass: P,
    ) -> CustomPipelineId {
        self.custom_pipelines.register(pass)
    }

    /// Unregisters a custom WGSL pass previously added via [`Self::register_custom_pass`].
    pub fn unregister_custom_pass(
        &mut self,
        id: CustomPipelineId,
    ) -> Option<Box<dyn CustomDrawPass>> {
        self.custom_pipelines.unregister(id)
    }

    #[inline]
    pub fn custom_pipelines(&self) -> &CustomPipelineRegistry {
        &self.custom_pipelines
    }

    #[inline]
    pub fn custom_pipelines_mut(&mut self) -> &mut CustomPipelineRegistry {
        &mut self.custom_pipelines
    }

    // -----------------------------------------------------------------------
    // Atlas & external texture uploads
    // -----------------------------------------------------------------------

    /// Uploads only the dirty row span of `atlas` to the GPU texture.
    pub fn upload_atlas(&self, atlas: &mut TextureAtlas) {
        let Some((min_y, max_y)) = atlas.take_dirty_region() else {
            return;
        };
        let row_bytes = (atlas.width * 4) as usize;
        let start = min_y as usize * row_bytes;
        let end = (max_y as usize * row_bytes).min(atlas.pixels.len());
        let rows = max_y.saturating_sub(min_y).max(1);
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.atlas_tex,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: min_y,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            &atlas.pixels[start..end],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(atlas.width * 4),
                rows_per_image: Some(rows),
            },
            wgpu::Extent3d {
                width: atlas.width,
                height: rows,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Generates a 2× downsampled mip level using alpha-weighted RGB averaging to prevent
    /// dark fringes around anti-aliased transparent edges while staying bit-identical for opaque art.
    pub(crate) fn build_mip_level(src: &[u8], sw: u32, sh: u32) -> (u32, u32, Vec<u8>) {
        let dw = (sw / 2).max(1);
        let dh = (sh / 2).max(1);
        let mut out = vec![0u8; (dw * dh * 4) as usize];
        for y in 0..dh {
            let y0 = (y * 2).min(sh - 1);
            let y1 = (y * 2 + 1).min(sh - 1);
            for x in 0..dw {
                let x0 = (x * 2).min(sw - 1);
                let x1 = (x * 2 + 1).min(sw - 1);
                let mut rgb_acc = [0u32; 3];
                let mut a_sum = 0u32;
                for &(sx, sy) in &[(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
                    let i = ((sy * sw + sx) * 4) as usize;
                    let a = u32::from(src[i + 3]);
                    rgb_acc[0] += u32::from(src[i]) * a;
                    rgb_acc[1] += u32::from(src[i + 1]) * a;
                    rgb_acc[2] += u32::from(src[i + 2]) * a;
                    a_sum += a;
                }
                let o = ((y * dw + x) * 4) as usize;
                let out_a = ((a_sum + 2) / 4) as u8;
                if a_sum > 0 {
                    let half = a_sum / 2;
                    out[o] = ((rgb_acc[0] + half) / a_sum).min(255) as u8;
                    out[o + 1] = ((rgb_acc[1] + half) / a_sum).min(255) as u8;
                    out[o + 2] = ((rgb_acc[2] + half) / a_sum).min(255) as u8;
                }
                out[o + 3] = out_a;
            }
        }
        (dw, dh, out)
    }

    fn upload_external_texture_mips(
        queue: &wgpu::Queue,
        tex: &wgpu::Texture,
        base_slice: &[u8],
        w: u32,
        h: u32,
        mip_count: u32,
    ) {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            base_slice,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        if mip_count <= 1 {
            return;
        }
        let mut cur_w = w;
        let mut cur_h = h;
        let mut cur_buf: Option<Vec<u8>> = None;
        for level in 1..mip_count {
            let src_lvl = cur_buf.as_deref().unwrap_or(base_slice);
            let (nw, nh, next) = Self::build_mip_level(src_lvl, cur_w, cur_h);
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: tex,
                    mip_level: level,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &next,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(nw * 4),
                    rows_per_image: Some(nh),
                },
                wgpu::Extent3d {
                    width: nw,
                    height: nh,
                    depth_or_array_layers: 1,
                },
            );
            cur_w = nw;
            cur_h = nh;
            cur_buf = Some(next);
        }
    }

    /// Synchronizes standalone external textures from `atlas` to GPU memory.
    ///
    /// Returns `false` in strict O(1) time when `atlas.external_generation()` matches the
    /// last synced generation and no textures were added/evicted.
    pub fn sync_external_textures(&mut self, atlas: &TextureAtlas) -> bool {
        let ext_gen = atlas.external_generation();
        if self.synced_external_generation == ext_gen
            && self.gpu_externals.len() == atlas.external_count()
        {
            return false;
        }

        self.external_sync_count = self.external_sync_count.saturating_add(1);
        self.gpu_externals.retain(|id, _| atlas.has_external_id(*id));

        for ext in atlas.external_entries() {
            let up_to_date = self.gpu_externals.get(&ext.id).is_some_and(|g| {
                g.generation == ext.generation
                    && g.width == ext.width
                    && g.height == ext.height
                    && g.generate_mipmaps == ext.generate_mipmaps
                    && g.nearest == ext.nearest
            });
            if up_to_date {
                continue;
            }
            let max_dim = self.max_tex_dim.max(256);
            let (w, h, owned_rgba): (u32, u32, Option<Vec<u8>>) =
                if ext.width > max_dim || ext.height > max_dim {
                    let Some(src) = image::RgbaImage::from_raw(
                        ext.width,
                        ext.height,
                        ext.rgba.as_slice().to_vec(),
                    ) else {
                        continue;
                    };
                    let scale = (max_dim as f32 / ext.width as f32)
                        .min(max_dim as f32 / ext.height as f32);
                    let nw = (ext.width as f32 * scale).round().max(1.0) as u32;
                    let nh = (ext.height as f32 * scale).round().max(1.0) as u32;
                    let resized = image::imageops::resize(
                        &src,
                        nw,
                        nh,
                        image::imageops::FilterType::CatmullRom,
                    );
                    (nw, nh, Some(resized.into_raw()))
                } else {
                    (ext.width, ext.height, None)
                };
            let base_slice = owned_rgba.as_deref().unwrap_or(ext.rgba.as_slice());
            let need = (w as usize) * (h as usize) * 4;
            if base_slice.len() < need {
                continue;
            }
            let mip_count = if ext.generate_mipmaps {
                (1 + (w.max(h) as f32).log2().floor() as u32).clamp(1, 5)
            } else {
                1
            };
            if let Some(existing) = self.gpu_externals.get_mut(&ext.id)
                && existing.tex_width == w
                && existing.tex_height == h
                && existing.mip_count == mip_count
                && existing.nearest == ext.nearest
            {
                Self::upload_external_texture_mips(
                    &self.queue,
                    &existing.texture,
                    &base_slice[..need],
                    w,
                    h,
                    mip_count,
                );
                existing.width = ext.width;
                existing.height = ext.height;
                existing.generate_mipmaps = ext.generate_mipmaps;
                existing.nearest = ext.nearest;
                existing.generation = ext.generation;
                continue;
            }
            let prev_allocs = self
                .gpu_externals
                .get(&ext.id)
                .map(|g| g.alloc_count)
                .unwrap_or(0);
            let tex = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("vellum_external_img"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: mip_count,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            Self::upload_external_texture_mips(
                &self.queue,
                &tex,
                &base_slice[..need],
                w,
                h,
                mip_count,
            );
            let view = tex.create_view(&Default::default());
            let samp = if ext.nearest {
                &self.pixel_samp
            } else {
                &self.photo_samp
            };
            let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("vellum_ext_img_bind"),
                layout: &self.atlas_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(samp),
                    },
                ],
            });
            self.gpu_externals.insert(
                ext.id,
                GpuExternalTex {
                    texture: tex,
                    bind_group,
                    width: ext.width,
                    height: ext.height,
                    tex_width: w,
                    tex_height: h,
                    mip_count,
                    generate_mipmaps: ext.generate_mipmaps,
                    nearest: ext.nearest,
                    generation: ext.generation,
                    alloc_count: prev_allocs + 1,
                },
            );
        }

        self.synced_external_generation = ext_gen;
        true
    }

    // -----------------------------------------------------------------------
    // Core rendering path (surface + offscreen)
    // -----------------------------------------------------------------------

    /// Renders `list` into a live `wgpu::TextureView` (surface or offscreen target).
    #[allow(clippy::too_many_arguments)]
    pub fn render_to_view(
        &mut self,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
        clear: Color,
        time: f32,
        atlas: &mut TextureAtlas,
        list: &DrawList,
    ) -> BatchStats {
        self.render_to_view_internal(
            view,
            width,
            height,
            list.scale_factor,
            clear,
            time,
            atlas,
            list,
            self.batching_enabled,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn render_to_view_internal(
        &mut self,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
        scale: f32,
        clear: Color,
        time: f32,
        atlas: &mut TextureAtlas,
        list: &DrawList,
        batched: bool,
        readback_copy: Option<(&wgpu::Texture, &wgpu::Buffer, u32)>,
    ) -> BatchStats {
        if width == 0 || height == 0 {
            return BatchStats::default();
        }

        self.upload_atlas(atlas);
        self.sync_external_textures(atlas);
        self.queue.write_buffer(
            &self.uniform_buf,
            0,
            bytemuck::bytes_of(&Uniforms {
                viewport: [width as f32, height as f32],
                time,
                scale,
            }),
        );

        let stats = if batched {
            self.batcher.pack_batched(list)
        } else {
            self.batcher.pack_sequential(list)
        };

        // Grow persistent GPU instance buffers only on high-water marks.
        if self.batcher.sdf_scratch.len() > self.sdf_cap {
            self.sdf_cap = self.batcher.sdf_scratch.len().next_power_of_two().max(256);
            self.sdf_vbuf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("vellum_sdf_vbuf"),
                size: (self.sdf_cap * std::mem::size_of::<SdfInstance>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if self.batcher.tex_scratch.len() > self.tex_cap {
            self.tex_cap = self.batcher.tex_scratch.len().next_power_of_two().max(1024);
            self.tex_vbuf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("vellum_tex_vbuf"),
                size: (self.tex_cap * std::mem::size_of::<TexInstance>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if self.batcher.fx_scratch.len() > self.fx_cap {
            self.fx_cap = self.batcher.fx_scratch.len().next_power_of_two().max(128);
            self.fx_vbuf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("vellum_fx_vbuf"),
                size: (self.fx_cap * std::mem::size_of::<FxInstance>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }

        if !self.batcher.sdf_scratch.is_empty() {
            self.queue.write_buffer(
                &self.sdf_vbuf,
                0,
                bytemuck::cast_slice(&self.batcher.sdf_scratch),
            );
        }
        if !self.batcher.tex_scratch.is_empty() {
            self.queue.write_buffer(
                &self.tex_vbuf,
                0,
                bytemuck::cast_slice(&self.batcher.tex_scratch),
            );
        }
        if !self.batcher.fx_scratch.is_empty() {
            self.queue.write_buffer(
                &self.fx_vbuf,
                0,
                bytemuck::cast_slice(&self.batcher.fx_scratch),
            );
        }

        // Invoke pre-pass `prepare()` on every custom WGSL pass referenced this frame.
        if !self.batcher.custom_scratch.is_empty() {
            let mut active_ids: Vec<CustomPipelineId> = Vec::new();
            for &cmd_idx in &self.batcher.custom_scratch {
                let pid = list.custom_cmds[cmd_idx as usize].pipeline;
                if !active_ids.contains(&pid) {
                    active_ids.push(pid);
                }
            }
            let mut items_buf: Vec<CustomDrawItem<'_>> = Vec::new();
            for pid in active_ids {
                if let Some(pass) = self.custom_pipelines.get_mut(pid) {
                    items_buf.clear();
                    for &cmd_idx in &self.batcher.custom_scratch {
                        let idx = cmd_idx as usize;
                        let cmd = list.custom_cmds[idx];
                        if cmd.pipeline == pid {
                            items_buf.push(CustomDrawItem {
                                rect: cmd.rect,
                                clip_rect: cmd.clip_rect,
                                payload: list.custom_payload(&cmd),
                                item_index: idx,
                            });
                        }
                    }
                    let prep = CustomPrepareContext {
                        device: &self.device,
                        queue: &self.queue,
                        format: self.format,
                        viewport: [width as f32, height as f32],
                        scale,
                        time,
                        items: &items_buf,
                    };
                    pass.prepare(&prep);
                }
            }
        }

        let sdf_stride = std::mem::size_of::<SdfInstance>() as u64;
        let tex_stride = std::mem::size_of::<TexInstance>() as u64;
        let fx_stride = std::mem::size_of::<FxInstance>() as u64;

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("vellum_encoder"),
            });
        let mut uniform_binds = 0usize;
        {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("vellum_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(color_to_wgpu(clear)),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            let mut uniform_bound = false;
            let mut last_kind: Option<RunKind> = None;

            for run in &self.batcher.runs {
                match run.kind {
                    RunKind::Sdf => {
                        if !uniform_bound {
                            rp.set_bind_group(0, &self.uniform_bind, &[]);
                            uniform_bound = true;
                            uniform_binds += 1;
                        }
                        if last_kind != Some(RunKind::Sdf) {
                            rp.set_pipeline(&self.sdf_pipeline);
                        }
                        let b0 = run.start as u64 * sdf_stride;
                        let b1 = (run.start + run.count) as u64 * sdf_stride;
                        rp.set_vertex_buffer(0, self.sdf_vbuf.slice(b0..b1));
                        rp.draw(0..6, 0..run.count);
                        last_kind = Some(RunKind::Sdf);
                    }
                    RunKind::AtlasTex => {
                        if !uniform_bound {
                            rp.set_bind_group(0, &self.uniform_bind, &[]);
                            uniform_bound = true;
                            uniform_binds += 1;
                        }
                        if !matches!(last_kind, Some(RunKind::AtlasTex | RunKind::ExternalTex(_))) {
                            rp.set_pipeline(&self.tex_pipeline);
                        }
                        if last_kind != Some(RunKind::AtlasTex) {
                            rp.set_bind_group(1, &self.atlas_bind, &[]);
                        }
                        let b0 = run.start as u64 * tex_stride;
                        let b1 = (run.start + run.count) as u64 * tex_stride;
                        rp.set_vertex_buffer(0, self.tex_vbuf.slice(b0..b1));
                        rp.draw(0..6, 0..run.count);
                        last_kind = Some(RunKind::AtlasTex);
                    }
                    RunKind::ExternalTex(tex_id) => {
                        if let Some(ext) = self.gpu_externals.get(&tex_id) {
                            if !uniform_bound {
                                rp.set_bind_group(0, &self.uniform_bind, &[]);
                                uniform_bound = true;
                                uniform_binds += 1;
                            }
                            if !matches!(
                                last_kind,
                                Some(RunKind::AtlasTex | RunKind::ExternalTex(_))
                            ) {
                                rp.set_pipeline(&self.tex_pipeline);
                            }
                            if last_kind != Some(RunKind::ExternalTex(tex_id)) {
                                rp.set_bind_group(1, &ext.bind_group, &[]);
                            }
                            let b0 = run.start as u64 * tex_stride;
                            let b1 = (run.start + run.count) as u64 * tex_stride;
                            rp.set_vertex_buffer(0, self.tex_vbuf.slice(b0..b1));
                            rp.draw(0..6, 0..run.count);
                            last_kind = Some(RunKind::ExternalTex(tex_id));
                        }
                    }
                    RunKind::Fx => {
                        if !uniform_bound {
                            rp.set_bind_group(0, &self.uniform_bind, &[]);
                            uniform_bound = true;
                            uniform_binds += 1;
                        }
                        if last_kind != Some(RunKind::Fx) {
                            rp.set_pipeline(&self.fx_pipeline);
                        }
                        let b0 = run.start as u64 * fx_stride;
                        let b1 = (run.start + run.count) as u64 * fx_stride;
                        rp.set_vertex_buffer(0, self.fx_vbuf.slice(b0..b1));
                        rp.draw(0..6, 0..run.count);
                        last_kind = Some(RunKind::Fx);
                    }
                    RunKind::Custom(pipeline_id) => {
                        for offset in 0..run.count {
                            let custom_idx =
                                self.batcher.custom_scratch[(run.start + offset) as usize] as usize;
                            let cmd = list.custom_cmds[custom_idx];
                            if let Some(pass) = self.custom_pipelines.get_mut(pipeline_id) {
                                let sx = (cmd.clip_rect[0].floor().max(0.0) as u32).min(width);
                                let sy = (cmd.clip_rect[1].floor().max(0.0) as u32).min(height);
                                let ex = ((cmd.clip_rect[0] + cmd.clip_rect[2].max(0.0))
                                    .ceil()
                                    .max(0.0) as u32)
                                    .min(width);
                                let ey = ((cmd.clip_rect[1] + cmd.clip_rect[3].max(0.0))
                                    .ceil()
                                    .max(0.0) as u32)
                                    .min(height);
                                if ex > sx && ey > sy {
                                    rp.set_scissor_rect(sx, sy, ex - sx, ey - sy);
                                    let mut ctx = CustomDrawContext {
                                        device: &self.device,
                                        queue: &self.queue,
                                        format: self.format,
                                        render_pass: &mut rp,
                                        viewport: [width as f32, height as f32],
                                        scale,
                                        time,
                                        rect: cmd.rect,
                                        clip_rect: cmd.clip_rect,
                                        payload: list.custom_payload(&cmd),
                                        item_index: custom_idx,
                                    };
                                    pass.draw(&mut ctx);
                                    rp.set_scissor_rect(0, 0, width, height);
                                    uniform_bound = false;
                                    last_kind = None;
                                }
                            }
                        }
                    }
                }
            }
        }

        if let Some((target_tex, staging_buf, padded_bpr)) = readback_copy {
            encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture: target_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: staging_buf,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(padded_bpr),
                        rows_per_image: Some(height),
                    },
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        }

        self.last_uniform_bind_count = uniform_binds;
        self.queue.submit(Some(encoder.finish()));
        stats
    }

    fn ensure_headless_cache(&mut self, width: u32, height: u32) {
        let hit = self
            .headless_cache
            .as_ref()
            .is_some_and(|c| c.width == width && c.height == height);
        if hit {
            self.headless_cache_hits = self.headless_cache_hits.saturating_add(1);
            return;
        }
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let unpadded = width * 4;
        let padded = unpadded.div_ceil(align) * align;
        let target = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vellum_headless_target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&Default::default());
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vellum_headless_readback"),
            size: (padded as u64) * (height as u64),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        self.headless_cache = Some(HeadlessReadbackCache {
            width,
            height,
            padded_bytes_per_row: padded,
            target,
            view,
            staging,
        });
        self.headless_alloc_count = self.headless_alloc_count.saturating_add(1);
    }

    #[allow(clippy::too_many_arguments)]
    fn render_headless_rgba_mode(
        &mut self,
        width: u32,
        height: u32,
        scale: f32,
        clear_color: Color,
        draw_list: &DrawList,
        atlas: &mut TextureAtlas,
        time_s: f32,
        batched: bool,
    ) -> Result<Vec<u8>, String> {
        if width == 0 || height == 0 {
            return Err("Headless render target dimensions must be non-zero".to_string());
        }
        self.ensure_headless_cache(width, height);
        let cache = self
            .headless_cache
            .take()
            .expect("headless cache initialized");

        self.render_to_view_internal(
            &cache.view,
            width,
            height,
            scale,
            clear_color,
            time_s,
            atlas,
            draw_list,
            batched,
            Some((&cache.target, &cache.staging, cache.padded_bytes_per_row)),
        );

        let read_result = (|| -> Result<Vec<u8>, String> {
            let slice = cache.staging.slice(..);
            let (tx, rx) = std::sync::mpsc::channel();
            slice.map_async(wgpu::MapMode::Read, move |r| {
                let _ = tx.send(r);
            });
            let _ = self.device.poll(wgpu::MaintainBase::Wait);
            rx.recv()
                .map_err(|_| "Readback channel closed".to_string())?
                .map_err(|e| format!("Readback map failed: {e}"))?;

            let mapped = slice.get_mapped_range();
            let unpadded = (width * 4) as usize;
            let padded = cache.padded_bytes_per_row as usize;
            let mut out = Vec::with_capacity(unpadded * height as usize);
            let is_bgra = matches!(
                self.format,
                wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
            );
            for row in 0..height as usize {
                let start = row * padded;
                let row_slice = &mapped[start..start + unpadded];
                if is_bgra {
                    for px in row_slice.as_chunks::<4>().0 {
                        out.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
                    }
                } else {
                    out.extend_from_slice(row_slice);
                }
            }
            drop(mapped);
            cache.staging.unmap();
            Ok(out)
        })();

        self.headless_cache = Some(cache);
        read_result
    }

    /// Renders `draw_list` offscreen into a cached reusable GPU target + staging buffer and returns
    /// straight RGBA8 sRGB pixels (`width * height * 4`).
    ///
    /// `width` and `height` are physical pixel dimensions matching `draw_list.viewport_w`/`viewport_h`;
    /// `scale` is forwarded to `Uniforms` and custom passes. Reuses cached readback allocations
    /// whenever `(width, height)` match across calls.
    #[allow(clippy::too_many_arguments)]
    pub fn render_headless_rgba(
        &mut self,
        width: u32,
        height: u32,
        scale: f32,
        clear_color: Color,
        draw_list: &DrawList,
        atlas: &mut TextureAtlas,
        time_s: f32,
    ) -> Result<Vec<u8>, String> {
        self.render_headless_rgba_mode(
            width,
            height,
            scale,
            clear_color,
            draw_list,
            atlas,
            time_s,
            self.batching_enabled,
        )
    }

    /// Renders `draw_list` offscreen with spatial batching disabled (strict sequential order)
    /// to verify exact pixel-identity against [`Self::render_headless_rgba`].
    #[allow(clippy::too_many_arguments)]
    pub fn render_headless_rgba_sequential(
        &mut self,
        width: u32,
        height: u32,
        scale: f32,
        clear_color: Color,
        draw_list: &DrawList,
        atlas: &mut TextureAtlas,
        time_s: f32,
    ) -> Result<Vec<u8>, String> {
        self.render_headless_rgba_mode(
            width,
            height,
            scale,
            clear_color,
            draw_list,
            atlas,
            time_s,
            false,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use vellum_core::{Color, CornerRadii, Rect};

    use super::*;
    use crate::draw_list::{DrawOp, DrawOpKind};
    use crate::icons::{CoreIcon, IconId, IconRegistry, dist_circle_fill, dist_circle_ring};

    fn rgba_at(buf: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
        let idx = ((y * width + x) * 4) as usize;
        [buf[idx], buf[idx + 1], buf[idx + 2], buf[idx + 3]]
    }

    // -----------------------------------------------------------------------
    // 1. DrawOp size <= 16 bytes & SoA memory savings vs legacy padded enum
    // -----------------------------------------------------------------------
    #[test]
    fn draw_op_size_is_at_most_16_bytes() {
        assert!(
            std::mem::size_of::<DrawOp>() <= 16,
            "DrawOp must be <= 16 bytes, got {}",
            std::mem::size_of::<DrawOp>()
        );
        assert_eq!(std::mem::size_of::<SdfInstance>(), 144);
        assert_eq!(std::mem::size_of::<TexInstance>(), 80);
        assert_eq!(std::mem::size_of::<FxInstance>(), 80);

        // Compare live memory of a realistic glyph-heavy frame (250 glyphs + 20 SDFs + 10 FX)
        // against a legacy padded enum `DrawCmd` (at least 152 bytes per command).
        #[allow(dead_code)]
        enum LegacyDrawCmd {
            Sdf(SdfInstance),
            Tex(TexInstance),
            ExternalTex(u64, TexInstance),
            Fx(FxInstance),
        }
        let legacy_cmd_size = std::mem::size_of::<LegacyDrawCmd>();
        assert!(legacy_cmd_size >= 148);

        let mut list = DrawList::new(1280.0, 720.0, 1.0);
        for i in 0..20 {
            list.rect_rounded(
                Rect::new(10.0, i as f32 * 30.0, 200.0, 24.0),
                8.0,
                Color::from_hex(0x221C38),
            );
        }
        for i in 0..250 {
            list.push_tex_glyph(
                Rect::new((i % 50) as f32 * 10.0, (i / 50) as f32 * 16.0, 8.0, 14.0),
                [0.0, 0.0, 0.05, 0.05],
                Color::from_hex(0xF5EFFA),
                false,
            );
        }
        for i in 0..10 {
            list.ripple_ring(
                Rect::new(100.0 + i as f32 * 20.0, 100.0, 40.0, 40.0),
                0.5,
                Color::from_hex(0xFFD07D),
            );
        }
        let soa_bytes = list.memory_bytes();
        let legacy_bytes = list.len() * legacy_cmd_size;
        assert!(
            soa_bytes < legacy_bytes,
            "SoA ({soa_bytes} B) must beat legacy padded enum ({legacy_bytes} B)"
        );
        // >30% memory savings on glyph-heavy UI frames
        assert!(
            soa_bytes * 100 <= legacy_bytes * 72,
            "expected >=28% SoA savings: soa={soa_bytes}, legacy={legacy_bytes}"
        );
    }

    // -----------------------------------------------------------------------
    // 2. Spatial batcher matches sequential pixel-identically (0 max delta)
    // -----------------------------------------------------------------------
    #[test]
    fn batcher_matches_sequential_pixel_identically() {
        let mut renderer =
            Renderer::new_headless(512).expect("Renderer::new_headless failed");
        let mut atlas = TextureAtlas::new(512, 512);
        let icons = IconRegistry::new();

        // Upload a named sprite + an external photo + a glyph mask
        let mut sprite = vec![0u8; 32 * 32 * 4];
        for y in 0..32u32 {
            for x in 0..32u32 {
                let i = ((y * 32 + x) * 4) as usize;
                sprite[i] = (x * 8) as u8;
                sprite[i + 1] = (y * 8) as u8;
                sprite[i + 2] = 210;
                sprite[i + 3] = 220;
            }
        }
        let sprite_entry = atlas
            .insert_named_rgba("sprite", 32, 32, &sprite)
            .expect("insert sprite");
        let glyph_mask = vec![200u8; 16 * 16];
        let glyph_entry = atlas
            .upload_glyph_alpha(42u64, 16, 16, &glyph_mask)
            .expect("upload glyph");
        let mut ext_photo = vec![0u8; 48 * 36 * 4];
        for y in 0..36u32 {
            for x in 0..48u32 {
                let i = ((y * 48 + x) * 4) as usize;
                ext_photo[i] = ((x * 255) / 48) as u8;
                ext_photo[i + 1] = 140;
                ext_photo[i + 2] = ((y * 255) / 36) as u8;
                ext_photo[i + 3] = 255;
            }
        }
        assert!(
            atlas
                .upsert_external_rgba("photo:1", 48, 36, ext_photo)
                .is_some()
        );

        let (w, h) = (512u32, 384u32);
        let clear = Color::from_hex(0x0C0A14);
        let mut list = DrawList::new(w as f32, h as f32, 1.0);
        list.set_time(1.75);

        // Background panes + recessed well + ambient pool + candle embers
        list.rect_shadow(
            Rect::new(12.0, 12.0, 140.0, 360.0),
            CornerRadii::all(18.0),
            Color::from_hex(0x1A152C),
            Color::from_hex(0x130F21),
            Color::from_hex_a(0x000000, 0.54),
            0.0,
            10.0,
            24.0,
            0.0,
            0.06,
            0.0,
            0.0,
            Color::TRANSPARENT,
            false,
        );
        let well = Rect::new(164.0, 12.0, 336.0, 360.0);
        list.rect_well(
            well,
            20.0,
            Color::from_hex(0x120E1F),
            Color::from_hex_a(0x000000, 0.58),
            4.0,
            20.0,
        );
        list.ambient_pool(
            Rect::new(180.0, 20.0, 180.0, 140.0),
            Color::from_hex_a(0xFFD07D, 0.16),
            0.3,
        );
        list.candle_embers(
            well,
            Color::from_hex_a(0xFFD07D, 0.25),
            Color::from_hex_a(0xD9B6FF, 0.18),
        );

        // Interleaved non-overlapping rows across SDF + Tex + Icon + FX (forces heavy batching!)
        for row in 0..7 {
            let y = 26.0 + row as f32 * 44.0;
            // Left rail item: SDF pill + icon + glyph
            list.rect_rounded(
                Rect::new(22.0, y, 120.0, 32.0),
                CornerRadii::new(12.0, 4.0, 12.0, 4.0),
                Color::from_hex(0x221C38),
            );
            list.icon(
                &mut atlas,
                &icons,
                CoreIcon::Sparkles,
                Rect::new(30.0, y + 8.0, 16.0, 16.0),
                Color::from_hex(0xFFD07D),
            );
            list.push_tex_glyph(
                Rect::new(54.0, y + 8.0, 16.0, 16.0),
                glyph_entry.uv_array(),
                Color::from_hex(0xF5EFFA),
                false,
            );

            // Right well item: clipped translucent gradient bubble + sprite + FX
            list.push_clip(Rect::new(172.0, y, 316.0, 38.0));
            list.rect_shadow(
                Rect::new(180.0, y + 2.0, 180.0, 34.0),
                CornerRadii::all(14.0),
                Color::from_hex_a(0x27203F, 0.92),
                Color::from_hex_a(0x1F1A34, 0.88),
                Color::from_hex_a(0x000000, 0.42),
                0.0,
                5.0,
                12.0,
                0.0,
                0.065,
                if row % 2 == 0 { -1.0 } else { 1.0 },
                1.0,
                Color::from_hex_a(0xD9B6FF, 0.35),
                false,
            );
            list.atlas_quad(
                Rect::new(190.0, y + 5.0, 24.0, 24.0),
                sprite_entry,
                Color::WHITE,
                6.0,
                false,
                0.9,
            );
            if row == 1 {
                list.spoiler_veil(
                    Rect::new(224.0, y + 6.0, 110.0, 24.0),
                    0.25,
                    Color::from_hex(0xFFD07D),
                    Color::from_hex_a(0x292140, 0.85),
                );
            } else if row == 2 {
                list.radial_gauge(
                    Rect::new(380.0, y, 36.0, 36.0),
                    0.72,
                    5.0,
                    Color::from_hex(0xFFD07D),
                    Color::from_hex(0x9FF0D1),
                );
            } else if row == 3 {
                list.external_image_full(
                    &mut atlas,
                    "photo:1",
                    Rect::new(376.0, y + 2.0, 48.0, 34.0),
                    8.0,
                    Color::WHITE,
                    0.95,
                );
            }
            list.pop_clip();
        }

        // Overlapping translucent modal + Starlit Silk Wave cloud bubble + FX orb on top (Z-order stress!)
        list.cloud_bubble(
            Rect::new(200.0, 120.0, 180.0, 96.0),
            Color::from_hex_a(0x27203F, 0.86),
            Color::from_hex_a(0x1F1A34, 0.82),
            Color::from_hex_a(0x05030A, 0.36),
            0.0,
            7.0,
            19.0,
            0.0,
            0.08,
            1.0,
            1.25,
            Color::from_hex_a(0xD9B6FF, 0.85),
            0.42,
            true,
            false,
        );
        list.rect_gradient(
            Rect::new(130.0, 100.0, 220.0, 130.0),
            CornerRadii::new(24.0, 8.0, 24.0, 8.0),
            Color::from_hex_a(0x2E264A, 0.65),
            Color::from_hex_a(0x241D3A, 0.55),
        );
        list.magic_orb(
            Rect::new(210.0, 140.0, 64.0, 64.0),
            Color::from_hex_a(0xFFD07D, 0.9),
            Color::from_hex_a(0xD9B6FF, 0.9),
        );
        // Translucent SDF -> Tex -> SDF sandwich on identical pixels: must NEVER reorder!
        list.rect_rounded(
            Rect::new(220.0, 150.0, 56.0, 56.0),
            10.0,
            Color::from_rgba(240, 40, 60, 140),
        );
        list.atlas_quad(
            Rect::new(232.0, 162.0, 32.0, 32.0),
            sprite_entry,
            Color::from_rgba(60, 240, 120, 160),
            4.0,
            false,
            0.85,
        );
        list.rect_rounded(
            Rect::new(240.0, 170.0, 40.0, 40.0),
            8.0,
            Color::from_rgba(60, 120, 255, 140),
        );

        let seq_rgba = renderer
            .render_headless_rgba_sequential(w, h, 1.0, clear, &list, &mut atlas, 1.75)
            .expect("sequential render");
        let seq_stats = renderer.last_batch_stats();

        let bat_rgba = renderer
            .render_headless_rgba(w, h, 1.0, clear, &list, &mut atlas, 1.75)
            .expect("batched render");
        let bat_stats = renderer.last_batch_stats();

        let max_diff = seq_rgba
            .iter()
            .zip(bat_rgba.iter())
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap_or(0);
        assert_eq!(
            max_diff, 0,
            "batched render diverged from sequential (max_diff={max_diff})"
        );
        assert!(
            bat_stats.draw_runs < seq_stats.draw_runs,
            "expected spatial batcher to reduce draw runs: batched={} vs seq={}",
            bat_stats.draw_runs,
            seq_stats.draw_runs
        );
        assert_eq!(bat_stats.total_ops, list.len());
    }

    // -----------------------------------------------------------------------
    // 3. Per-corner radii [28.0, 0.0, 28.0, 0.0] renders asymmetrically
    // -----------------------------------------------------------------------
    #[test]
    fn per_corner_radii_renders_asymmetrically() {
        let mut renderer =
            Renderer::new_headless(128).expect("Renderer::new_headless failed");
        let mut atlas = TextureAtlas::new(128, 128);
        let (w, h) = (160u32, 160u32);
        let mut list = DrawList::new(w as f32, h as f32, 1.0);
        let fill = Color::from_rgb(240, 180, 60);
        list.rect_rounded(
            Rect::new(20.0, 20.0, 120.0, 120.0),
            [28.0, 0.0, 28.0, 0.0],
            fill,
        );

        let rgba = renderer
            .render_headless_rgba(w, h, 1.0, Color::TRANSPARENT, &list, &mut atlas, 0.0)
            .expect("asymmetric radii render");

        // Box spans x=[20..140], y=[20..140].
        // Sample 3px inside each corner:
        // - TL (23, 23): radius=28 -> distance from corner arc center (48,48) is sqrt(25^2+25^2)=35.3 > 28 -> transparent!
        // - TR (136, 23): radius=0 -> sharp corner -> opaque fill!
        // - BR (136, 136): radius=28 -> outside arc -> transparent!
        // - BL (23, 136): radius=0 -> sharp corner -> opaque fill!
        let tl = rgba_at(&rgba, w, 23, 23);
        let tr = rgba_at(&rgba, w, 136, 23);
        let br = rgba_at(&rgba, w, 136, 136);
        let bl = rgba_at(&rgba, w, 23, 136);
        let center = rgba_at(&rgba, w, 80, 80);

        assert_eq!(tl[3], 0, "TL corner outside r=28 must be transparent, got {tl:?}");
        assert_eq!(br[3], 0, "BR corner outside r=28 must be transparent, got {br:?}");
        assert_eq!(tr[3], 255, "TR sharp corner (r=0) must be opaque, got {tr:?}");
        assert_eq!(bl[3], 255, "BL sharp corner (r=0) must be opaque, got {bl:?}");
        assert_eq!(tr, center, "TR sharp corner color must match box center");
        assert_eq!(bl, center, "BL sharp corner color must match box center");
    }

    // -----------------------------------------------------------------------
    // 4. Custom WGSL pipeline interleaves in exact painter Z-order + scissor
    // -----------------------------------------------------------------------
    struct SolidQuadCustomPass {
        pipeline: Option<wgpu::RenderPipeline>,
        prepare_calls: usize,
        draw_calls: usize,
    }

    impl SolidQuadCustomPass {
        fn new() -> Self {
            Self {
                pipeline: None,
                prepare_calls: 0,
                draw_calls: 0,
            }
        }
    }

    impl CustomDrawPass for SolidQuadCustomPass {
        fn prepare(&mut self, ctx: &CustomPrepareContext<'_>) {
            self.prepare_calls += 1;
            if self.pipeline.is_none() {
                // Draws a solid opaque bright-green quad covering NDC [-0.5, 0.5] x [-0.5, 0.5]
                // (pixel region [40..120, 40..120] on a 160x160 viewport).
                let wgsl = r#"
                    @vertex
                    fn vs_main(@builtin(vertex_index) vid: u32) -> @builtin(position) vec4<f32> {
                        let pts = array<vec2<f32>, 6>(
                            vec2<f32>(-0.5,  0.5),
                            vec2<f32>( 0.5,  0.5),
                            vec2<f32>(-0.5, -0.5),
                            vec2<f32>( 0.5,  0.5),
                            vec2<f32>( 0.5, -0.5),
                            vec2<f32>(-0.5, -0.5),
                        );
                        return vec4<f32>(pts[vid], 0.0, 1.0);
                    }
                    @fragment
                    fn fs_main() -> @location(0) vec4<f32> {
                        return vec4<f32>(0.0, 1.0, 0.0, 1.0);
                    }
                "#;
                let module = ctx
                    .device
                    .create_shader_module(wgpu::ShaderModuleDescriptor {
                        label: Some("test_custom_solid_wgsl"),
                        source: wgpu::ShaderSource::Wgsl(wgsl.into()),
                    });
                let layout = ctx
                    .device
                    .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                        label: Some("test_custom_pl"),
                        bind_group_layouts: &[],
                        push_constant_ranges: &[],
                    });
                let pipe = ctx
                    .device
                    .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                        label: Some("test_custom_pipe"),
                        layout: Some(&layout),
                        vertex: wgpu::VertexState {
                            module: &module,
                            entry_point: Some("vs_main"),
                            buffers: &[],
                            compilation_options: Default::default(),
                        },
                        fragment: Some(wgpu::FragmentState {
                            module: &module,
                            entry_point: Some("fs_main"),
                            targets: &[Some(wgpu::ColorTargetState {
                                format: ctx.format,
                                blend: premultiplied_blend(),
                                write_mask: wgpu::ColorWrites::ALL,
                            })],
                            compilation_options: Default::default(),
                        }),
                        primitive: Default::default(),
                        depth_stencil: None,
                        multisample: Default::default(),
                        multiview: None,
                        cache: None,
                    });
                self.pipeline = Some(pipe);
            }
        }

        fn draw(&mut self, ctx: &mut CustomDrawContext<'_, '_>) {
            self.draw_calls += 1;
            assert_eq!(ctx.payload, b"mid-layer");
            if let Some(pipe) = &self.pipeline {
                ctx.render_pass.set_pipeline(pipe);
                ctx.render_pass.draw(0..6, 0..1);
            }
        }
    }

    #[test]
    fn custom_wgsl_pipeline_interleaves_in_z_order() {
        let mut renderer =
            Renderer::new_headless(128).expect("Renderer::new_headless failed");
        let mut atlas = TextureAtlas::new(128, 128);
        let pipe_id = renderer.register_custom_pass(SolidQuadCustomPass::new());

        let (w, h) = (160u32, 160u32);
        let mut list = DrawList::new(w as f32, h as f32, 1.0);

        // Layer 0 (bottom): Red SDF covering [20..140, 20..140]
        list.rect(Rect::new(20.0, 20.0, 120.0, 120.0), Color::from_rgb(240, 20, 20));
        // Layer 1 (middle): Custom WGSL green quad clipped to [40..120, 40..100]
        list.push_clip(Rect::new(40.0, 40.0, 80.0, 60.0));
        list.push_custom(pipe_id, Rect::new(40.0, 40.0, 80.0, 80.0), b"mid-layer");
        list.pop_clip();
        // Layer 2 (top): Blue SDF covering [60..100, 60..100]
        list.rect(Rect::new(60.0, 60.0, 40.0, 40.0), Color::from_rgb(20, 40, 245));

        let rgba = renderer
            .render_headless_rgba(w, h, 1.0, Color::BLACK, &list, &mut atlas, 0.0)
            .expect("custom pass render");
        let stats = renderer.last_batch_stats();
        assert_eq!(stats.custom_draws, 1);

        // (30, 30): only Layer 0 (red)
        let p_bottom = rgba_at(&rgba, w, 30, 30);
        assert!(p_bottom[0] > 200 && p_bottom[1] < 40 && p_bottom[2] < 40, "expected red, got {p_bottom:?}");

        // (50, 50): Layer 1 custom green over Layer 0 red -> green wins!
        let p_mid = rgba_at(&rgba, w, 50, 50);
        assert!(p_mid[1] > 220 && p_mid[0] < 30 && p_mid[2] < 30, "expected custom green, got {p_mid:?}");

        // (50, 110): custom green was scissored at y=100, so Layer 0 red must show through!
        let p_scissored = rgba_at(&rgba, w, 50, 110);
        assert!(
            p_scissored[0] > 200 && p_scissored[1] < 40,
            "expected red outside custom scissor, got {p_scissored:?}"
        );

        // (80, 80): Layer 2 blue SDF on top of custom green -> blue wins!
        let p_top = rgba_at(&rgba, w, 80, 80);
        assert!(p_top[2] > 210 && p_top[1] < 60 && p_top[0] < 40, "expected blue on top, got {p_top:?}");

        // Verify batched vs sequential parity with custom WGSL pass interleaved too!
        let seq = renderer
            .render_headless_rgba_sequential(w, h, 1.0, Color::BLACK, &list, &mut atlas, 0.0)
            .expect("seq custom render");
        assert_eq!(rgba, seq, "custom WGSL Z-order must match sequential identically");
    }

    // -----------------------------------------------------------------------
    // 5. Atlas external_dirty O(1) generation skip when unchanged
    // -----------------------------------------------------------------------
    #[test]
    fn atlas_external_dirty_skips_sync_when_unchanged() {
        let mut renderer =
            Renderer::new_headless(128).expect("Renderer::new_headless failed");
        let mut atlas = TextureAtlas::new(128, 128);

        // Empty atlas: strict O(1) skip
        assert!(!renderer.sync_external_textures(&atlas));
        assert_eq!(renderer.external_sync_count(), 0);

        // First insert bumps generation -> sync runs once
        let (id0, _, _) = atlas
            .upsert_external_rgba("hero", 16, 16, vec![180u8; 16 * 16 * 4])
            .expect("upsert");
        assert!(renderer.sync_external_textures(&atlas));
        assert_eq!(renderer.external_sync_count(), 1);
        assert_eq!(renderer.synced_external_generation(), atlas.external_generation());

        // Repeated frames with touch_external (LRU read) must NOT trigger sync!
        for _ in 0..10 {
            let _ = atlas.touch_external("hero");
            assert!(
                !renderer.sync_external_textures(&atlas),
                "unchanged external textures must skip sync in O(1)"
            );
        }
        assert_eq!(renderer.external_sync_count(), 1);

        // Mutating pixels via zero-copy Arc bumps generation -> sync runs once and reuses GPU texture
        let (id1, _, _) = atlas
            .upsert_external_arc("hero", 16, 16, Arc::from(vec![90u8; 16 * 16 * 4]))
            .expect("upsert arc");
        assert_eq!(id0, id1);
        assert!(renderer.sync_external_textures(&atlas));
        assert_eq!(renderer.external_sync_count(), 2);
        assert!(!renderer.sync_external_textures(&atlas));
        assert_eq!(renderer.external_sync_count(), 2);

        // Removing external texture bumps generation -> sync cleans up GPU texture
        assert!(atlas.remove_external("hero"));
        assert!(renderer.sync_external_textures(&atlas));
        assert_eq!(renderer.external_sync_count(), 3);
        assert!(renderer.gpu_externals.is_empty());
        assert!(!renderer.sync_external_textures(&atlas));
    }

    // -----------------------------------------------------------------------
    // 6. IconRegistry renders all 61 CoreIcons + custom SDF & alpha icons
    // -----------------------------------------------------------------------
    #[test]
    fn icon_registry_renders_core_and_custom_icons() {
        let mut atlas = TextureAtlas::new(1024, 1024);
        let mut registry = IconRegistry::new();

        // Every built-in CoreIcon must produce non-empty anti-aliased coverage
        assert_eq!(CoreIcon::ALL.len(), 61);
        for &icon in CoreIcon::ALL {
            let mask = registry
                .rasterize(IconId::Core(icon), 24)
                .expect("core icon rasterize");
            assert_eq!(mask.len(), 24 * 24);
            assert!(
                mask.iter().any(|&a| a > 128),
                "CoreIcon::{icon:?} produced empty alpha mask"
            );
        }

        // Register custom SDF stroke, custom SDF fill, and custom alpha rasterizer
        let ring_id = registry.register_sdf_stroke("custom:ring", |x, y| {
            dist_circle_ring(x, y, 12.0, 12.0, 7.0)
        });
        let dot_id = registry.register_sdf_fill("custom:dot", |x, y| {
            dist_circle_fill(x, y, 12.0, 12.0, 6.0)
        });
        let raw_id = registry.register_alpha_rasterizer("custom:checker", |sz| {
            let mut out = vec![0u8; (sz * sz) as usize];
            for y in 0..sz {
                for x in 0..sz {
                    out[(y * sz + x) as usize] = if (x + y) % 2 == 0 { 255 } else { 0 };
                }
            }
            out
        });
        assert_eq!(registry.lookup("custom:ring"), Some(ring_id));
        assert_eq!(registry.lookup("custom:dot"), Some(dot_id));
        assert_eq!(registry.lookup("custom:checker"), Some(raw_id));
        assert_eq!(registry.custom_count(), 3);

        // First call uploads to atlas; second call returns identical cached UVs without reallocating
        let e1 = registry
            .get_or_upload(&mut atlas, ring_id, 32)
            .expect("upload custom ring");
        let used_after_first = atlas.used_height();
        let e2 = registry
            .get_or_upload(&mut atlas, ring_id, 32)
            .expect("cached custom ring");
        assert_eq!(e1, e2);
        assert_eq!(atlas.used_height(), used_after_first);

        let dot_entry = registry
            .get_or_upload(&mut atlas, dot_id, 24)
            .expect("upload custom dot");
        assert_eq!((dot_entry.width, dot_entry.height), (24, 24));
        let checker_entry = registry
            .get_or_upload(&mut atlas, raw_id, 16)
            .expect("upload custom checker");
        assert_eq!((checker_entry.width, checker_entry.height), (16, 16));

        // Verify GPU rendering of both core and custom icons produces visible pixels
        let mut renderer =
            Renderer::new_headless(1024).expect("Renderer::new_headless failed");
        let mut list = DrawList::new(128.0, 64.0, 1.0);
        list.icon(
            &mut atlas,
            &registry,
            CoreIcon::Search,
            Rect::new(8.0, 16.0, 32.0, 32.0),
            Color::WHITE,
        );
        list.icon(
            &mut atlas,
            &registry,
            dot_id,
            Rect::new(64.0, 16.0, 32.0, 32.0),
            Color::from_hex(0xFFD07D),
        );
        let rgba = renderer
            .render_headless_rgba(128, 64, 1.0, Color::BLACK, &list, &mut atlas, 0.0)
            .expect("icon render");
        // Center of custom filled dot at (80, 32) must be bright gold
        let dot_px = rgba_at(&rgba, 128, 80, 32);
        assert!(dot_px[0] > 200 && dot_px[1] > 160, "expected bright gold dot, got {dot_px:?}");
    }

    // -----------------------------------------------------------------------
    // 7. Headless readback cache reuses GPU target + staging buffer for same size
    // -----------------------------------------------------------------------
    #[test]
    fn headless_readback_cache_reuses_buffers_for_same_size() {
        let mut renderer =
            Renderer::new_headless(128).expect("Renderer::new_headless failed");
        let mut atlas = TextureAtlas::new(128, 128);
        let mut list = DrawList::new(96.0, 64.0, 1.0);
        list.rect(Rect::new(10.0, 10.0, 40.0, 40.0), Color::from_hex(0x9FF0D1));

        assert_eq!(renderer.headless_readback_alloc_count(), 0);
        assert_eq!(renderer.headless_readback_cache_hits(), 0);

        let f1 = renderer
            .render_headless_rgba(96, 64, 1.0, Color::BLACK, &list, &mut atlas, 0.0)
            .expect("render 1");
        assert_eq!(renderer.headless_readback_alloc_count(), 1);
        assert_eq!(renderer.headless_readback_cache_hits(), 0);

        // Two more renders at identical (96, 64) reuse the cached target & staging buffer
        let f2 = renderer
            .render_headless_rgba(96, 64, 1.0, Color::BLACK, &list, &mut atlas, 0.1)
            .expect("render 2");
        let f3 = renderer
            .render_headless_rgba(96, 64, 1.0, Color::BLACK, &list, &mut atlas, 0.2)
            .expect("render 3");
        assert_eq!(renderer.headless_readback_alloc_count(), 1);
        assert_eq!(renderer.headless_readback_cache_hits(), 2);
        assert_eq!(f1, f2);
        assert_eq!(f2, f3);

        // Resizing to (128, 80) allocates once more, then caches subsequent calls at new size
        list.reset(128.0, 80.0, 1.0);
        list.rect(Rect::new(10.0, 10.0, 40.0, 40.0), Color::from_hex(0xFFA7BD));
        let _ = renderer
            .render_headless_rgba(128, 80, 1.0, Color::BLACK, &list, &mut atlas, 0.3)
            .expect("render resized 1");
        assert_eq!(renderer.headless_readback_alloc_count(), 2);
        assert_eq!(renderer.headless_readback_cache_hits(), 2);

        let _ = renderer
            .render_headless_rgba(128, 80, 1.0, Color::BLACK, &list, &mut atlas, 0.4)
            .expect("render resized 2");
        assert_eq!(renderer.headless_readback_alloc_count(), 2);
        assert_eq!(renderer.headless_readback_cache_hits(), 3);
    }

    // -----------------------------------------------------------------------
    // Additional parity & invariant tests
    // -----------------------------------------------------------------------
    #[test]
    fn uniform_bind_group_is_deduplicated_across_builtin_pipelines() {
        let mut renderer =
            Renderer::new_headless(256).expect("Renderer::new_headless failed");
        let mut atlas = TextureAtlas::new(256, 256);
        let entry = atlas
            .insert_named_rgba("sq", 8, 8, &vec![255u8; 8 * 8 * 4])
            .expect("sq");
        atlas
            .upsert_external_rgba("ext", 8, 8, vec![255u8; 8 * 8 * 4])
            .expect("ext");

        let mut list = DrawList::new(256.0, 128.0, 1.0);
        list.rect(Rect::new(0.0, 0.0, 40.0, 40.0), Color::from_hex(0x221C38));
        list.atlas_quad(
            Rect::new(50.0, 0.0, 40.0, 40.0),
            entry,
            Color::WHITE,
            0.0,
            false,
            1.0,
        );
        list.external_image_full(
            &mut atlas,
            "ext",
            Rect::new(100.0, 0.0, 40.0, 40.0),
            0.0,
            Color::WHITE,
            1.0,
        );
        list.ripple_ring(Rect::new(150.0, 0.0, 40.0, 40.0), 0.4, Color::from_hex(0xFFD07D));

        let _ = renderer
            .render_headless_rgba(256, 128, 1.0, Color::BLACK, &list, &mut atlas, 0.5)
            .expect("render");
        assert_eq!(
            renderer.last_uniform_bind_count(),
            1,
            "uniform bind_group(0) must be bound only once across SDF/Tex/ExternalTex/FX switches"
        );
    }

    #[test]
    fn all_9_fx_modes_render_cleanly() {
        let mut renderer =
            Renderer::new_headless(128).expect("Renderer::new_headless failed");
        let mut atlas = TextureAtlas::new(128, 128);
        let (w, h) = (360u32, 120u32);
        let mut list = DrawList::new(w as f32, h as f32, 1.0);
        list.set_time(2.0);
        let gold = Color::from_hex(0xFFD07D);
        let lav = Color::from_hex(0xD9B6FF);

        // 9 tiles, one per FX mode 0..=8
        list.fx_ambient_pool(Rect::new(0.0, 0.0, 40.0, 40.0), gold, 0.2);
        list.spoiler_veil(Rect::new(40.0, 0.0, 40.0, 40.0), 0.1, gold, lav);
        list.radial_gauge(Rect::new(80.0, 0.0, 40.0, 40.0), 0.75, 5.0, gold, lav);
        list.ripple_ring(Rect::new(120.0, 0.0, 40.0, 40.0), 0.35, gold);
        list.fx_ember(Rect::new(160.0, 0.0, 40.0, 40.0), 0.95, gold);
        list.magic_orb(Rect::new(200.0, 0.0, 40.0, 40.0), gold, lav);
        list.coin_3d(Rect::new(240.0, 0.0, 40.0, 40.0), 0.3, 0.2, 0.6, gold, lav);
        list.die_3d(Rect::new(280.0, 0.0, 40.0, 40.0), 0.4, 0.5, 0.1, lav, gold);
        list.starburst_flare(Rect::new(320.0, 0.0, 40.0, 40.0), 0.3, 1.0, 0.5, gold, lav);

        let rgba = renderer
            .render_headless_rgba(w, h, 1.0, Color::TRANSPARENT, &list, &mut atlas, 2.0)
            .expect("all 9 fx modes");
        for tile in 0..9u32 {
            let x0 = tile * 40;
            let mut non_zero = 0usize;
            for y in 0..40u32 {
                for x in x0..x0 + 40 {
                    if rgba_at(&rgba, w, x, y)[3] > 0 {
                        non_zero += 1;
                    }
                }
            }
            assert!(
                non_zero > 20,
                "FX mode {tile} rendered too few non-transparent pixels ({non_zero})"
            );
        }
    }

    #[test]
    fn fx_mode_9_progress_ring_360_clockwise_from_12_oclock_and_handle() {
        let mut renderer =
            Renderer::new_headless(128).expect("Renderer::new_headless failed");
        let mut atlas = TextureAtlas::new(128, 128);
        let (w, h) = (320u32, 80u32);
        let mut list = DrawList::new(w as f32, h as f32, 1.0);
        let gold = Color::from_hex(0xFFD07D);
        let rose = Color::from_hex(0xF080A0);

        // 4 tiles of 80x80: 0%, 25%, 50%, 100% (with handle on 25%)
        list.progress_ring(Rect::new(0.0, 0.0, 80.0, 80.0), 0.0, 6.0, gold, rose);
        list.progress_ring_with_handle(Rect::new(80.0, 0.0, 80.0, 80.0), 0.25, 6.0, 5.0, gold, rose);
        list.progress_ring(Rect::new(160.0, 0.0, 80.0, 80.0), 0.50, 6.0, gold, rose);
        list.progress_ring(Rect::new(240.0, 0.0, 80.0, 80.0), 1.0, 6.0, gold, rose);

        let rgba = renderer
            .render_headless_rgba(w, h, 1.0, Color::TRANSPARENT, &list, &mut atlas, 0.0)
            .expect("progress_ring render");

        // For an 80x80 tile at scale=1, thick=6, pad=5 -> r_mid = 40 - 3 - 5 = 32.
        // Cardinal points relative to tile center (40, 40):
        //   12 o'clock: (40, 8), 3 o'clock: (72, 40), 6 o'clock: (40, 72), 9 o'clock: (8, 40)
        //   1:30 (top-right): (63, 17), 4:30 (bottom-right): (63, 63),
        //   7:30 (bottom-left): (17, 63), 10:30 (top-left): (17, 17)
        let sample = |tile: u32, lx: u32, ly: u32| rgba_at(&rgba, w, tile * 80 + lx, ly);

        // Tile 0 (0%): track only at all quadrants (low alpha ~0.16 * 255 ≈ 41)
        assert!(sample(0, 63, 17)[3] > 15 && sample(0, 63, 17)[3] < 90, "0% should render subtle track only: {:?}", sample(0, 63, 17));
        assert!(sample(0, 17, 63)[3] > 15 && sample(0, 17, 63)[3] < 90, "0% bottom-left track: {:?}", sample(0, 17, 63));

        // Tile 1 (25% + handle at 3 o'clock): top-right filled, 3 o'clock handle bright, bottom-left track only
        assert!(sample(1, 63, 17)[3] > 200, "25% must fill top-right (1:30): {:?}", sample(1, 63, 17));
        assert!(sample(1, 72, 40)[3] > 220, "25% handle dot must fill 3 o'clock: {:?}", sample(1, 72, 40));
        assert!(sample(1, 17, 63)[3] < 90, "25% must NOT fill bottom-left (7:30): {:?}", sample(1, 17, 63));
        assert!(sample(1, 17, 17)[3] < 90, "25% must NOT fill top-left (10:30): {:?}", sample(1, 17, 17));

        // Tile 2 (50%): right half (1:30 and 4:30) filled, left half (7:30 and 10:30) track only
        assert!(sample(2, 63, 17)[3] > 200, "50% must fill top-right: {:?}", sample(2, 63, 17));
        assert!(sample(2, 63, 63)[3] > 200, "50% must fill bottom-right: {:?}", sample(2, 63, 63));
        assert!(sample(2, 17, 63)[3] < 90, "50% must NOT fill bottom-left: {:?}", sample(2, 17, 63));
        assert!(sample(2, 17, 17)[3] < 90, "50% must NOT fill top-left: {:?}", sample(2, 17, 17));

        // Tile 3 (100%): all four cardinal & diagonal points filled (true 360°, not 270°!)
        for (label, lx, ly) in [
            ("12:00", 40, 8),
            ("3:00", 72, 40),
            ("6:00", 40, 72),
            ("9:00", 8, 40),
        ] {
            assert!(
                sample(3, lx, ly)[3] > 200,
                "100% ring must fill {label} (true 360°), got {:?}",
                sample(3, lx, ly)
            );
        }
    }

    #[test]
    fn build_mip_level_uses_alpha_weighted_rgb_without_dark_fringes() {
        let src: [u8; 16] = [
            255, 255, 255, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ];
        let (dw, dh, out) = Renderer::build_mip_level(&src, 2, 2);
        assert_eq!((dw, dh), (1, 1));
        assert_eq!(out, vec![255, 255, 255, 64]);

        let opaque: [u8; 16] = [
            100, 200, 0, 255, 200, 100, 0, 255, 100, 200, 40, 255, 200, 100, 40, 255,
        ];
        let (_, _, out_op) = Renderer::build_mip_level(&opaque, 2, 2);
        assert_eq!(out_op, vec![150, 150, 20, 255]);
    }

    #[test]
    fn draw_list_clip_stack_and_animate_range_preserve_semantics() {
        let mut list = DrawList::new(200.0, 100.0, 2.0);
        assert_eq!(list.current_clip_rect(), Rect::new(0.0, 0.0, 200.0, 100.0));
        list.push_clip(Rect::new(20.0, 10.0, 80.0, 60.0));
        assert_eq!(list.current_clip_rect(), Rect::new(20.0, 10.0, 80.0, 60.0));
        list.push_clip(Rect::new(50.0, 20.0, 100.0, 100.0));
        assert_eq!(list.current_clip_rect(), Rect::new(50.0, 20.0, 50.0, 50.0));
        list.pop_clip();
        assert_eq!(list.current_clip_rect(), Rect::new(20.0, 10.0, 80.0, 60.0));
        list.pop_clip();
        list.pop_clip(); // root clip never popped
        assert_eq!(list.current_clip_rect(), Rect::new(0.0, 0.0, 200.0, 100.0));

        let start = list.len();
        list.rect_rounded(Rect::new(10.0, 10.0, 40.0, 20.0), 6.0, Color::WHITE);
        list.animate_range(start, 0.5, 5.0, -2.0, 2.0, (10.0, 10.0));
        assert_eq!(list.ops[0].kind, DrawOpKind::Sdf);
        let inst = list.sdf_cmds[0];
        assert!((inst.rect[0] - 30.0).abs() < 1e-3); // ox=20 + dx=10
        assert!((inst.rect[1] - 16.0).abs() < 1e-3); // oy=20 + dy=-4
        assert!((inst.rect[2] - 160.0).abs() < 1e-3); // 80 * 2
        assert!((inst.color_top[3] - 0.5).abs() < 1e-3);

        list.clear();
        assert!(list.is_empty());
        assert_eq!(list.memory_bytes(), 0);
    }

    #[test]
    fn all_5_sdf_modes_and_uniform_radii_symmetry_render_cleanly() {
        let mut renderer = Renderer::new_headless(128).expect("Renderer::new_headless failed");
        let mut atlas = TextureAtlas::new(128, 128);
        let (w, h) = (320u32, 120u32);
        let mut list = DrawList::new(w as f32, h as f32, 1.0);
        list.set_time(1.2);

        // Mode 0: uniform rounded box with shadow + sheen + tail
        list.rect_shadow(
            Rect::new(16.0, 24.0, 48.0, 48.0),
            14.0,
            Color::from_hex(0x27203F),
            Color::from_hex(0x1F1A34),
            Color::from_hex_a(0x000000, 0.46),
            0.0,
            6.0,
            12.0,
            0.0,
            0.08,
            -1.0,
            1.0,
            Color::from_hex_a(0xFFD07D, 0.5),
            false,
        );
        // Mode 1: inset well
        list.rect_well(
            Rect::new(80.0, 24.0, 48.0, 48.0),
            12.0,
            Color::from_hex(0x120E1F),
            Color::from_hex_a(0x000000, 0.6),
            4.0,
            14.0,
        );
        // Mode 2: ambient pool
        list.ambient_pool(
            Rect::new(140.0, 20.0, 56.0, 56.0),
            Color::from_hex_a(0xFFD07D, 0.5),
            0.4,
        );
        // Mode 3: single candle ember mote
        list.candle_ember(
            Rect::new(204.0, 32.0, 24.0, 24.0),
            Color::from_hex(0xFFD07D),
            0.95,
        );
        // Mode 4: Starlit Silk Wave cloud bubble
        list.cloud_bubble(
            Rect::new(244.0, 24.0, 56.0, 44.0),
            Color::from_hex_a(0x27203F, 0.9),
            Color::from_hex_a(0x1F1A34, 0.85),
            Color::from_hex_a(0x05030A, 0.36),
            0.0,
            6.0,
            12.0,
            0.0,
            0.08,
            1.0,
            1.25,
            Color::from_hex_a(0xD9B6FF, 0.9),
            0.7,
            true,
            false,
        );

        let rgba = renderer
            .render_headless_rgba(w, h, 1.0, Color::TRANSPARENT, &list, &mut atlas, 1.2)
            .expect("all 5 sdf modes");
        for &(x0, x1, label) in &[
            (16u32, 64u32, "mode 0 box"),
            (80, 128, "mode 1 well"),
            (140, 196, "mode 2 ambient"),
            (204, 228, "mode 3 ember"),
            (244, 300, "mode 4 cloud"),
        ] {
            let mut lit = 0usize;
            for y in 20..80 {
                for x in x0..x1 {
                    if rgba_at(&rgba, w, x, y)[3] > 0 {
                        lit += 1;
                    }
                }
            }
            assert!(lit > 16, "SDF {label} produced too few pixels ({lit})");
        }

        // Verify uniform radii [18, 18, 18, 18] yields exact 4-corner symmetry
        list.reset(120.0, 120.0, 1.0);
        list.rect_rounded(Rect::new(20.0, 20.0, 80.0, 80.0), 18.0, Color::from_hex(0xFFD07D));
        let sym = renderer
            .render_headless_rgba(120, 120, 1.0, Color::TRANSPARENT, &list, &mut atlas, 0.0)
            .expect("uniform radii render");
        for dy in 0..24u32 {
            for dx in 0..24u32 {
                let tl = rgba_at(&sym, 120, 20 + dx, 20 + dy);
                let tr = rgba_at(&sym, 120, 99 - dx, 20 + dy);
                let br = rgba_at(&sym, 120, 99 - dx, 99 - dy);
                let bl = rgba_at(&sym, 120, 20 + dx, 99 - dy);
                assert_eq!(tl, tr, "TL/TR mismatch at ({dx},{dy})");
                assert_eq!(tl, br, "TL/BR mismatch at ({dx},{dy})");
                assert_eq!(tl, bl, "TL/BL mismatch at ({dx},{dy})");
            }
        }
    }

    #[test]
    fn animated_arc_external_reuses_gpu_texture_in_place_and_pixel_art_uses_nearest() {
        let mut renderer = Renderer::new_headless(128).expect("Renderer::new_headless failed");
        let mut atlas = TextureAtlas::new(128, 128);

        // Pixel-art external uses nearest sampling and 1 mip level
        let (px_id, _, _) = atlas
            .upsert_external_pixel_art("px:art", 8, 8, vec![255u8; 8 * 8 * 4])
            .expect("pixel art");
        // Animated shared Arc frame 0 (red)
        let mut red = vec![0u8; 32 * 24 * 4];
        for px in red.as_chunks_mut::<4>().0 {
            *px = [240, 20, 20, 255];
        }
        let (gif_id, _, _) = atlas
            .upsert_external_arc("anim:gif", 32, 24, Arc::from(red))
            .expect("frame 0");

        let mut list = DrawList::new(64.0, 48.0, 1.0);
        assert!(list.external_image_full(
            &mut atlas,
            "anim:gif",
            Rect::new(8.0, 8.0, 32.0, 24.0),
            0.0,
            Color::WHITE,
            1.0
        ));
        let out0 = renderer
            .render_headless_rgba(64, 48, 1.0, Color::BLACK, &list, &mut atlas, 0.0)
            .expect("frame 0 render");
        assert!(renderer.gpu_externals[&px_id].nearest);
        assert_eq!(renderer.gpu_externals[&px_id].mip_count, 1);
        assert_eq!(renderer.gpu_externals[&gif_id].alloc_count, 1);
        assert_eq!(renderer.gpu_externals[&gif_id].mip_count, 1);

        // Frame 1 (green, same dims): reuses GPU texture without reallocation
        let mut green = vec![0u8; 32 * 24 * 4];
        for px in green.as_chunks_mut::<4>().0 {
            *px = [20, 235, 30, 255];
        }
        let (gif_id1, _, _) = atlas
            .upsert_external_arc("anim:gif", 32, 24, Arc::from(green))
            .expect("frame 1");
        assert_eq!(gif_id, gif_id1);
        let out1 = renderer
            .render_headless_rgba(64, 48, 1.0, Color::BLACK, &list, &mut atlas, 0.1)
            .expect("frame 1 render");
        assert_eq!(
            renderer.gpu_externals[&gif_id].alloc_count, 1,
            "same-size Arc animated frame must reuse GPU texture in-place"
        );
        let c0 = rgba_at(&out0, 64, 24, 20);
        let c1 = rgba_at(&out1, 64, 24, 20);
        assert!(c0[0] > 200 && c0[1] < 40, "frame 0 expected red, got {c0:?}");
        assert!(c1[1] > 200 && c1[0] < 40, "frame 1 expected green, got {c1:?}");
    }
}
